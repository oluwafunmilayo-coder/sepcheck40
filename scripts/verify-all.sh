#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
evidence_root="${SEPCHECK40_EVIDENCE_DIR:-target/review-evidence}"
build="${CARGO_TARGET_DIR:-target}"
mkdir -p -- "$evidence_root"
evidence=$(mktemp -d "$evidence_root/run.XXXXXXXX")
summary="$evidence/commands.txt"

{
    printf 'Base commit: '
    git rev-parse HEAD
    git --no-optional-locks status --short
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

source_manifest() {
    python3 - "$evidence" <<'MANIFEST'
import hashlib
import os
import subprocess
import sys
from pathlib import Path

paths = subprocess.check_output(
    ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"]
)
output = Path(sys.argv[1]).resolve()
for name in sorted(set(paths.split(b"\x00")) - {b""}):
    path = Path(os.fsdecode(name))
    if path.is_file() and output not in path.resolve().parents:
        print(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path}")
MANIFEST
}
source_manifest > "$evidence/source.sha256"

run 0 fmt cargo fmt --all -- --check
run 0 fmt-blend rustfmt --check --edition 2021 tests/external/blend_v1.rs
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
snapshot_dir=$(mktemp -d "$evidence/snapshot.XXXXXXXX")
run 0 prepare-snapshot "$bin" prepare-snapshot "$snapshot_dir/fixture" --oracle-wasm "$oracle"
snapshot="$snapshot_dir/fixture/ledger.json"
case="$snapshot_dir/fixture/case.json"
run 0 build-snapshot-regression-wasm stellar contract build --locked --optimize=false \
    --package sepcheck40-oracle-fixture --features snapshot-regression --out-dir "$snapshot_dir"
regression_wasm="$snapshot_dir/sepcheck40_oracle_fixture.wasm"
run 0 prepare-snapshot-regression "$bin" prepare-snapshot "$snapshot_dir/regression" --oracle-wasm "$regression_wasm"
regression_snapshot="$snapshot_dir/regression/ledger.json"
regression_case="$snapshot_dir/regression/case.json"
python3 - "$snapshot" "$case" "$snapshot_dir" "$regression_case" <<'CASES'
import json
import sys
from pathlib import Path

snapshot, case, directory, regression_case = map(Path, sys.argv[1:])
wrong_case = json.loads(case.read_text())
wrong_case["history"][0]["price"] = "201"
(directory / "wrong-case.json").write_text(json.dumps(wrong_case))
empty_snapshot = json.loads(snapshot.read_text())
empty_snapshot["ledger_entries"] = []
(directory / "empty-ledger.json").write_text(json.dumps(empty_snapshot))
missing_code = json.loads(snapshot.read_text())
missing_code["ledger_entries"] = [entry for entry in missing_code["ledger_entries"]
                                  if "contract_code" not in entry["entry"]["data"]]
(directory / "missing-code.json").write_text(json.dumps(missing_code))
for asset, case_name in (("BUDGET", "budget-case"), ("TRAP", "trap-case")):
    fault_case = json.loads(regression_case.read_text())
    fault_case["unsupported_asset"]["Other"] = asset
    (directory / (case_name + ".json")).write_text(json.dumps(fault_case))
tampered_snapshot = json.loads(snapshot.read_text())
code = next(entry["entry"]["data"]["contract_code"] for entry in tampered_snapshot["ledger_entries"]
            if "contract_code" in entry["entry"]["data"])
code["code"] = "00"
(directory / "tampered-ledger.json").write_text(json.dumps(tampered_snapshot))
CASES
run 0 snapshot-hashes sha256sum "$snapshot" "$case" "$snapshot_dir/wrong-case.json" \
    "$snapshot_dir/empty-ledger.json" "$snapshot_dir/tampered-ledger.json" "$snapshot_dir/missing-code.json" \
    "$regression_wasm" "$regression_snapshot" "$regression_case" "$snapshot_dir/budget-case.json" "$snapshot_dir/trap-case.json"
run 0 snapshot-replay "$bin" conformance --snapshot "$snapshot" --case "$case"
run 1 snapshot-mismatch "$bin" conformance --snapshot "$snapshot" --case "$snapshot_dir/wrong-case.json"
run 3 snapshot-unavailable "$bin" conformance --snapshot "$snapshot_dir/empty-ledger.json" --case "$case"
run 3 snapshot-missing-code "$bin" conformance --snapshot "$snapshot_dir/missing-code.json" --case "$case"
run 1 snapshot-storage-error "$bin" conformance --snapshot "$regression_snapshot" --case "$regression_case"
run 4 snapshot-budget timeout 30s "$bin" conformance --snapshot "$regression_snapshot" --case "$snapshot_dir/budget-case.json"
run 5 snapshot-trap "$bin" conformance --snapshot "$regression_snapshot" --case "$snapshot_dir/trap-case.json"
run 2 snapshot-tampered "$bin" conformance --snapshot "$snapshot_dir/tampered-ledger.json" --case "$case"
run 0 build-oracle-wasm-final stellar contract build --locked --optimize=false --package sepcheck40-oracle-fixture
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

spec = report("oracle-spec")
functions = {entry["function_v0"]["name"]: entry["function_v0"]
             for entry in spec if "function_v0" in entry}
asset = {"udt": {"name": "Asset"}}
quote = {"udt": {"name": "PriceData"}}
option = lambda value: {"option": {"value_type": value}}
vector = lambda value: {"vec": {"element_type": value}}
for name, (inputs, output) in {
    "base": ([], asset),
    "assets": ([], vector(asset)),
    "decimals": ([], "u32"),
    "resolution": ([], "u32"),
    "price": ([asset, "u64"], option(quote)),
    "prices": ([asset, "u32"], option(vector(quote))),
    "lastprice": ([asset], option(quote)),
}.items():
    function = functions[name]
    assert [arg["type"] for arg in function["inputs"]] == inputs, function
    assert function["outputs"] == [output], function
asset_cases = next(entry["udt_union_v0"]["cases"] for entry in spec
                   if entry.get("udt_union_v0", {}).get("name") == "Asset")
assert [(case["tuple_v0"]["name"], case["tuple_v0"]["type"]) for case in asset_cases] == [
    ("Stellar", ["address"]), ("Other", ["symbol"])
], asset_cases
quote_fields = next(entry["udt_struct_v0"]["fields"] for entry in spec
                    if entry.get("udt_struct_v0", {}).get("name") == "PriceData")
assert [(field["name"], field["type"]) for field in quote_fields] == [
    ("price", "i128"), ("timestamp", "u64")
], quote_fields

interface = report("conformance")
assert interface["backend"] == "local-wasm", interface
assert len(interface["outcomes"]) == 19, interface
assert all(item["passed"] for item in interface["outcomes"]), interface

replay = report("snapshot-replay")
assert replay["backend"] == "ledger-snapshot" and replay["ledger_timestamp"] == 1_700_000_100, replay
assert len(replay["outcomes"]) == 13 and all(item["passed"] for item in replay["outcomes"]), replay
assert {item["snapshot_probe"]["method"] for item in replay["outcomes"]} == {
    "base", "assets", "decimals", "resolution", "price", "prices", "lastprice"
}
for item in replay["outcomes"]:
    probe = item["snapshot_probe"]
    assert probe["returned"] == probe["expected"], item
    assert probe["error"] is None and probe["ledger_changes"] == [], item
assert {item["scenario"] for item in report("snapshot-mismatch")["outcomes"] if not item["passed"]} == {
    "lastprice", "prices", "prices_one", "price_at_1700000100"
}
assert all(item["snapshot_probe"]["unsupported"] and not item["passed"]
           for item in report("snapshot-unavailable")["outcomes"])

for name, reason in (("snapshot-unavailable", "instance"), ("snapshot-missing-code", "WASM")):
    assert all(item["probe_status"] == "unsupported"
               and reason in item["snapshot_probe"]["unavailable_reason"]
               for item in report(name)["outcomes"]), name
for name, status, error_type, error_code, asset_name in (
    ("snapshot-storage-error", "conformance_failure", "storage", "missing_value", "UNKNOWN"),
    ("snapshot-budget", "resource_limited", "budget", "exceeded_limit", "BUDGET"),
    ("snapshot-trap", "execution_failure", "wasm_vm", None, "TRAP"),
):
    failures = [item for item in report(name)["outcomes"] if not item["passed"]]
    assert len(failures) == 1, failures
    item = failures[0]
    assert item["probe_status"] == status, item
    probe = item["snapshot_probe"]
    assert probe["method"] == "lastprice" and probe["expected"] == "void", probe
    assert probe["args"] == {"vec": [{"vec": [{"symbol": "Other"}, {"symbol": asset_name}]}]}, probe
    assert not probe["unsupported"] and probe["ledger_changes"] == [], probe
    assert error_type in probe["error"]["error"], probe
    if error_code:
        assert probe["error"]["error"][error_type] == error_code, probe
assert "snapshot WASM does not match the contract instance hash" in (directory / "snapshot-tampered.stderr").read_text()

comparison = report("compare")
assert comparison["backend"] == "oracle=wasm, consumer=wasm", comparison
cases = {item["scenario"]: item for item in comparison["outcomes"]}
assert len(cases) == 15 and all(item["passed"] for item in cases.values())
for name in ("stale_price_fault_rejected", "future_quote_rejected"):
    safe, control = cases[name]["states"]
    assert safe["policy_enforced"] and safe["before"] == safe["after"], safe
    assert not control["policy_enforced"] and control["after"]["debt"] == "8000", control
safe, control = cases["zero_price_fault_rejected"]["states"]
assert safe["before"] == safe["after"] and safe["after"]["collateral_value"] == "20000", safe
assert control["before"]["collateral_value"] == "20000" and control["after"]["collateral_value"] == "0", control
for name, debt in (("excessive_movement_rejected", "14000"), ("twap_deviation_rejected", "11000")):
    safe, control = cases[name]["states"]
    assert safe["before"] == safe["after"] and safe["after"]["debt"] == "0", safe
    assert control["after"]["debt"] == debt, control
failures = [item for item in report("script3")["outcomes"] if not item["passed"]]
assert len(failures) == 3, failures
assert all(item["scenario"].endswith("_unknown_asset")
           and "contract error: Error(Contract, #2)" in item["detail"] for item in failures), failures
sarif = report("feed-rejection")
assert sarif["version"] == "2.1.0" and sarif["runs"][0]["results"], sarif
assert "**Status:** PASS" in (directory / "compare-markdown.stdout").read_text()
PY
source_manifest > "$evidence/source-after.sha256"
cmp "$evidence/source.sha256" "$evidence/source-after.sha256"
printf 'Report assertions passed. Evidence saved to %s\n' "$evidence" | tee -a "$summary"
