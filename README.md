# prv

A terminal app for reviewing GitHub PRs, or the uncommitted changes of your own repository. It sorts changes into tabs (real changes, unit tests, functional tests, blackbox tests, no-ops like formatting, comments and renames), shows files as a folder tree, and remembers what you reviewed.

No-ops are found by a decision model, Ollama's [Clef](https://ollama.com/library/clef) by default (local or Ollama Cloud), or by any chat model through an OpenAI-compatible API or the `claude` CLI.

> **Tip:** a decision model like Clef is the better fit for no-op checks: it is built to answer a yes/no question with a probability, and the PR's text is harder to use to steer it than a chat model.

## Requirements

- Rust (edition 2024): `mise install` gets the pinned toolchain from `mise.toml`, or use Rust 1.89+
- For the default checks: Ollama with Clef (`ollama pull clef`), or an Ollama Cloud API key
- Optional: [`gh`](https://cli.github.com/), logged in (`gh auth login`), for PRs and approving them; `prv .` works without it
- Optional, for AI grouping: the [`claude`](https://claude.com/claude-code) CLI, logged in, or an OpenAI-compatible API

## Install

```sh
git clone <this-repo> && cd prv
cargo build --locked --release
install -m 755 target/release/prv ~/.local/bin/prv   # ~/.local/bin must be on your PATH
```

## Configure

```sh
mkdir -p ~/.config/prv
cp .example.yaml ~/.config/prv/config.yaml   # every setting, with its default
chmod 600 ~/.config/prv/config.yaml
```

Nothing is required: with no file, checks use Clef on a local Ollama and grouping uses the `claude` CLI. What you pick can make settings required:

- `openai` as `check.provider` needs `check.url` and `check.model`; as `grouping.provider`, `grouping.url` and `grouping.model`
- `decision.default: cloud` needs `decision.api_key`; without it prv starts, but hunks stay unchecked

A missing required setting or a wrong value stops prv at startup and names the setting. So do an unknown key in the file and the old names: the `ollama:` and `clef:` sections and the old `OLLAMA_*` and `CLEF_*` variables are now `decision` and `check`. Ollama's own variables, like `OLLAMA_API_KEY` and `OLLAMA_CONTEXT_LENGTH`, are left alone and not read: set `DECISION_API_KEY` instead.

The file is `$XDG_CONFIG_HOME/prv/config.yaml` when that is set. Each setting can also come from the environment variable in the table, which wins over the file unless it is blank. Lists are YAML lists in the file and comma-separated in a variable, like `UNIT_TEST_FOLDERS=test,spec`. Nothing in the current directory is read, so a repo cannot send your API key or diffs elsewhere. The old `~/.config/prv/.env` stops prv until its settings are moved to `config.yaml` and it is deleted.

A file holding an API key must be private: otherwise prv stops and shows the `chmod 600` that fixes it. To keep keys out of the file, set `DECISION_API_KEY`, `CHECK_API_KEY` and `GROUPING_API_KEY` in your environment.

### No-op checks

| Setting | Variable | Default | |
|---|---|---|---|
| `check.provider` | `CHECK_PROVIDER` | `decision` | `decision` (the model below), `openai` (any OpenAI chat completions API) or `claude` (the CLI) |
| `check.url` | `CHECK_URL` | | `openai`: the API address up to its version, like `https://api.openai.com/v1` or `http://localhost:11434/v1` |
| `check.model` | `CHECK_MODEL` | | `openai`: the model, like `gpt-4o-mini` |
| `check.api_key` | `CHECK_API_KEY` | | `openai`: sent as `Authorization: Bearer`; empty for a local server |
| `check.workers` | `CHECK_WORKERS` | 4 | check requests sent at once; lower it for a local model on a small machine |
| `check.batch_size` | `CHECK_BATCH_SIZE` | 10 | hunks of one file per request for `openai` and `claude` (at most 60 KiB); the decision model takes one at a time |
| `check.timeout_seconds` | `CHECK_TIMEOUT_SECONDS` | 180 | how long one check request may take, at most 86400 |
| `decision.default` | `DECISION_DEFAULT` | `local` | which Ollama the decision model runs on: `local` or `cloud` |
| `decision.local_host` | `DECISION_LOCAL_HOST` | `http://localhost:11434` | the local Ollama |
| `decision.cloud_host` | `DECISION_CLOUD_HOST` | `https://ollama.com` | Ollama Cloud |
| `decision.api_key` | `DECISION_API_KEY` | | the Ollama Cloud key, only sent with `cloud` |
| `decision.model` | `DECISION_MODEL` | `clef` | the decision model |
| `thresholds.noop` | `NOOP_THRESHOLD` | 95 | how sure (%, above 0 to 100) the check must be to move a hunk to No-ops |
| `thresholds.warning` | `WARNING_THRESHOLD` | 90 | from how sure (%) a hunk is marked probably a no-op in its tab; at most `thresholds.noop`, which is the default when lower |

A chat model gets up to `check.batch_size` hunks of one file per request, so one file's text cannot sway another file's checks; each hunk is fenced as data, and answers how sure it is, from 0 to 100, that each is a no-op. A hunk it leaves out, or answers badly, stays unchecked; `R` asks again.

### Grouping

| Setting | Variable | Default | |
|---|---|---|---|
| `grouping.provider` | `GROUPING_PROVIDER` | `claude` | `claude` (the CLI) or `openai` (any OpenAI chat completions API, like OpenAI, OpenRouter, Gemini or Ollama) |
| `grouping.url` | `GROUPING_URL` | | `openai`: the API address up to its version |
| `grouping.model` | `GROUPING_MODEL` | | `openai`: the model |
| `grouping.api_key` | `GROUPING_API_KEY` | | `openai`: sent as `Authorization: Bearer`; empty for a local server |
| `grouping.max_files` | `GROUPING_MAX_FILES` | 300 | files sent at most; the rest go to "Ungrouped" |
| `grouping.max_chars` | `GROUPING_MAX_CHARS` | 200000 | characters of changes sent at most (fits a 128k token model) |
| `grouping.timeout_seconds` | `GROUPING_TIMEOUT_SECONDS` | 180 | how long the answer may take, at most 86400 |

The `openai` providers ask for a JSON schema, and ask again without it if the server rejects it; the answer is then read from the model's text. A local model needs a context window big enough for the prompt (with Ollama, raise `OLLAMA_CONTEXT_LENGTH` for big PRs).

### Untracked files and test folders

| Setting | Variable | Default | |
|---|---|---|---|
| `max_untracked.listed` | `MAX_UNTRACKED_LISTED` | 1000 | `prv .`: untracked files listed at most |
| `max_untracked.files` | `MAX_UNTRACKED_FILES` | 300 | `prv .`: listed untracked files read at most |
| `max_untracked.total_bytes` | `MAX_UNTRACKED_TOTAL_BYTES` | 10485760 | `prv .`: bytes of untracked files read at most (10 MiB) |
| `test_folders.functional` | `FUNCTIONAL_TEST_FOLDERS` | | folders whose files go to Functional, like `[e2e, integration-test]` |
| `test_folders.blackbox` | `BLACKBOX_TEST_FOLDERS` | `[blackbox_tests]` | folders whose files go to Blackbox; a file name with `blackbox` counts too |
| `test_folders.unit` | `UNIT_TEST_FOLDERS` | `[test, tests, __tests__, spec]` | folders whose files go to Unit |
| `test_folders.unit_suffixes` | `UNIT_TEST_SUFFIXES` | `[.test, .spec, _test, _tests, _spec, Test, Tests]` | file name endings (before the extension) that make a unit test; files named `test`, `tests` or starting with `test_` are too |

Without `test_folders.functional`, files in an `integration-test` folder, or in a top-level folder named like a test folder (`tests`, `e2e-tests`), are functional tests; once set, only the listed folders are. A file goes to the first tab that matches: Functional, Blackbox, the top-level test folder guess, then Unit.

## Usage

```sh
prv                 # pick from PRs that request your review, plus your own PRs
prv <pr-url>        # open a PR by URL
prv <number>        # open a PR in the current repo
prv .               # review the uncommitted changes of the repo you are in
```

`prv .` shows everything not committed yet, staged or not (`git diff HEAD`), plus untracked files. Their contents are sent to the check provider and the grouping AI like any change, so keep secrets out of them or in `.gitignore`; how many are read is limited (`max_untracked` above). It refreshes on its own when a file or the git index changes (ignored files and `.git` are not watched); `r` refreshes by hand.

In the file list:

- Without groups, a `/` row at the top holds every file of the tab: `space` on it marks (in `prv .`, stages) them all, `Enter` collapses it.
- `[x]` (green) is fully staged, `[~]` (yellow) partly staged, `[ ]` unstaged; a folder or group is `[~]` when only some of its files are staged. The diff panel shows unstaged changes in a box above the staged ones, each scrolling on its own; when the selection has only one kind, its box fills the panel.
- A red `!` marks a file in conflict until it is staged.

Files are grouped only when you ask: a review always opens without groups. Groups are saved per tab, so `g` shows them again without asking the AI.

During a commit, pull or push, prv gives git the terminal, so passphrases, fingerprints, passwords and signing PINs work as usual; prv comes back when git is done, and Ctrl-C there cancels only git.

Press `?` inside the app to see every key. The main ones:

| Key | Action |
|---|---|
| `Tab` / `1`–`5` | switch tab |
| `j` / `k`, arrow keys | move or scroll |
| `h` / `l` | focus the file list or the diff; in `prv .`: step through the file list, the unstaged box and the staged box |
| `<` / `>` | scroll the diff sideways |
| `space` | mark a file (or folder, or group) as reviewed; in `prv .` it stages or unstages it (not while the file still has conflict markers) |
| `g` | group the files of this tab with AI, or ungroup them |
| `G` | ask the AI to group this tab again, replacing its saved groups |
| `Enter` | collapse or expand the selected folder or group |
| `u` | jump to the next unreviewed file; in `prv .`: next unstaged file |
| `f` | jump to the folder of the selected file or folder; again: one level up, to its group or `/` |
| `/` | search the diff (in the PR list: filter PRs) |
| `n` / `N` | next / previous search match |
| `r` | refresh the PR or local changes; hunks whose check failed stay unchecked |
| `R` | check unchecked hunks again (after a check error, also after a refresh) |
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
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo llvm-cov --ignore-filename-regex test_support   # coverage, needs cargo-llvm-cov
```
