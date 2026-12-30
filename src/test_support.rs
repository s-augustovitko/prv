use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use crate::app::screen::Effect;
use crate::config::Config;
use crate::diff::{FileContent, FileDiff, Hunk};
use crate::github::source::{PrRef, Source};
use crate::github::{PrSummary, PullRequest};
use crate::grouping::Group;
use crate::local::actions::GitAction;
use crate::runner::CommandRunner;

/// A fresh directory under the system temp dir, deleted on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> TempDir {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "prv-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        TempDir(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A `CommandRunner` that returns the given replies in order and records every call.
pub struct FakeRunner {
    replies: Mutex<VecDeque<Result<String, String>>>,
    pub calls: Mutex<Vec<Call>>,
}

#[derive(Debug, PartialEq)]
pub struct Call {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: Option<String>,
    /// The timeout of a `run_with_timeout` call; `None` for `run`.
    pub timeout: Option<Duration>,
}

impl FakeRunner {
    pub fn new(replies: Vec<Result<&str, &str>>) -> FakeRunner {
        let replies = replies
            .into_iter()
            .map(|reply| reply.map(str::to_string).map_err(str::to_string))
            .collect();
        FakeRunner {
            replies: Mutex::new(replies),
            calls: Mutex::new(Vec::new()),
        }
    }

    pub fn args(&self) -> Vec<Vec<String>> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|call| call.args.clone())
            .collect()
    }
}

impl CommandRunner for FakeRunner {
    fn run(&self, program: &str, args: &[&str], stdin: Option<&str>) -> Result<String, String> {
        self.reply(program, args, stdin, None)
    }

    fn run_with_timeout(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&str>,
        timeout: Duration,
    ) -> Result<String, String> {
        self.reply(program, args, stdin, Some(timeout))
    }
}

impl FakeRunner {
    /// Records the call and returns the next reply.
    fn reply(
        &self,
        program: &str,
        args: &[&str],
        stdin: Option<&str>,
        timeout: Option<Duration>,
    ) -> Result<String, String> {
        self.calls.lock().unwrap().push(Call {
            program: program.to_string(),
            args: args.iter().map(|arg| (*arg).to_string()).collect(),
            stdin: stdin.map(str::to_string),
            timeout,
        });
        self.replies
            .lock()
            .unwrap()
            .pop_front()
            .expect("no reply left")
    }
}

/// A git command on the local changes in `/repo`.
pub fn git_effect(action: GitAction) -> Effect {
    Effect::Git {
        root: "/repo".to_string(),
        action,
    }
}

/// `list` as owned strings.
pub fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|item| (*item).to_string()).collect()
}

/// `list` as a set of owned strings.
pub fn string_set(list: &[&str]) -> HashSet<String> {
    list.iter().map(|item| (*item).to_string()).collect()
}

pub fn hunk(header: &str, lines: &[&str]) -> Hunk {
    Hunk {
        header: header.to_string(),
        lines: strings(lines),
    }
}

pub fn file(path: &str, content: FileContent) -> FileDiff {
    FileDiff {
        path: path.to_string(),
        old_path: None,
        content,
        content_id: None,
    }
}

pub fn file_with_hunks(path: &str, hunks: Vec<Hunk>) -> FileDiff {
    file(path, FileContent::Hunks(hunks))
}

pub fn pr_ref() -> PrRef {
    PrRef {
        repo: "owner/repo".to_string(),
        number: 7,
    }
}

pub fn pull_request(files: Vec<FileDiff>) -> PullRequest {
    PullRequest {
        source: Source::Pr(pr_ref()),
        title: "Add feature".to_string(),
        files,
        notice: None,
        staged: None,
        partly_staged: HashSet::new(),
        split_hunks: HashMap::new(),
        index_stamp: None,
        conflicted: HashSet::new(),
    }
}

/// Environment variables for `Config::from_vars` and friends.
pub fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect();
    move |key| map.get(key).cloned()
}

pub fn config(pairs: &[(&str, &str)]) -> Config {
    Config::from_vars(vars(pairs)).unwrap()
}

pub fn summary(number: u64) -> PrSummary {
    PrSummary {
        pr: PrRef {
            repo: "o/r".to_string(),
            number,
        },
        title: format!("PR {number}"),
        author: "ann".to_string(),
    }
}

pub fn group(name: &str, files: &[&str]) -> Group {
    Group {
        name: name.to_string(),
        files: strings(files),
    }
}

/// Serves one HTTP request with `response` and sends back the raw request it got.
pub fn serve_once(response: String) -> (String, Receiver<String>) {
    serve(vec![response])
}

/// Serves one HTTP request per response, in order, and sends back each raw request it got.
pub fn serve(responses: Vec<String>) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    thread::spawn(move || {
        for response in responses {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut request = String::new();
            let mut content_length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                    content_length = value.trim().parse().unwrap();
                }
                request.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; content_length];
            reader.read_exact(&mut body).unwrap();
            request.push_str(&String::from_utf8(body).unwrap());
            reader.get_mut().write_all(response.as_bytes()).unwrap();
            tx.send(request).unwrap();
        }
    });
    (host, rx)
}

pub fn http_response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
