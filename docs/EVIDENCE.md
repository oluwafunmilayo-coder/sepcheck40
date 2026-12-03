# Verification evidence

## Reproduce the proof

Run `./scripts/verify-all.sh`. It checks formatting, runs Clippy and the Rust tests, builds the CLI and two fixture contracts plus a fault-injection WASM variant, and checks the compiled oracle's seven declared ABI signatures and two shared types. It runs the fixture and Script3 read probes, creates and replays a snapshot, and checks both lending policy modes using compiled WASM. Python assertions verify expected observations, state changes and exit codes.

The run writes `target/review-evidence/run.*/` by default. `environment.txt` records the Git base, working-tree status and tool versions. `source.sha256` and `source-after.sha256` identify the source bytes at the beginning and end. `commands.txt` records commands and status, with separate stdout and stderr files. `hashes.stdout` identifies the binary, WASM and lockfile. `snapshot-hashes.stdout` identifies the exact replay inputs. The snapshot files, typed reports and parsed contract interfaces are included in the evidence directory.

| Gate | Expected observation |
| --- | --- |
| Seeded oracle WASM | 19 successful read probes across seven SEP-40 methods. |
| Imported fixture snapshot | 13 successful read probes, including a two-record window and an unavailable timestamp. Each starts from the same ledger. |
| Mutated snapshot or case | Incorrect price exits 1 with four value mismatches. Missing target state exits 3. WASM that does not match the contract hash exits 2. |
| Lending fixture WASM | The same faults run with and without policy. Rejected borrows preserve debt, valuation and valuation count. The control stores debt on stale, future, excessive-movement and TWAP-deviation inputs. |
| Script3 WASM | 16 of 19 probes pass. The three unknown-asset calls return contract error 2 and the checker exits 1. |

## Hosted CI at published revisions

| Branch and source | Workflow and verified conclusion | Evidence |
| --- | --- | --- |
| `main` at `b9921b16e62d12f0834cccc261d155436e4a7603` | [Verify SEPCheck40 #46799839313](https://github.com/oluwafunmilayo-coder/sepcheck40/actions/runs/46799839313), success | `sepcheck40-verification`, artifact ID `15565614125`. |
| `review/sepcheck40-snapshot-resilience` at `48367985a6a8250edf9a85e51a3b554e12ebc741` | [Verify SEPCheck40 #47115682351](https://github.com/oluwafunmilayo-coder/sepcheck40/actions/runs/47115682351), success | [`sepcheck40-verification`](https://github.com/oluwafunmilayo-coder/sepcheck40/actions/runs/47115682351/artifacts/15726760889), available and inspected during the review. |

The downloaded review-branch artifact records 44 passing Rust tests, 19 seeded probes, 13 snapshot probes and 15 WASM consumer scenarios. Its oracle WASM SHA-256 is `75986d58993624140a725f37d493b5f58bfa292f39f2ba6531acd74da9be9181`. Its consumer WASM SHA-256 is `d4c83a45c55456eb56a6c2b71ed4667a8899f817443538bcf3a6d1e3ad82abde`. Those hashes belong to that hosted build.

## Local snapshot regression evidence

Run `./scripts/verify-all.sh` from the candidate checkout. The generated evidence records that checkout's exact SHA and source hashes. The regression fixture keeps the same SEP-40 interface and is built separately from the reference oracle. Check `commands.txt` alongside the corresponding JSON and standard error files.

| Probe or prerequisite | Gate | Evidence filename |
| --- | --- | --- |
| `lastprice(Other("UNKNOWN"))` calls persistent storage on a missing entry and throws | Exit 1, `conformance_failure`, `Storage/MissingValue` where the required response is `None`. | `snapshot-storage-error.stdout` |
| Oracle runs out of CPU budget | Exit 4, `resource_limited`, `Budget/ExceededLimit`. | `snapshot-budget.stdout` |
| Oracle traps unexpectedly | Exit 5, `execution_failure`, typed WASM VM error. | `snapshot-trap.stdout` |
| Missing instance or missing WASM | Exit 3, `unsupported`, with the prerequisite named. | `snapshot-unavailable.stdout`, `snapshot-missing-code.stdout` |
| Valid fixture rejects unknown assets with `None` | Exit 0, XDR void responses and no storage changes. | `snapshot-replay.stdout` |

## Provenance and limits

The checked-in [historical evidence](evidence/) documents the earlier run leading to commit `b9921b16e62d12f0834cccc261d155436e4a7603`. Its manifests and output belong to that measurement. GitHub Actions [run 46799839313](https://github.com/oluwafunmilayo-coder/sepcheck40/actions/runs/46799839313) passed on that exact commit. Hosted results apply to the published revisions in the table. Local artifacts apply to the checkout recorded in their own environment and source manifest.

A snapshot replay verifies explicit expectations against included state. It does not establish that the snapshot includes every relevant ledger entry or that the state came from a particular network. The runner samples one ledger, so it cannot verify stable oracle metadata or address-preserving upgrades. The consumer fixture records a model position and does not transfer tokens or exercise a live pool.

See [external validation](EXTERNAL_VALIDATION.md) for deployment and upstream results and [security and licensing](SECURITY_NOTES.md) for unresolved review findings.
