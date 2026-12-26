#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
CLI="${SOLIDCRAFT_CLI:-solidcraft-cli}"
(cd crate && cargo test --quiet && cargo build --release --target wasm32-unknown-unknown)
wasm-tools component new crate/target/wasm32-unknown-unknown/release/workshop_jigs.wasm -o workshop-jigs/workshop-jigs.wasm
"$CLI" plugin check workshop-jigs
"$CLI" plugin test workshop-jigs --require-cases
SOLIDCRAFT_CLI="$CLI" node scripts/check-reuse.mjs workshop-jigs
rm -f workshop-jigs.zip
(cd workshop-jigs && zip -rq ../workshop-jigs.zip plugin.json workshop-jigs.wasm icons)
echo "done: workshop-jigs.zip"
