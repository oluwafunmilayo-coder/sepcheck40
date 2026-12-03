# SEPCheck40

An independent conformance checker for Stellar’s SEP-40 oracle interface and a resilience testing toolkit for Soroban contracts that consume price feeds. Run it against known oracle state to detect interface or history regressions. Compare two lending consumers to see how unsafe prices affect stored debt and collateral valuation.

## Run the WASM demonstration

Install Rust with rustup and put Stellar CLI 28.1.0 on your PATH. The pinned toolchain file selects Rust 1.95.0 and the WASM target. The verification runner also uses Bash, Python 3 and `sha256sum`.

```sh
./scripts/verify-all.sh
```

The script builds both fixture contracts as WebAssembly (WASM) and runs them in the Soroban host. It compares two lending positions with the same oracle input and records the exact result, debt, collateral valuation and valuation count. It checks that a failed call rolls back a provisional write. It also creates a WASM ledger snapshot, replays the seven SEP-40 methods, and checks the exit codes for a wrong expected price, missing state and tampered WASM. See `target/review-evidence/run.*/` for reports, artifact hashes and raw command output.

For a quicker native Soroban host run, use `cargo run --locked -- compare`. To prepare a fixture snapshot or replay your own, follow the [snapshot walkthrough](docs/CLI_GUIDE.md#replay-a-snapshot). Each imported snapshot checks specific calls at one ledger. Ledger history, oracle upgrades and price-source integrity require separate evidence. Use `verify-feed` to measure TWAP and jitter by asset.

- [CLI commands and snapshot format](docs/CLI_GUIDE.md)
- [Protocol assumptions and risk policy](docs/SPEC_VS_POLICY.md)
- [Verification evidence and limitations](docs/EVIDENCE.md)
- [Reflector Testnet and Script3 results](docs/EXTERNAL_VALIDATION.md)

## Contribute

See the [contribution guide](CONTRIBUTING.md) for the verification requirements and open technical work.

For sensitive findings, use the repository's private vulnerability reporting form if available or contact the maintainer using the address in `Cargo.toml`.

## Licensing

Original SEPCheck40 code is available under either [Apache-2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT). See [NOTICE](NOTICE) for attribution and the [licensing record](docs/LICENSING_DECISION.md) for scope. Script3's vendored material carries its own [MIT license](vendor/script3-sep40/LICENSE).
