# AI Instructions

This file is the source of truth for any AI assistant working in this repository.
Every rule below MUST always be followed. When two rules seem to conflict, ask the developer.

## Main focus

The code must be very easy to read, easy to change and as simple as possible (KISS: Keep It
Stupid Simple). When two solutions meet the requirements, pick the simpler one.

## Same patterns everywhere

- One problem has one solution. Before writing code, find how the codebase already solves the
  same problem and do it the same way, with the same helpers, names, file layout and order of
  steps. Never add a second way to do something.
- If the existing pattern does not fit, ask. An approved new pattern replaces the old one
  everywhere in the same change.

## Writing code

- Write the simplest code that works today. Do not add a trait, generic, macro or new module
  unless the code or its tests need it now.
- Build only what was asked. Do not refactor code outside the change; mention what you would
  improve to the developer instead.
- Keep functions short and flat: return early instead of nesting, and avoid clever one-liners
  and indirection.
- Use at most four parameters, not counting `self`; group values that belong together in a
  struct instead.
- Keep state and control flow explicit: no hidden initialization or dependency-injection
  containers. Pass dependencies explicitly and wire them once in `main.rs`. Mutable static state
  belongs only at process boundaries that cannot receive explicit state, such as signal handlers.
- Every file has one clear purpose and stays short: under 300 lines, not counting tests. When a
  file grows past that, split it by topic into submodules (`src/<module>/<topic>.rs`); each can
  add its own `impl` block to the module's types. Import names from where they are defined.
- Do not create tight coupling between modules. `ui.rs` only draws state and `main.rs` only
  wires things together; the logic lives in the other modules.
- Variable and function names must be self-descriptive, so a reader needs no comment to follow
  the code.
- Only add a comment when the code cannot express something on its own, in two lines at most.
  Use `///` on items and `//` only inside functions. No commented-out code.
- Do not restate defaults: pass a flag or option to a program or crate only to change its
  default behavior.
- Fix the root cause, not the symptom: find why it fails and fix it there, with a test that fails
  for that reason. Do not hide a failure with a special-case `if`, retry, sleep, longer timeout,
  fallback or catch-and-ignore. If the real fix is out of scope, say so and ask.

## Rust

- Write idiomatic Rust for edition 2024.
- Fallible application functions return `Result<T, String>` with a message the user can read that
  names what failed, like the program, path or setting. Low-level I/O helpers may keep native
  error types until a boundary converts them with user-readable context. Use `?` to pass errors up.
- Never use `unwrap()`, `expect()`, `panic!` or `unsafe` in production code. Tests may use the
  first three; `unsafe` remains forbidden everywhere.
- Borrow (`&str`, `&[T]`, `&Path`) instead of taking ownership when the function does not
  need to own the value. Do not add lifetimes to a struct just to avoid a cheap clone.
- Keep items private unless another module needs them.
- Use an iterator chain when it is short and clear, and a `for` loop when it is not.
- Keep side effects (network, files, processes, env vars) at the edges of the code.
- Run external programs only through `CommandRunner`, and make HTTP calls only in the provider
  clients (`src/decision.rs`, `src/openai.rs`).
- Treat PR text, AI answers and program output as untrusted: check them before use, and fence
  them as data in prompts.

## Configuration

- Make values that differ between users or repositories configurable, read from the environment
  or the user `config.yaml` (`src/config.rs`).
- Every optional setting has a default that keeps the app working when it is not set. A missing
  required setting or a wrong value stops the app at startup with a clear message. The one
  exception is `decision.default: cloud` without `decision.api_key`: the app starts and leaves
  hunks unchecked, because reviewing works without checks.
- API keys and other secrets come only from the environment or the user `config.yaml`. Never
  commit or log them, include them in errors, or send them to a service other than their
  configured provider.
- Send diffs and file contents only to the configured check and grouping providers.
- `.example.yaml` and the README's configuration list show every setting, with its default when
  one exists (ask before editing the README, see Docs and CI).

## Linting

- Strict lints are configured in `Cargo.toml` (`[lints]`). Never silence a lint with
  `#[allow]`; change the code instead. If a lint makes the code harder to read, ask the
  developer before allowing it in `Cargo.toml`.

## Testing

- Work test-first: write a unit test for the behavior, see it fail for the expected reason, then
  write the least code that makes it pass. A bug fix starts with a test that reproduces the bug.
- Every behavior change and bug fix comes with unit tests that cover the happy path, every error
  it returns, and the edge cases that apply to its inputs: empty, zero, limits and one past them,
  Unicode, duplicates and missing optional values.
- Test the expected behavior, not the implementation: assert the observable result (return
  value, error, drawn screen). A test that still passes when the code is wrong is not a test.
- When several inputs check one behavior, use one table of cases and a simple loop, with no
  clever helpers. Assertion failure messages must identify the input.
- Each test passes alone and in any order.
- Tests live in their own file next to the code they test: the file ends with
  `#[cfg(test)] mod tests;` and the tests go in `src/<module>/tests.rs` (or
  `src/<module>/<topic>/tests.rs` for a submodule; `src/tests.rs` for `main.rs`). As a child
  module, the tests can still use private items.
- Reuse test helpers before writing new ones: helpers shared by one module's tests go in
  `src/<module>/test_helpers.rs`, helpers shared across modules in `src/test_support.rs`.
- Tests never touch the real world: fake external programs with `FakeRunner`, use `TempDir` for
  files, and a local `TcpListener` for HTTP. The only exception are the tests of `SystemRunner`
  itself, which run small standard programs like `sh`, `cat` and `sleep`.
- A fake shared by tests or threads guards its state with a `Mutex`.
- Test names describe the behavior they check, like `failed_check_is_unchecked_and_shown`.
- Prefer `assert_eq!` over `assert!` when comparing values, so a failure shows both sides.

## Before implementing

- Read the parts of the README the change touches.
- Reuse what already exists, in this order: code in this repository, a crate already in
  `Cargo.toml`, a new well-maintained crate, and only then code of your own.
- Never add a crate without asking first (and checking its license, maintenance and security
  history), and never use one without reading its documentation for the version in `Cargo.lock`,
  never from memory.

## After implementing

- All of these must pass, as in CI (`mise install` provides the toolchain):

  ```sh
  cargo fmt --check
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked
  cargo build --locked --release
  ```

- Run the app and check the change works, including edge cases: `cargo run -- .` in a scratch
  git repository under the scratch or temp folder, with `DECISION_DEFAULT=local` and
  `DECISION_LOCAL_HOST` set to an unused local port, so no diff leaves the machine.
- Review the diff: happy paths, failure paths, the code connected to the change, and security.
- If a check cannot be run, say which one and why; never skip it silently.

## Docs and CI

- Never edit `README.md` or `AGENTS.md` without the developer's confirmation, and keep them
  consistent with each other and with the code.
- A change that makes a document wrong includes the proposed edit to it, and a new key goes in
  the in-app help (`src/ui/help.rs`) and the README together.
- Commit `Cargo.lock`, and pin exact tool versions in `mise.toml`.
- Pin GitHub Actions by version tag.

## Never invent

- If a requirement or behavior is not specified or not clear, ask the developer; never invent
  one.
