#!/usr/bin/env sh
# Replays the recorded testnet traffic against a 20% CPU repricing. No network needed.
# Run from the repository root, with ../Forkast-engine checked out.
set -eu
fixtures=../Forkast-engine/tests/fixtures
cargo run --release --quiet -- replay \
  --source file \
  --file "$fixtures/testnet.bundle.json" \
  --contract "$(tr -s '[:space:]' ',' < "$fixtures/contracts.txt" | sed 's/,$//')" \
  --settings-override examples/cpu-plus-20.json
