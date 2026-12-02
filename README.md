# SEPCheck40

An independent conformance checker for Stellar’s SEP-40 oracle interface and a resilience testing toolkit for Soroban contracts that consume price feeds. Run it against known oracle state to detect interface or history regressions. Use the lending fixture to see how stale, future, non-positive and missing prices affect a consumer's storage.

## Run the WASM demonstration

Install Rust with rustup and put Stellar CLI 28.1.0 on your PATH. The pinned toolchain file selects Rust 1.95.0 and the WASM target. The verification runner also uses Bash, Python 3 and `sha256sum`.

```sh
./scripts/verify-all.sh
```

The script builds both fixture contracts as WebAssembly (WASM) and runs them in the Soroban host. It compares two lending positions with the same oracle input and records the exact result, debt, collateral valuation and valuation count. It checks that a failed call rolls back a provisional write. It also exercises all seven SEP-40 methods and verifies negative CLI exit codes. See `target/review-evidence/` for reports, artifact hashes and raw command output.

For a quicker native Soroban host run, use `cargo run --locked -- compare`. Use `conformance --snapshot STATE.json --case CASE.json` to test an initialized oracle from your own ledger state. Use `verify-feed` to measure TWAP and jitter by asset.

- [CLI commands and snapshot format](docs/CLI_GUIDE.md)
- [Protocol assumptions and risk policy](docs/SPEC_VS_POLICY.md)
- [Verification evidence and limitations](docs/EVIDENCE.md)
- [Reflector Testnet and Script3 results](docs/EXTERNAL_VALIDATION.md)

## Contribute

Run the verification script before proposing a change. Include the affected SEP-40 method or policy, reproduction inputs, the expected outcome, and the report. Useful contributions include snapshot acquisition for published oracles, more compatibility cases with pinned WASM, and a pinned Blend pool fixture that verifies storage and balances.

For sensitive findings, use the repository's private vulnerability reporting form if available or contact the maintainer using the address in `Cargo.toml`.

## Licensing

Package metadata declares Apache-2.0 OR MIT. The repository has no first-party license files. Script3's vendored material includes its upstream MIT license.
