# prv

A terminal app for reviewing GitHub PRs, or the uncommitted changes in your own repository. It sorts the changes into tabs: real changes, unit tests, functional tests, blackbox tests, and no-op changes (formatting, comments, renames). It shows the files as a folder tree and remembers which files you've reviewed.

No-op detection uses Ollama's [Clef](https://ollama.com/library/clef) decision model, running either locally or on Ollama Cloud.

## Requirements

- Rust (edition 2024): run `mise install` to get the pinned toolchain from `mise.toml`, or use any Rust 1.89+
- Optional: [`gh`](https://cli.github.com/), logged in (`gh auth login`). It is needed for PRs and approving them; `prv .` works without it
- Ollama with Clef: run `ollama pull clef` for local use, or have an Ollama Cloud API key
- Optional, for AI grouping: the [`claude`](https://claude.com/claude-code) CLI, logged in, or any AI provider with an OpenAI-compatible API (see `grouping.provider` below)

## Install

```sh
git clone <this-repo> && cd prv
cargo build --release
install -m 755 target/release/prv ~/.local/bin/prv
```

Make sure `~/.local/bin` is on your `PATH`.

## Configure

```sh
mkdir -p ~/.config/prv
cp .example.yaml ~/.config/prv/config.yaml
chmod 600 ~/.config/prv/config.yaml
```

Edit `~/.config/prv/config.yaml`. Each setting below is its key in the file, then the environment variable that sets it too:

- `ollama.default` (`OLLAMA_DEFAULT`): `local` or `cloud`, which Ollama prv uses
- `ollama.local_host` (`OLLAMA_LOCAL_HOST`): the address of the local Ollama, `http://localhost:11434` by default
- `ollama.cloud_host` (`OLLAMA_CLOUD_HOST`): the address of Ollama Cloud, `https://ollama.com` by default
- `ollama.api_key` (`OLLAMA_API_KEY`): your Ollama Cloud key, only needed (and only sent) with `ollama.default: cloud`
- `ollama.model` (`OLLAMA_MODEL`): the Ollama model that checks the hunks, `clef` by default
- `thresholds.noop` (`NOOP_THRESHOLD`): how sure (in %, above 0 and up to 100) Clef must be that a hunk is a no-op to move it to the No-ops tab, 95 by default
- `thresholds.warning` (`WARNING_THRESHOLD`): from how sure (in %) a hunk is marked as probably a no-op, staying in its tab; 90 by default (or `thresholds.noop` if that is lower), and at most `thresholds.noop`
- `grouping.provider` (`GROUPING_PROVIDER`): what groups files with `g`: `claude` (the default, the `claude` CLI) or `openai`, any server with the OpenAI chat completions API, like OpenAI, OpenRouter, Gemini or a local Ollama
- `grouping.url` (`GROUPING_URL`): for `openai`, the API address up to its version, like `https://api.openai.com/v1` or `http://localhost:11434/v1`
- `grouping.model` (`GROUPING_MODEL`): for `openai`, the model to ask, like `gpt-4o-mini` or `llama3.1`
- `grouping.api_key` (`GROUPING_API_KEY`): for `openai`, sent as `Authorization: Bearer`; leave it empty for a local server
- `max_untracked.listed` (`MAX_UNTRACKED_LISTED`): for `prv .`, how many untracked files are listed at most, 1000 by default
- `max_untracked.files` (`MAX_UNTRACKED_FILES`): for `prv .`, how many of the listed untracked files are read at most, 300 by default
- `max_untracked.total_bytes` (`MAX_UNTRACKED_TOTAL_BYTES`): for `prv .`, how many bytes of untracked files are read at most, 10485760 (10 MiB) by default
- `grouping.max_files` (`GROUPING_MAX_FILES`): how many files are sent to the grouping AI at most, 300 by default; the rest go to "Ungrouped"
- `grouping.max_chars` (`GROUPING_MAX_CHARS`): how many characters of the files' changes are sent to the grouping AI at most, 200000 by default (fits a 128k token model)
- `clef.workers` (`CLEF_WORKERS`): how many hunks are checked by Ollama at once, 4 by default; lower it for a local Ollama on a small machine
- `clef.timeout_seconds` (`CLEF_TIMEOUT_SECONDS`): how long Ollama may take to check one hunk, 180 by default, at most 86400 (a day)
- `grouping.timeout_seconds` (`GROUPING_TIMEOUT_SECONDS`): how long the grouping AI (`claude` or the `openai` server) may take to answer, 180 by default, at most 86400 (a day)
- `test_folders.functional` (`FUNCTIONAL_TEST_FOLDERS`): folder names whose files go to the Functional tab, like `[e2e, integration-test]`. By default, a file in an `integration-test` folder, or in a top-level folder named like a test folder (`tests`, `e2e-tests`), is a functional test; once set, only the listed folders are
- `test_folders.blackbox` (`BLACKBOX_TEST_FOLDERS`): folder names whose files go to the Blackbox tab, `[blackbox_tests]` by default; a file name with `blackbox` in it is a blackbox test too
- `test_folders.unit` (`UNIT_TEST_FOLDERS`): folder names whose files go to the Unit tab, `[test, tests, __tests__, spec]` by default
- `test_folders.unit_suffixes` (`UNIT_TEST_SUFFIXES`): endings of a file name (without its extension) that make it a unit test, `[.test, .spec, _test, _tests, _spec, Test, Tests]` by default; files named `test`, `tests` or starting with `test_` are unit tests too

A file is put in the first tab that matches: Functional folders, then Blackbox, then (by default) a top-level test folder, then Unit.

The `openai` provider asks for the groups' JSON schema, and asks again without it if the server rejects it; the answer is then read from the model's text. A local model needs a context window large enough for the prompt (with Ollama, raise `OLLAMA_CONTEXT_LENGTH` for big PRs).

The test folder settings are YAML lists in the file and comma-separated lists in a variable, like `UNIT_TEST_FOLDERS=test,spec`. An unknown key in the file stops prv with its line.

If `XDG_CONFIG_HOME` is set, the file is `$XDG_CONFIG_HOME/prv/config.yaml` instead. A real environment variable takes precedence over that file, unless it is blank. Nothing in the current directory is read, so a repo cannot send your API key or its diffs to another host.

A file holding an API key must be private: if other users can open it, prv stops and shows the `chmod 600` command that fixes it. To keep keys out of the file, set `OLLAMA_API_KEY` and `GROUPING_API_KEY` in your environment instead. The old `~/.config/prv/.env` is no longer read: prv stops until its settings are moved to `config.yaml` and it is deleted.

## Usage

```sh
prv                 # pick from PRs that request your review, plus your own PRs
prv <pr-url>        # open a PR by URL
prv <number>        # open a PR in the current repo
prv .               # review the uncommitted changes of the repo you are in
```

`prv .` shows everything not committed yet, staged or not (`git diff HEAD`), plus the untracked files when there are any. Untracked files are treated like any change: their contents are checked by Clef (on Ollama Cloud with `ollama.default: cloud`) and sent to the grouping AI, so keep secrets out of them or in `.gitignore`. To keep a missing `.gitignore` from flooding prv, how many untracked files are read is limited (`max_untracked` above).

While `prv .` is open, it refreshes on its own when a file changes or a git command run outside prv (like `git add` or `git checkout`) changes the index. Files git ignores and the rest of `.git` are not watched, and `r` still refreshes by hand.

In the file list, `[x]` (green) is a fully staged file, `[~]` (yellow) a partly staged one and `[ ]` an unstaged one; a folder or group is `[~]` when only some of its files are staged. A partly staged file's diff shows its unstaged changes, then its staged ones. A red `!` marks a file in conflict until it is staged.

While a commit, pull or push runs, prv steps aside and gives git the terminal, so an SSH passphrase, a new host's fingerprint, a password or a signing PIN can be typed as usual; prv comes back when git is done. Ctrl-C there cancels only git, and prv stays open.

Press `?` inside the app to see every key. The main ones:

| Key | Action |
|---|---|
| `Tab` / `1`–`5` | switch tab |
| `j` / `k`, arrow keys | move or scroll |
| `h` / `l` | focus the file list or the diff |
| `<` / `>` | scroll the diff sideways |
| `space` | mark a file (or folder, or group) as reviewed; in `prv .` it stages or unstages it (not while the file still has conflict markers) |
| `g` | group files with AI, or ungroup |
| `G` | ask the AI to group files again, replacing the saved groups |
| `Enter` | collapse or expand the selected folder or group |
| `u` | jump to the next unreviewed file; in `prv .`: next unstaged file |
| `/` | search the diff (in the PR list: filter PRs) |
| `n` / `N` | next / previous search match |
| `r` | refresh the PR or local changes; hunks whose check failed stay unchecked |
| `R` | check unchecked hunks again (after an Ollama error, also after a refresh) |
| `C` | commit the staged files (`prv .` only) |
| `p` / `P` | `git pull` / `git push` (`prv .` only) |
| `A` | approve the PR, after a `y` to confirm (PRs only, needs `gh`) |
| `o` | open the PR in the browser (not for local changes) |
| `Esc` | clear the search, or go back to the PR list (also from an error, or while a PR loads); without `gh` it quits |
| click | switch tab, select a file, focus a panel; click a selected folder or group to collapse or expand it |
| double click | on a file, the same as `space` |
| mouse wheel | move in the file list, scroll the diff |
| `q` | quit; while a git command or approval runs, it (and Ctrl-C) asks you to wait instead, so git is never stopped halfway |

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo llvm-cov --ignore-filename-regex test_support   # coverage, needs cargo-llvm-cov
```
