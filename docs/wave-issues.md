# Starter Wave issues

Maintainers: copy these into GitHub issues, most valuable first. Every pull request
must say `Closes #<issue>`. Test command for all of them (with `../Forkast-engine` present):

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## 1. HTML report (High, 200)

**Context.** Large reports are hard to read as a table or Markdown.
**Scope.** `--format html` and `--html-out`: one self-contained file with sortable calls.
**Hints.** `src/render.rs`. Escape every contract-controlled string. No external scripts.
**Done when.** A test renders a report whose function name contains HTML and shows it escaped.

## 2. `forkast config settings` to export current network settings (Medium, 150)

**Context.** Writing a settings override means hand-writing XDR JSON.
**Scope.** Fetch the settings from RPC and write them in `SettingsOverride` form for editing.
**Hints.** `NetworkSettings::load` and `entries()` in the engine; `ConfigCommand` in `src/main.rs`.
**Done when.** The exported file, replayed unchanged against the same protocol, yields no diff.

## 3. Report comparison command (Medium, 150)

**Context.** Teams want to know what changed between two runs, for example two release candidates.
**Scope.** `forkast compare a.json b.json` listing calls whose outcome differs.
**Hints.** `Report` already deserializes. Match calls by transaction hash.
**Done when.** Tests cover added, removed and changed calls.

## 4. Per-function summary (Medium, 150)

**Context.** Hundreds of rows hide which entry point regressed.
**Scope.** Group changed calls by function in table and Markdown output.
**Hints.** `src/render.rs`.
**Done when.** Output shows count, new failures and median fee change per function.

## 5. Config file for repeated runs (Medium, 150)

**Context.** Long command lines are repeated in every pipeline.
**Scope.** `--config forkast.toml` for contracts, target and rules; flags win. Never read URLs
with keys from the file.
**Hints.** `Common` in `src/main.rs`.
**Done when.** Precedence is tested and documented.

## 6. Shell completions (Trivial, 100)

**Context.** The flag set is long.
**Scope.** `forkast completions <shell>` using `clap_complete` (pin the version from crates.io).
**Hints.** `Command` in `src/main.rs`.
**Done when.** A test checks bash output mentions every subcommand.

## 7. `--quiet` flag (Trivial, 100)

**Context.** CI users who only write files do not want stdout.
**Scope.** Suppress stdout and progress; keep `fail-on` messages on stderr.
**Hints.** `execute` in `src/main.rs`.
**Done when.** A CLI test asserts empty stdout and a written `--out` file.
