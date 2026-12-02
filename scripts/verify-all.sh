#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
evidence="${SEPCHECK40_EVIDENCE_DIR:-target/review-evidence}"
build="${CARGO_TARGET_DIR:-target}"
mkdir -p "$evidence"
summary="$evidence/commands.txt"

{
    printf 'Base commit: '
    git rev-parse HEAD
    git status --short
    git diff HEAD --check
    rustc --version
    cargo --version
    stellar --version
} > "$evidence/environment.txt" 2>&1
: > "$summary"

run() {
    local expected=$1 name=$2 actual=0
    shift 2
    printf '[%s] $' "$name" | tee -a "$summary"
    printf ' %q' "$@" | tee -a "$summary"
    printf '\n' | tee -a "$summary"
    "$@" > "$evidence/$name.stdout" 2> "$evidence/$name.stderr" || actual=$?
    printf 'exit=%d expected=%d\n' "$actual" "$expected" | tee -a "$summary"
    if [[ "$actual" != "$expected" ]]; then
        cat "$evidence/$name.stdout" "$evidence/$name.stderr" >&2
        return 1
    fi
}

run 0 fmt cargo fmt --all -- --check
run 0 clippy cargo clippy --locked --workspace --all-targets -- -D warnings
run 0 tests cargo test --locked --workspace
run 0 build-cli cargo build --locked --bin sepcheck40
run 0 build-oracle-wasm stellar contract build --locked --optimize=false --package sepcheck40-oracle-fixture
run 0 build-consumer-wasm stellar contract build --locked --optimize=false --package sepcheck40-consumer-fixture

bin="$build/debug/sepcheck40"
oracle="$build/wasm32v1-none/release/sepcheck40_oracle_fixture.wasm"
consumer="$build/wasm32v1-none/release/sepcheck40_consumer_fixture.wasm"
run 0 hashes sha256sum "$oracle" "$consumer" "$bin" Cargo.lock \
    vendor/script3-sep40/src/testutils/mock_sep_40_oracle.wasm
run 0 oracle-spec stellar contract info interface --wasm "$oracle" --output json
run 0 consumer-spec stellar contract info interface --wasm "$consumer" --output json
run 0 conformance "$bin" conformance --oracle-wasm "$oracle"
run 0 resilience "$bin" resilience --oracle-wasm "$oracle" --consumer-wasm "$consumer"
run 0 compare "$bin" compare --oracle-wasm "$oracle" --consumer-wasm "$consumer"
run 0 compare-markdown "$bin" compare --oracle-wasm "$oracle" --consumer-wasm "$consumer" --format markdown
run 1 script3 "$bin" conformance --script3
run 0 feed "$bin" verify-feed examples/fixtures/price_ticks.json --max-deviation-bps 500
run 0 metadata "$bin" verify-metadata examples/fixtures/oracle_metadata.json
run 1 feed-rejection "$bin" verify-feed examples/fixtures/failing_ticks.json \
    --now 1699999800 --max-age 300 --format sarif
run 2 invalid-option "$bin" compare --max-deviation-bps 500
run 2 missing-wasm "$bin" conformance --oracle-wasm "$evidence/MISSING.wasm"
run 2 invalid-wasm "$bin" conformance --oracle-wasm examples/fixtures/failing_ticks.json

python3 - "$evidence" <<'PY'
import json
import sys
from pathlib import Path

directory = Path(sys.argv[1])

def report(name):
    return json.loads((directory / (name + ".stdout")).read_text())

interface = report("conformance")
assert interface["backend"] == "local-wasm", interface
assert len(interface["outcomes"]) == 19, interface
assert all(item["passed"] for item in interface["outcomes"]), interface

comparison = report("compare")
assert comparison["backend"] == "oracle=wasm, consumer=wasm", comparison
cases = {item["scenario"]: item for item in comparison["outcomes"]}
assert len(cases) == 8 and all(item["passed"] for item in cases.values())
for name in ("stale_price_fault_rejected", "future_quote_rejected"):
    safe, control = cases[name]["states"]
    assert safe["policy_enforced"] and safe["before"] == safe["after"], safe
    assert not control["policy_enforced"] and control["after"]["debt"] == "8000", control
safe, control = cases["zero_price_fault_rejected"]["states"]
assert safe["before"] == safe["after"] and safe["after"]["collateral_value"] == "20000", safe
assert control["before"]["collateral_value"] == "20000" and control["after"]["collateral_value"] == "0", control
failures = [item for item in report("script3")["outcomes"] if not item["passed"]]
assert len(failures) == 3, failures
assert all(item["scenario"].endswith("_unknown_asset") for item in failures), failures
sarif = report("feed-rejection")
assert sarif["version"] == "2.1.0" and sarif["runs"][0]["results"], sarif
assert "**Status:** PASS" in (directory / "compare-markdown.stdout").read_text()
PY
printf 'Report assertions passed. Evidence saved to %s\n' "$evidence" | tee -a "$summary"
