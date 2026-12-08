# Contributing

Issues for Stellar Wave contributors are listed in [docs/wave-issues.md](docs/wave-issues.md).
Comment on an issue before starting, and put `Closes #<issue>` in the pull request.

## Setup

Rust 1.88 or later, with [Forkast-engine](https://github.com/Forkast667/Forkast-engine)
cloned next to this repository (`../Forkast-engine`).

## Checks (CI runs the same)

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Use Conventional Commits. Replay logic belongs in the engine; this repository only
parses arguments, renders reports and applies `--fail-on` rules.
