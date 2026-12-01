# sepcheck40

SEP-40 Soroban Oracle Resilience, Comparative Consumer Audit, and Feed Verification CLI.

## Overview

Stellar Ecosystem Proposal 40 (SEP-0040) standardizes oracle contract interfaces for price feeds on Soroban. Lending protocols, AMMs, and derivative vaults must safely reject stale timestamps, zero/negative prices, and missing asset quotes.

`sepcheck40` deploys real Soroban contracts inside `soroban-sdk` (`29.0.1`) and provides a runnable CLI to verify oracle fault resilience and price feed sanity:

- **Complete 7-Method SEP-40 Interface Conformance (`conformance`)**: Deploys `Sep40OracleContract` inside `soroban_sdk::Env` and verifies all 7 official SEP-40 methods: `base`, `assets`, `decimals`, `resolution`, `lastprice`, `price(asset, timestamp)`, and `prices(asset, records)`.
- **Real Soroban Host Resilience Suite (`resilience`)**: Deploys `Sep40OracleContract` and `LendingConsumerContract` in `soroban_sdk::Env`, verifying healthy LTV computation and safe rejection under stale timestamp, zero price, and missing quote faults.
- **Comparative Safe vs. Vulnerable Consumer Audit (`compare`)**: Runs both `LendingConsumerContract` (safe) and `VulnerableLendingConsumer` (unsafe) against the same stale oracle feed, proving falsifiable divergence.
- **Offline Price Feed Auditor (`verify-feed`)**: Validates JSON price tick feeds for positive prices, timestamp monotonicity, and TWAP aggregation.
- **Spec vs. Policy Separation**: Mandatory SEP-40 interface checks are separated from configurable DeFi risk policies (see [docs/SPEC_VS_POLICY.md](docs/SPEC_VS_POLICY.md)).

## Build & Run

Requires Rust 1.85+ (`soroban-sdk 29.0.1`).

```bash
# Run full 7-method SEP-40 interface conformance suite (base, assets, decimals, resolution, lastprice, price, prices)
cargo run -- conformance --format markdown

# Run real Soroban host oracle fault-injection suite
cargo run -- resilience --format markdown

# Compare safe vs vulnerable lending consumers on a stale quote
cargo run -- compare --format json

# Audit a JSON price tick feed with outlier deviation policy and SARIF output
cargo run -- verify-feed examples/fixtures/price_ticks.json --max-deviation-bps 1000 --format sarif --out feed.sarif.json

# Validate SEP-40 OracleMetadata JSON (resolution > 0, 0 < decimals <= 18)
cargo run -- verify-metadata oracle-metadata.json --format markdown
```

## Verification

Run the single-command reviewer verification script (unit tests, Soroban host resilience, comparative audit, and feed/metadata CLI checks):

```bash
./scripts/verify-all.sh
```

Or run Cargo directly:

```bash
cargo test
```

## License

Apache-2.0 OR MIT
