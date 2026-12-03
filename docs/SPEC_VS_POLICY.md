# SEP-40 protocol and consumer risk policy

The [SEP-40 draft](https://github.com/stellar/stellar-protocol/blob/d4d17e6c73a0717a3da30f79f0539000e935f216/ecosystem/sep-0040.md) defines the ABI. The host comparison uses the Script3 interface types to construct Soroban values and compares the observed values as XDR. The fixture returns raw fixed-point `i128` prices. A quote also carries a `u64` Unix timestamp.

| Method | Signature and fixture checks |
| --- | --- |
| `base` | Returns `Asset`. The fixture uses `Other(Symbol)`. |
| `assets` | Returns `Vec<Asset>`. The fixture lists both `Other(Symbol)` and `Stellar(Address)`. |
| `decimals` | Returns `u32`. The SEP leaves the choice of precision to providers. |
| `resolution` | Returns the tick period as `u32` seconds. A usable period is positive. |
| `lastprice` | Returns `Option<PriceData>`. Probe a known record and absent data. |
| `price` | Takes `(Asset, u64)` and returns `Option<PriceData>`. The fixture floors to a resolution bucket and requires a record in that bucket. |
| `prices` | Takes `(Asset, u32)` and returns `Option<Vec<PriceData>>`. The fixture returns available records up to the requested count, newest first. |

The historical probes check known quotes, an unavailable bucket, an unlisted asset and a listed asset with no history. `None` is a Soroban void value. A contract error is reported as a failed probe. The fixture accepts aligned writes and resolves duplicates at a timestamp by replacement. Its newest result depends on time order and handles out-of-order insertions. Its empty and zero-count windows return `None`. The draft leaves data retention to providers. SEPCheck40 interprets “last N” as a maximum of N records and uses newest-first order in its cases. The draft's rationale contains inconsistent method names and describes both an error and `None` for unavailable data. The trait signatures and explicit invalid-input guidance govern these checks. The snapshot case checks its explicit expected metadata and history against one ledger; metadata stability and address-preserving upgrades require evidence across deployments.

## Lending fixture policy

The fixture models one position with 100 whole collateral units and a 50% loan-to-value ratio. Debt and collateral valuation use the oracle's fixed-point units. A quote must be present. With policy enabled it must also be positive, at or before the ledger timestamp, and no older than the configured maximum age. The policy also requires three consecutive 300-second observations for the selected asset, with history matching the spot quote. It limits movement from the previous quote to one third and deviation from the earlier interval's TWAP to one fifth. The prior interval uses linear interpolation between its two endpoints, rounded down once in fixed-point units. Equality at each limit passes. Checked arithmetic and the debt ceiling apply in both modes.

The control accepts stale and future quotes and records debt on both. It accepts a zero-price revaluation with a zero draw and replaces the previously recorded positive valuation. Both modes reject missing quotes, oracle invocation errors and malformed spot returns. The control can record 14,000 raw debt units after a jump from 200 to 300, and 11,000 when a spot of 240 exceeds the prior TWAP of 180. Both draws exceed the 10,000-unit limit based on a quote of 200. The policy-enabled consumer rejects both draws and preserves position storage. The runner reads storage before and after calls, including their exact return or contract error. The fixture assumes one oracle, one asset, a zero initial debt and no token transfers. It establishes the behavior of the declared policy under these cases. The history checks use the same oracle as the spot quote, so consistently corrupted prices can still pass. The fixture writer is intentionally unauthenticated for local fault injection.

## Offline feed metrics

Input order is evaluated per asset. Duplicate and decreasing timestamps fail validation. Future observations fail when a reference timestamp is supplied. Staleness is checked on the largest timestamp for each asset, with equality at the maximum age allowed. Negative or out-of-range timestamps and missing timestamp fields are input errors. Unix second zero is allowed.

TWAP integrates linear interpolation over the span from the first to last sample. It sums `(left + right) × seconds` in wide integers, then divides by twice the full span and truncates once toward zero. There is no extrapolation outside the sample span. Fewer than two samples, bad ordering or a non-positive price in the CLI series yields no TWAP. Gaps are part of the time interval. Use a separate heartbeat policy if the gap itself matters.

Jitter reports the observed inter-arrival interval count, mean, minimum and maximum in seconds, and population variance in seconds squared. A single interval has zero variance. A missing or invalid interval series yields no jitter. Large gaps contribute to the metric and may reflect missed observations.

Outliers are points whose absolute distance from the median divided by the median exceeds the requested basis-point threshold. The median for an even count is the average of the middle pair. Threshold comparisons use wide integers with no intermediate rounding. A requested test with fewer than three positive samples fails for insufficient data. Flagged rows stay in the series. Reports include input row indices, policy thresholds and timestamp bounds.

The library's cross-feed tolerance utility assumes matching asset, quote currency and fixed-point scale. It enforces matching timestamps and calculates `(max - min) / min` on positive observations. The parity and spread helpers take caller-supplied comparable rates. The feed CLI keeps all metrics within each asset and performs no cross-asset comparison. Decimal scaling in the legacy library utility supports 0 to 18 decimals and truncates toward zero when reducing scale. That limit belongs to the utility.
