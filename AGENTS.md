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

## Rust

- Write idiomatic Rust for edition 2024.
- Fallible functions return `Result<T, String>` with a message the user can read that names what
  failed, like the program, path or setting. Use `?` to pass errors up.
- Never use `unwrap()`, `expect()`, `panic!` or `unsafe`.
- Borrow (`&str`, `&[T]`, `&Path`) instead of taking ownership when the function does not
  need to own the value. Do not add lifetimes to a struct just to avoid a cheap clone.
- Keep items private unless another module needs them.
- Use an iterator chain when it is short and clear, and a `for` loop when it is not.
- Keep side effects (network, files, processes, env vars) at the edges of the code.

## Configuration

- Make values that differ between users or repositories configurable, read from the environment
  or the user `config.yaml` (`src/config.rs`).
- Every setting has a default that keeps the app working when it is not set, and a wrong value
  stops the app at startup with a clear message.
- `.example.yaml` and the README's configuration list show every setting with its default (ask
  before editing the README, see Docs and CI).

## Linting

- Strict lints are configured in `Cargo.toml` (`[lints]`). Never silence a lint with
  `#[allow]`; change the code instead. If a lint makes the code harder to read, ask the
  developer before allowing it in `Cargo.toml`.

## Testing

- Work test-first: write a unit test for the behavior, see it fail for the expected reason, then
  write the least code that makes it pass. A bug fix starts with a test that reproduces the bug.
- Every change comes with unit tests that cover the happy path, every error it returns, and the
  edge cases that apply to its inputs: empty, zero, limits and one past them, Unicode,
  duplicates and missing optional values.
- Test the expected behavior, not the implementation: assert the observable result (return
  value, error, drawn screen). A test that still passes when the code is wrong is not a test.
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
- Test names describe the behavior they check, like `failed_check_is_unchecked_and_shown`.
- Prefer `assert_eq!` over `assert!` when comparing values, so a failure shows both sides.

## Before implementing

- Read the parts of the README the change touches.
- Reuse what already exists, in this order: code in this repository, a crate already in
  `Cargo.toml`, a new well-maintained crate, and only then code of your own.
- Never add a crate without asking first (and checking its license, maintenance and security
  history), and never use one without reading its documentation.

## After implementing

- All of these must pass (`mise install` provides the toolchain):

  ```sh
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  ```

- Run the app and check the change works, including edge cases: `cargo run -- .` in a scratch
  git repository under the scratch or temp folder, with `OLLAMA_DEFAULT=local` and
  `OLLAMA_LOCAL_HOST` set to an unused local port, so no diff leaves the machine.
- Review the diff: happy paths, failure paths, the code connected to the change, and security.
- If a check cannot be run, say which one and why; never skip it silently.

## Docs and CI

- Never edit `README.md` or `AGENTS.md` without the developer's confirmation, and keep them
  consistent with each other and with the code.
- Pin GitHub Actions by version tag.

## Never invent

- If a requirement or behavior is not specified or not clear, ask the developer; never invent
  one.
