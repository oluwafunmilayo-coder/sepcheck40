# SEP-40 Specification Rules vs. Configurable Risk Policies

`sepcheck40` separates mandatory SEP-40 oracle interface expectations from configurable DeFi protocol risk policies:

## Mandatory SEP-40 Interface Checks
- `decimals()`, `resolution()`, and `lastprice(asset)` signatures and return types verified on real `soroban-sdk 29` host execution (`src/host_oracle.rs`).
- Handling missing price quotes (`None`) cleanly without panicking.

## Configurable Protocol Risk Policies
- Maximum quote staleness (`max_age_seconds`) enforced by consuming DeFi contracts (`LendingConsumerContract::safe_borrow_limit`).
- Non-positive price rejection (`price <= 0`), cross-feed spread bounds, tick granularity, and TWAP outlier filtering.
- Negative-control testing against `VulnerableLendingConsumer` proves that omitting staleness guards allows unsafe borrows on stale quotes.
