use std::io::{Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use signal_hook::consts::SIGINT;

/// How long `gh` and `git` may run before they are stopped.
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(180);
/// How long output is still read after a program exits: a child it left behind (like the
/// browser `gh pr view --web` opens) can keep the pipes open for much longer.
const OUTPUT_GRACE: Duration = Duration::from_secs(1);
/// How long a killed program is given to exit before prv stops waiting for it.
const KILL_GRACE: Duration = Duration::from_secs(1);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Runs external programs, so tests can replace them.
pub trait CommandRunner: Send + Sync {
    /// Returns stdout, or stderr (or stdout) when the program fails.
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>) -> Result<String, String>;

    /// Like `run`, but stops `program` after `timeout` instead of the runner's timeout.
    fn run_with_timeout(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&str>,
        timeout: Duration,
    ) -> Result<String, String>;
}

pub struct SystemRunner {
    /// A program still running after this long is killed. `None` is for programs on the
    /// terminal, which may ask the user something and take any time.
    timeout: Option<Duration>,
    /// Programs started and not finished yet, so `stop_all` can kill them.
    running: Mutex<Vec<Arc<Mutex<Child>>>>,
    /// Set by `stop_all`: no program starts after it.
    stopping: AtomicBool,
}

impl SystemRunner {
    pub fn new(timeout: Duration) -> SystemRunner {
        SystemRunner::with_timeout(Some(timeout))
    }

    /// For a program the user answers on the terminal, like a git push asking for a passphrase.
    pub fn on_the_terminal() -> SystemRunner {
        SystemRunner::with_timeout(None)
    }

    fn with_timeout(timeout: Option<Duration>) -> SystemRunner {
        SystemRunner {
            timeout,
            running: Mutex::new(Vec::new()),
            stopping: AtomicBool::new(false),
        }
    }

    /// Kills every program still running and refuses to start new ones, so nothing keeps
    /// working (or spending tokens) after prv quits.
    pub fn stop_all(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        for child in locked(&self.running).iter() {
            let _ = locked(child).kill();
        }
    }

    /// Waits for `child` to exit, killing it at `timeout`.
    fn wait(
        program: &str,
        child: &Mutex<Child>,
        timeout: Option<Duration>,
    ) -> Result<ExitStatus, String> {
        let start = Instant::now();
        loop {
            if let Some(status) = locked(child)
                .try_wait()
                .map_err(|e| format!("`{program}` could not be waited for: {e}"))?
            {
                return Ok(status);
            }
            if let Some(timeout) = timeout
                && start.elapsed() >= timeout
            {
                let _ = locked(child).kill();
                // Polled without holding the lock, so `stop_all` never waits on a child that
                // does not die.
                let give_up = Instant::now() + KILL_GRACE;
                while locked(child).try_wait().ok().flatten().is_none() && Instant::now() < give_up
                {
                    thread::sleep(POLL_INTERVAL);
                }
                return Err(format!("`{program}` did not finish within {timeout:?}"));
            }
            thread::sleep(POLL_INTERVAL);
        }
    }
}

impl CommandRunner for SystemRunner {
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>) -> Result<String, String> {
        self.run_until(program, args, stdin, self.timeout)
    }

    fn run_with_timeout(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&str>,
        timeout: Duration,
    ) -> Result<String, String> {
        self.run_until(program, args, stdin, Some(timeout))
    }
}

impl SystemRunner {
    /// Runs `program`, stopping it after `timeout` when there is one.
    fn run_until(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&str>,
        timeout: Option<Duration>,
    ) -> Result<String, String> {
        if self.stopping.load(Ordering::SeqCst) {
            return Err(format!("`{program}` was not started: prv is quitting"));
        }
        let mut child = self.start(program, args, stdin)?;
        let stdout = child.stdout.take().map(Output::read);
        let stderr = child.stderr.take().map(Output::read);
        let child = Arc::new(Mutex::new(child));
        locked(&self.running).push(Arc::clone(&child));
        // `stop_all` may have run between the check above and the push.
        if self.stopping.load(Ordering::SeqCst) {
            let _ = locked(&child).kill();
        }
        let status = SystemRunner::wait(program, &child, timeout);
        locked(&self.running).retain(|other| !Arc::ptr_eq(other, &child));
        let status = status?;
        Output::wait_until_read([stdout.as_ref(), stderr.as_ref()]);
        let stdout = Output::text(stdout.as_ref());
        if status.success() {
            return Ok(stdout);
        }
        Err(failure(
            program,
            status,
            [Output::text(stderr.as_ref()), stdout],
        ))
    }

    /// Starts `program` and writes `stdin` to it.
    fn start(&self, program: &str, args: &[&str], stdin: Option<&str>) -> Result<Child, String> {
        let on_the_terminal = self.timeout.is_none();
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if !on_the_terminal {
            // Its own process group, so Ctrl-C at a prompt of a program on the terminal does
            // not stop it too.
            command.process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("`{program}` not found or not runnable: {e}"))?;
        if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
            let input = input.to_string();
            // On its own thread so a child that never reads cannot outlast the timeout. A child
            // that exits without reading its stdin is reported by its exit status.
            thread::spawn(move || {
                let _ = pipe.write_all(input.as_bytes());
            });
        }
        Ok(child)
    }
}

/// Why `program` failed: the first of its `outputs` with text, or else its exit status.
fn failure(program: &str, status: ExitStatus, outputs: [String; 2]) -> String {
    if status.signal() == Some(SIGINT) {
        return format!("`{program}` was cancelled");
    }
    outputs
        .into_iter()
        .map(|text| text.trim().to_string())
        .find(|text| !text.is_empty())
        .unwrap_or_else(|| format!("`{program}` exited with {status}"))
}

/// A pipe read on its own thread, so a child writing a lot never blocks on a full pipe, and
/// what was read so far can be used even while the pipe stays open.
struct Output {
    /// `None` once the output is no longer wanted: a leftover child (like a browser) may keep
    /// writing for hours, and that is read and thrown away.
    bytes: Arc<Mutex<Option<Vec<u8>>>>,
    reader: JoinHandle<()>,
}

impl Output {
    fn read(mut pipe: impl Read + Send + 'static) -> Output {
        let bytes = Arc::new(Mutex::new(Some(Vec::new())));
        let shared = Arc::clone(&bytes);
        let reader = thread::spawn(move || {
            let mut chunk = [0; 8192];
            while let Ok(read) = pipe.read(&mut chunk)
                && read > 0
            {
                if let Some(bytes) = locked(&shared).as_mut() {
                    bytes.extend_from_slice(&chunk[..read]);
                }
            }
        });
        Output { bytes, reader }
    }

    /// Waits up to `OUTPUT_GRACE` for `outputs` to be read to their end.
    fn wait_until_read(outputs: [Option<&Output>; 2]) {
        let grace_end = Instant::now() + OUTPUT_GRACE;
        while outputs.iter().flatten().any(|output| !output.done()) && Instant::now() < grace_end {
            thread::sleep(POLL_INTERVAL);
        }
    }

    /// Whether the pipe was read to its end.
    fn done(&self) -> bool {
        self.reader.is_finished()
    }

    fn text(output: Option<&Output>) -> String {
        let bytes = output
            .and_then(|output| locked(&output.bytes).clone())
            .unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        *locked(&self.bytes) = None;
    }
}

/// Locks `mutex`, also after a thread panicked while holding it: the data is still usable.
pub fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
