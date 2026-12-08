#!/usr/bin/env bash
# Deploys a small contract to testnet, calls it, then replays that traffic.
#
# Needs: cargo with the wasm32v1-none target, the stellar CLI, curl.
# Keys are generated for this run only, funded by Friendbot and deleted on exit.
#
# Usage, from the repository root:  bash examples/testnet/run.sh [OUTPUT_DIR]
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
rpc=${STELLAR_RPC_URL:-https://soroban-testnet.stellar.org}
out=${1:-$(mktemp -d)}
mkdir -p "$out"
keys=$(mktemp -d)
trap 'rm -rf "$keys"' EXIT

network=(--network testnet --config-dir "$keys")

latest_ledger() {
  curl -sf -X POST -H 'content-type: application/json' "$rpc" \
    -d '{"jsonrpc":"2.0","id":1,"method":"getLatestLedger"}' |
    sed -n 's/.*"sequence":\([0-9]*\).*/\1/p'
}

# Public testnet endpoints drop requests now and then.
retry() {
  local attempt
  for attempt in 1 2 3 4; do
    "$@" && return 0
    echo "Attempt $attempt failed, retrying" >&2
    sleep 5
  done
  "$@"
}

echo "Building the contract"
stellar contract build --manifest-path "$here/contract/Cargo.toml" --out-dir "$out" >/dev/null

echo "Creating two throwaway testnet accounts"
retry stellar keys generate alice --fund --overwrite "${network[@]}"
retry stellar keys generate bob --fund --overwrite "${network[@]}"

from=$(latest_ledger)

echo "Deploying"
id=$(retry stellar contract deploy --wasm "$out/forkast_example_counter.wasm" \
  --source-account alice "${network[@]}")
echo "$id" >"$out/contract-id.txt"

invoke() {
  local who=$1
  shift
  retry stellar contract invoke --id "$id" --source-account "$who" --send=yes "${network[@]}" -- "$@"
}

echo "Sending traffic to $id"
invoke alice increment
invoke alice increment
invoke alice work --rounds 20000
invoke alice claim

# A call that fails on chain: it simulates successfully, then the contract is
# closed before the transaction is submitted.
stellar contract invoke --id "$id" --source-account bob --build-only "${network[@]}" -- claim |
  stellar tx simulate --source-account bob "${network[@]}" >"$out/late-claim.xdr"
invoke alice close
stellar tx sign --sign-with-key bob "${network[@]}" <"$out/late-claim.xdr" |
  stellar tx send "${network[@]}" >/dev/null 2>&1 ||
  echo "The late claim failed on chain, as intended"
rm -f "$out/late-claim.xdr"

to=$(latest_ledger)

# FORKAST_BIN runs an already built binary instead.
forkast() {
  if [ -n "${FORKAST_BIN:-}" ]; then
    "$FORKAST_BIN" "$@"
  else
    cargo run --release --quiet --manifest-path "$repo/Cargo.toml" -- "$@"
  fi
}

echo
echo "Replaying ledgers $from..$to against protocol 29"
STELLAR_RPC_URL=$rpc forkast replay --contract "$id" --from "$from" --to "$to" \
  --target 29 --record "$out/bundle.json" --out "$out/report-p29.json"

echo
echo "Replaying the same traffic against a 20% CPU repricing"
forkast replay --contract "$id" --source file --file "$out/bundle.json" \
  --settings-override "$repo/examples/cpu-plus-20.json" --out "$out/report-cpu.json"

echo
echo "Reports and the offline bundle are in $out"
