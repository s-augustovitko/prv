# prv

A terminal app for reviewing GitHub PRs, or the uncommitted changes in your own repository. It sorts the changes into tabs: real changes, unit tests, functional tests, blackbox tests, and no-op changes (formatting, comments, renames). It shows the files as a folder tree and remembers which files you've reviewed.

No-op detection uses Ollama's [Clef](https://ollama.com/library/clef) decision model, running either locally or on Ollama Cloud.

## Requirements

- Rust (edition 2024): run `mise install` to get the pinned toolchain from `mise.toml`, or use any Rust 1.88+
- Optional: [`gh`](https://cli.github.com/), logged in (`gh auth login`). It is needed for PRs and approving them; `prv .` works without it
- Ollama with Clef: run `ollama pull clef` for local use, or have an Ollama Cloud API key
- Optional, for AI grouping: the [`claude`](https://claude.com/claude-code) CLI, logged in, or any AI provider with an OpenAI-compatible API (see `GROUPING_PROVIDER` below)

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
cp .example.env ~/.config/prv/.env
```

Edit `~/.config/prv/.env`:

- `OLLAMA_DEFAULT`: `local` or `cloud`, which Ollama prv uses
- `OLLAMA_LOCAL_HOST`: the address of the local Ollama, `http://localhost:11434` by default
- `OLLAMA_CLOUD_HOST`: the address of Ollama Cloud, `https://ollama.com` by default
- `OLLAMA_API_KEY`: your Ollama Cloud key, only needed (and only sent) with `OLLAMA_DEFAULT=cloud`
- `OLLAMA_MODEL`: the Ollama model that checks the hunks, `clef` by default
- `NOOP_THRESHOLD`: how sure (in %, above 0 and up to 100) Clef must be that a hunk is a no-op to move it to the No-ops tab, 95 by default
- `WARNING_THRESHOLD`: from how sure (in %) a hunk is marked as probably a no-op, staying in its tab; 90 by default (or `NOOP_THRESHOLD` if that is lower), and at most `NOOP_THRESHOLD`
- `GROUPING_PROVIDER`: what groups files with `g`: `claude` (the default, the `claude` CLI) or `openai`, any server with the OpenAI chat completions API, like OpenAI, OpenRouter, Gemini or a local Ollama
- `GROUPING_URL`: for `openai`, the API address up to its version, like `https://api.openai.com/v1` or `http://localhost:11434/v1`
- `GROUPING_MODEL`: for `openai`, the model to ask, like `gpt-4o-mini` or `llama3.1`
- `GROUPING_API_KEY`: for `openai`, sent as `Authorization: Bearer`; leave it empty for a local server
- `MAX_UNTRACKED_LISTED`: for `prv .`, how many untracked files are listed at most, 1000 by default
- `MAX_UNTRACKED_FILES`: for `prv .`, how many of the listed untracked files are read at most, 300 by default
- `MAX_UNTRACKED_TOTAL_BYTES`: for `prv .`, how many bytes of untracked files are read at most, 10485760 (10 MiB) by default
- `GROUPING_MAX_FILES`: how many files are sent to the grouping AI at most, 300 by default; the rest go to "Ungrouped"
- `GROUPING_MAX_CHARS`: how many characters of the files' changes are sent to the grouping AI at most, 200000 by default (fits a 128k token model)

The `openai` provider asks for the groups' JSON schema, and asks again without it if the server rejects it; the answer is then read from the model's text. A local model needs a context window large enough for the prompt (with Ollama, raise `OLLAMA_CONTEXT_LENGTH` for big PRs).

If `XDG_CONFIG_HOME` is set, the file is `$XDG_CONFIG_HOME/prv/.env` instead. A real environment variable takes precedence over that file, unless it is blank. A `.env` in the current directory is never read, so a repo cannot send your API key or its diffs to another host.

## Usage

```sh
prv                 # pick from PRs that request your review, plus your own PRs
prv <pr-url>        # open a PR by URL
prv <number>        # open a PR in the current repo
prv .               # review the uncommitted changes of the repo you are in
```

`prv .` shows everything not committed yet, staged or not (`git diff HEAD`), plus the untracked files when there are any. Untracked files are treated like any change: their contents are checked by Clef (on Ollama Cloud with `OLLAMA_DEFAULT=cloud`) and sent to the grouping AI, so keep secrets out of them or in `.gitignore`. To keep a missing `.gitignore` from flooding prv, how many untracked files are read is limited (`MAX_UNTRACKED_*` above).

In the file list, `[x]` is a fully staged file, `[~]` a partly staged one and `[ ]` an unstaged one; a red `!` marks a file in conflict until it is staged.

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
