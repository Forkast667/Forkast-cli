# forkast

**Documentation:** <https://joseph-6.gitbook.io/forkast-documentation/>

Replay a Soroban contract's real traffic against another protocol or proposed network settings, see
every changed result and fee, and fail CI when it matters.

## Why it matters for Stellar

Upgrades and settings votes change cost models, limits and host behaviour. `forkast` runs the calls
your users already made through both sides before the vote. It is read-only and needs no keys.
Replay and diffing are done by [Forkast-engine](https://github.com/Forkast667/Forkast-engine); see its
README for how the control check works and for the limitations of the results.

## Install

No release is published yet. Build from source (Rust 1.88 or later):

```sh
git clone https://github.com/Forkast667/Forkast-engine
git clone https://github.com/Forkast667/Forkast-cli
cargo install --path Forkast-cli
```

Pushing a `vX.Y.Z` tag (engine first, then CLI) builds Linux, macOS and Windows archives.

## Five-minute quick start

Offline, using the engine's recorded testnet traffic, from `Forkast-cli/`:

```sh
sh examples/offline.sh
```

Live, against testnet:

```sh
export STELLAR_RPC_URL=<your testnet RPC URL>
forkast replay --contract <CONTRACT_ID> --last 200
```

To produce traffic of your own, `bash examples/testnet/run.sh` deploys a
[small contract](examples/testnet/contract) to testnet, calls it (one call fails on chain) and
replays those ledgers. It needs the `stellar` CLI and the `wasm32v1-none` Rust target. A run in
December 2026 reproduced all 7 transactions; against a 20% CPU repricing, 5 of them would fail
because the instructions they declared no longer suffice.

## Commands

```text
forkast replay --contract C...[,C...] (--from N --to M | --last N) [options]
forkast tx <HASH>... [options]
forkast config targets
```

| Option | Default | Meaning |
|---|---|---|
| `--source rpc\|datalake\|file` | `rpc` | Where history comes from |
| `--rpc-url` / `STELLAR_RPC_URL` | | RPC endpoint (`rpc` and `datalake`) |
| `--datalake-url` / `FORKAST_DATALAKE_URL` | | Galexie lake URL or directory |
| `--file` | | Bundle for `--source file` |
| `--target next\|29\|30` | `next` | Protocol of the target run |
| `--settings-override FILE` | | Network settings changes for the target run ([format](https://github.com/Forkast667/Forkast-engine#configuration)) |
| `--max-txs` | `5000` | Selection limit |
| `--format table\|json\|markdown` | `table` | What goes to stdout |
| `--out FILE` | | Also write the JSON report |
| `--markdown-out FILE` | | Also write the Markdown report |
| `--record FILE` | | Write a bundle that replays this run offline |
| `--fail-on RULES` | | CI gate, see below |

`FORKAST_LOG=forkast=debug` enables debug logging. Prefer the environment variables for URLs that
carry a key.

## `--fail-on`

Comma separated. Any broken rule exits with status 1 and prints it on stderr.

| Rule | Broken when |
|---|---|
| `new-failure` | A call that succeeds now would fail |
| `result-change` | A return value or events differ |
| `any-change` | Anything differs, including CPU or fee |
| `fee:+20%`, `cpu:+20%`, `mem:+20%` | One call rises by more than the percentage |
| `fee:+500` (also `cpu`, `mem`) | One call rises by more than the amount (stroops for fees) |
| `unreliable:25%` | More than this share of transactions failed the control check |
| `no-replay` | Nothing passed the control check |

Add `no-replay` to CI gates: otherwise a run that diffed nothing passes.

| Exit status | Meaning |
|---|---|
| 0 | Success |
| 1 | A `--fail-on` rule was broken |
| 2 | Usage or runtime error |

## Compatibility

Protocols 29 (`soroban-env-host` 29.0.2) and 30 (30.0.1). RPC history is limited to the server's
retention window.

## Security

Never signs or submits. URLs are not printed. See [SECURITY.md](SECURITY.md).

## Contributing and license

[CONTRIBUTING.md](CONTRIBUTING.md), [docs/wave-issues.md](docs/wave-issues.md). Apache-2.0.

## Maintainers

| GitHub |
| --- |
| [precious1joe](https://github.com/precious1joe) |

## Contributors

[![Contributors](https://contrib.rocks/image?repo=Forkast667/Forkast-cli)](https://github.com/Forkast667/Forkast-cli/graphs/contributors)
