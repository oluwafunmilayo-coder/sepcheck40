#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
root="$PWD"
source="${1:-https://github.com/blend-capital/blend-contracts.git}"
if [[ -d "$source" ]]; then
    source=$(cd "$source" && pwd)
fi
revision=895845ff0afb36f4a47d88a139da060d56c6592a
mkdir -p target/blend-v1
run_dir=$(mktemp -d "$root/target/blend-v1/run.XXXXXXXX")
echo "Blend evidence directory $run_dir"
exec > >(tee "$run_dir/transcript.txt") 2>&1
set -x

git init -q "$run_dir/upstream"
git -C "$run_dir/upstream" fetch --depth 1 "$source" "$revision"
git -C "$run_dir/upstream" checkout --quiet --detach FETCH_HEAD
test "$(git -C "$run_dir/upstream" rev-parse HEAD)" == "$revision"
mkdir "$run_dir/harness"
cp tests/external/blend_v1.rs "$run_dir/harness/matrix.rs"
cd "$run_dir/upstream"
sha256sum --check <<'HASHES'
baf978f10efdbcd85747868bef8832845ea6809f7643b67a4ac0cd669327fc2c  blend-contract-sdk/wasm/pool.wasm
62f61b32fff99f7eec052a8e573c367759f161c481a5caf0e76a10ae4617c3b4  blend-contract-sdk/wasm/backstop.wasm
438a5528cff17ede6fe515f095c43c5f15727af17d006971485e52462e7e7b89  blend-contract-sdk/wasm/emitter.wasm
0287f4ad7350935b83d94e046c0bcabc960b233dbce1531008c021b71d406a1d  blend-contract-sdk/wasm/pool_factory.wasm
5d721fa580714291f6846fc01738e86d70acb47e449ea75312e272a0f7436dd8  comet.wasm
HASHES
for profile in release optimized; do
    mkdir -p "target/wasm32-unknown-unknown/$profile"
    for artifact in pool backstop emitter pool_factory; do
        cp "blend-contract-sdk/wasm/$artifact.wasm" "target/wasm32-unknown-unknown/$profile/"
    done
done
cp Cargo.lock ../harness/Cargo.lock
cd ../harness
cat > Cargo.toml <<'MANIFEST'
[package]
name = "sepcheck40-blend-v1-matrix"
version = "0.0.0"
edition = "2021"
publish = false

[workspace]

[lib]
path = "matrix.rs"

[dependencies]
pool = { path = "../upstream/pool" }
test-suites = { path = "../upstream/test-suites" }
soroban-sdk = { version = "=20.5.0", features = ["testutils"] }
sep-40-oracle = "=1.0.0"
MANIFEST
export CARGO_TARGET_DIR="${SEPCHECK40_BLEND_TARGET_DIR:-$root/target/blend-v1/build}"
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
rustc +1.95.0 --version
cargo +1.95.0 fetch --target "$(rustc +1.95.0 -vV | sed -n 's/^host: //p')"
python3 - <<'LOCK'
import tomllib
from pathlib import Path

def packages(path):
    lock = tomllib.loads(Path(path).read_text())
    return {(p["name"], p["version"], p["source"], p["checksum"])
            for p in lock["package"] if "source" in p}

assert packages("Cargo.lock") <= packages("../upstream/Cargo.lock"), "dependency drift from Blend's lockfile"
LOCK
sha256sum Cargo.lock ../upstream/Cargo.lock matrix.rs
cargo +1.95.0 test --locked --jobs "${CARGO_BUILD_JOBS:-2}" --lib -- --nocapture
test -z "$(git -C ../upstream status --porcelain)"
