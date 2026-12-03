# Independent validation

## Snapshot-based external WASM replay — Script3 v1.4.0

The verifier executes the unchanged [Script3 WASM](https://github.com/script3/sep-40-oracle/blob/ffd0fae7562bc51041e8ab270a125bf9f56ae7a6/sep-40/src/testutils/mock_sep_40_oracle.wasm) in the local Soroban host. `conformance --script3` uses the same read probes as the local fixture and initializes known observations through the upstream setup API. Known observations under both asset variants, metadata and missing history are verified. Three unknown-asset lookups raise Script3's `AssetMissing` contract error. The draft calls for `None` on that input, so this command exits 1. The integration test and verification script require those failures specifically. A separate integration test exports the Script3 ledger state and replays it through the CLI snapshot loader.

## Live-network observations — Reflector Testnet

On 2026-12-02, Stellar CLI 28.1.0 fetched the Testnet external-market oracle WASM at `CCYOZJCOPG34LLQQ7N24YXBM7LL62R7ONMZ3G6WZAAYPB5OYKOMJRN63` and ran unsigned `--send=no` RPC simulations. The [raw invocation transcript](evidence/reflector-testnet.txt) records commands, exit codes, and a second pass bracketed by observed protocol-30 ledger sequences. The [fetched WASM interface](evidence/reflector-interface.json) records the seven ABI signatures and both asset variants.

- `base`, `assets`, `decimals` and `resolution` returned metadata. The base was `Other("USD")` and the resolution was 300 seconds.
- `lastprice(BTC)` and `price(BTC, 1796127300)` agreed. An ancient timestamp and unsupported asset calls returned null.
- `prices(BTC, 2)` returned three records, and `prices(BTC, 1)` returned two. That differs from the draft's “last N” reading. The [reviewed Reflector source](https://github.com/reflector-network/reflector-contract/blob/b006d297ac1a11dbf97de5f74b9e45dac1acb14a/oracle/src/prices.rs#L208-L250) includes a lower boundary when collecting history for interpolation. The fetched WASM and the reviewed source revision have separate provenance.
- The Stellar DEX Testnet oracle at `CAVLP5DH2GJPZMVO7IJY4CVOD5MWEFTJFVPD2YY2FQXOQHRGHK4D6HLP` returned a `Stellar(Address)` base. Its returned base address also produced a positive `lastprice` result when passed back as `Stellar(Address)`. A different address lookup returned null.

A second run on 2026-12-03 queried [deployment version `7`](evidence/reflector-version.txt) and fetched the same WASM (SHA-256 `25fc306065cbb9b05461db78ec259802cb916053ba5b3ab911b0a72dd1a81439`). The seven methods executed, the older historical point was unavailable, and `prices(BTC, 2)` again returned three records. The unsigned CLI output is in the [rerun transcript](evidence/reflector-rerun.txt).

These read-only simulations exercised deployed code against Testnet state. Quote values and availability can change. No transactions were signed or submitted. Mainnet was outside the run.

## Upstream fixture tests — Blend V1

Blend V1 calls `lastprice` with the reserve address wrapped in `Asset::Stellar` and reads `decimals` for scaling. The pool source implements these calls in `load_price` and `load_price_decimals`. [Blend V1 oracle integration](https://docs-v1.blend.capital/pool-creators/selecting-an-oracle) · [Pinned pool source](https://github.com/blend-capital/blend-contracts/blob/895845ff0afb36f4a47d88a139da060d56c6592a/pool/src/pool/pool.rs#L100-L134)

Three upstream price-loading tests passed at that revision with Rust 1.95.0 and the upstream SDK 20.5.0 lockfile. These cover oracle decimals, per-asset price loading and caching, and rejection with the expected stale-price error. The tests run Blend's original pool code with its own oracle fixture. The final run used the unmodified emitter, pool factory and backstop WASM shipped in that source tree. The [Blend transcript](evidence/blend-v1-test.txt) records the failed build attempts, the supplied artifact hashes and final test output.

On 2026-12-03 a fresh detached checkout of the same Blend commit reproduced the three upstream test passes with the same WASM artifacts.

## Local Blend V1 pool WASM validation

Run `./scripts/verify-blend-v1.sh` with Python 3.11 or newer and Rust 1.95.0. It fetches Blend's pinned V1 commit, checks the shipped pool and companion WASM digests, and builds a separate SDK 20.5.0 harness. The pool WASM SHA-256 is `baf978f10efdbcd85747868bef8832845ea6809f7643b67a4ac0cd669327fc2c`. The [recorded scenario output](evidence/blend-v1-wasm-matrix.txt) includes the fixture, pool and dependency identities. Full local transcripts are written to `target/blend-v1/run.*/transcript.txt`.

The harness uses Blend's public test setup to deploy the pool, factory, backstop, emitter and test tokens and seed reserves and liquidity. It replaces the oracle address in the test pool config with a controlled quote contract. Scenarios call the real pool WASM's `submit` entry point, combining collateral supply and borrowing in one call. Before and after observations cover collateral and debt shares, reserve share totals, and both user and pool token balances.

| Scenario | Observed behavior |
| --- | --- |
| Healthy and large fresh movement | Accepted. The borrower supplied 1,000 stable tokens and received 100 XLM. Position and reserve shares matched the transfers. |
| Stale collateral quote | Contract error 1210. The measured state stayed unchanged. |
| Missing collateral quote | Host invocation error. The measured state stayed unchanged. |
| Zero collateral quote | Contract error 1205. The measured state stayed unchanged. |

Blend V1 reads the latest quote and checks freshness and pool health. This path has no TWAP or independent movement threshold, so the fresh 3× quote was accepted in a position that satisfied its health check. The harness uses the pinned upstream fixture's authorization and test budget settings and exercises no published Blend pool or network transactions. The optional test runs separately from SEPCheck40's snapshot CLI and hosted workflow.

## Untested integration — RPC snapshot acquisition

Stellar RPC's [`simulateTransaction`](https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/simulateTransaction) can discover the footprint for a specific invocation. [`getLedgerEntries`](https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/getLedgerEntries) reads named keys at its current ledger. It has no historical ledger selector and does not enumerate contract storage. A targeted importer could gather footprints for all planned calls, fetch code, instance and dependencies, require matching ledger sequences across responses, and retain TTLs and raw XDR. It would also need matching host protocol support and a way to distinguish absent keys from capture failures. A generalized importer remains open. The Reflector simulations above were run through Stellar CLI, with no snapshot import.
