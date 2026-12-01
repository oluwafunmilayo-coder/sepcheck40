#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/home/mxr/.cache/soroban29-target}"

echo "1/4 Running full sepcheck40 Rust & E2E test suite..."
cargo test -j 2
rm -rf test_snapshots

echo "2/5 Running full 7-method SEP-40 interface conformance suite..."
cargo run -q -- conformance --format markdown >/dev/null

echo "3/5 Running live Soroban host oracle resilience suite..."
cargo run -q -- resilience --format markdown >/dev/null

echo "4/5 Running comparative safe vs vulnerable lending consumer audit..."
cargo run -q -- compare --format json >/dev/null

echo "5/5 Auditing sample price feed and oracle metadata..."
cargo run -q -- verify-feed examples/fixtures/price_ticks.json --format markdown >/dev/null
META_TMP="$(mktemp -t sepcheck40-meta-XXXXXX.json)"
trap 'rm -f "$META_TMP"' EXIT
printf '{"base":{"Stellar":"USD"},"decimals":14,"resolution":300,"assets":[{"Stellar":"XLM"}]}' > "$META_TMP"
cargo run -q -- verify-metadata "$META_TMP" --format json >/dev/null

echo "All sepcheck40 verification checks passed."
