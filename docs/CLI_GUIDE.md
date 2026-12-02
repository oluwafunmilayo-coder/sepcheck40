# SEPCheck40 CLI

Use `sepcheck40 --help` for the current command syntax. Build the binary with `cargo build --locked --bin sepcheck40`. Every command accepts `--format json|markdown|sarif` and `--out FILE`. Reports go to stdout and, when requested, to the file. Diagnostics go to stderr.

| Command | Verification |
| --- | --- |
| `conformance` | Nineteen probes across the seven SEP-40 methods on a seeded oracle. |
| `conformance --script3` | Same probes on the bundled Script3 v1.4.0 WASM. The unknown-asset calls fail this case. |
| `conformance --snapshot STATE.json --case CASE.json` | Run seven-method conformance probes against an initialized oracle in a Soroban SDK ledger snapshot. |
| `resilience` | Verify each quote policy outcome and resulting storage in the lending fixture. |
| `compare` | Run the same cases with the lending fixture's policy enabled and disabled. |
| `verify-feed FILE` | Check price histories by asset and report TWAP, jitter and any configured policy failures. |
| `verify-metadata FILE` | Validate SEP-40 asset encodings in JSON and require a usable positive resolution. |

The first three commands can use `--oracle-wasm FILE` with a build of this repository's oracle fixture. `resilience` and `compare` also take `--consumer-wasm FILE` with a build of the lending fixture. Without WASM flags these commands register and run native Rust contract implementations in the Soroban host.

## Snapshot case

Export ledger state using `Env::to_ledger_snapshot_file` after populating the host with the contract WASM and its state. Choose the expected quotes independently of the checker. Include the exact oracle address, observed ledger state, ordered asset list, an unsupported asset, and the most recent known records in descending timestamp order. Use a timestamp whose resolution bucket should be unavailable. If the snapshot lacks dependencies used by the contract, the report contains a host invocation failure.

```json
{
  "contract": "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC",
  "metadata": {
    "base": {"Other": "USD"},
    "decimals": 2,
    "resolution": 300,
    "assets": [{"Other": "BTC"}]
  },
  "quoted_asset": {"Other": "BTC"},
  "history": [
    {"price": "200", "timestamp": 1700000100},
    {"price": "175", "timestamp": 1699999800}
  ],
  "missing_timestamp": 1699999500,
  "unsupported_asset": {"Other": "UNKNOWN"}
}
```

## Tick histories

Supply a JSON array with `asset`, `price` as an integer in a consistent scale for that asset, and `timestamp` as a Unix second. An asset can be a case-sensitive label, an object such as `{"Other":"BTC"}` or `{"Stellar":"C…"}`, or omitted for the unlabeled series. Distinct labels and both SEP-40 variants stay separate. Input rows start at 1.

Provide `--now UNIX --max-age SECONDS` to reject future observations and stale latest quotes. Provide `--resolution SECONDS` to check alignment to a Unix-second grid. Provide `--max-deviation-bps N` to require a median deviation evaluation with at least three positive observations per asset. Outlier rows remain in the input and in metric calculation. The report marks the policy failure and names those rows.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | All requested checks passed, or help was displayed. |
| 1 | At least one verification check failed or lacked required data. |
| 2 | Invalid command, input, host setup or report output. |

JSON host and feed reports carry `schema_version: 1`. Price values larger than JSON consumers can safely represent are emitted as strings in TWAP and position fields. SARIF 2.1.0 contains findings without fabricating source code locations. A SARIF consumer can use the CLI exit code as a gate.

For a SARIF example, run `sepcheck40 verify-feed examples/fixtures/failing_ticks.json --format sarif`. Its exit code is 1.
