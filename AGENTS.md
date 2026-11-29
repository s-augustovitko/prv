# AI Instructions

This file is the source of truth for any AI assistant working in this repository.
Every rule below MUST always be followed.

## Main focus

The code must be very easy to read and as simple as possible.
The same coding patterns are used everywhere, so any part of the code reads like the rest.

## Writing code

- Follow the KISS principle (Keep It Stupid Simple): write the simplest code that works.
- Use the same coding patterns that already exist in the codebase.
- Do not add a trait, generic, macro or new module unless the code or its tests need it now.
- Every file has one clear purpose and stays short: under 300 lines, not counting tests. When a
  file grows past that, split it by topic into submodules (`src/<module>/<topic>.rs`); each can
  add its own `impl` block to the module's types. Import names from where they are defined.
- Do not create tight coupling between modules. `ui.rs` only draws state and `main.rs` only
  wires things together; the logic lives in the other modules.
- Variable and function names must be self-descriptive.
- Only add a comment when the code cannot express something on its own.
  Every comment must be short and concise. Use `///` on items and `//` only inside functions.

## Rust

- Write idiomatic Rust for edition 2024.
- Fallible functions return `Result<T, String>` with a message the user can read.
  Use `?` to pass errors up.
- Never use `unwrap()`, `expect()`, `panic!` or `unsafe`.
- Borrow (`&str`, `&[T]`, `&Path`) instead of taking ownership when the function does not
  need to own the value. Do not add lifetimes to a struct just to avoid a cheap clone.
- Keep items private unless another module needs them.
- Use an iterator chain when it is short and clear, and a `for` loop when it is not.
- Keep side effects (network, files, processes, env vars) at the edges of the code.

## Linting

- Strict lints are configured in `Cargo.toml` (`[lints]`). Never silence a lint with
  `#[allow]`; change the code instead. If a lint makes the code harder to read, ask the
  developer before allowing it in `Cargo.toml`.

## Testing

- Every change comes with unit tests. Cover the happy path, edge cases and error scenarios.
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

- Check if another part of the code already does the same thing. If it does, reuse it.
- Check the installed crates in `Cargo.toml` before implementing something yourself.
- Never add a crate without asking first, and never use one without reading its documentation.

## After implementing

- All of these must pass (`mise install` provides the toolchain):

  ```sh
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  ```

- Run the app and check the change works, including edge cases.

## Never invent

- Never invent anything that was not explicitly asked for.
- If something is not clear or not specified, ask the developer.
