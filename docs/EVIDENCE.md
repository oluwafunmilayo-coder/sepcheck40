# Verification evidence

## Reproduce the proof

Run `./scripts/verify-all.sh`. It checks formatting, runs Clippy and the Rust tests, builds the CLI and two fixture contracts, and checks the compiled oracle's seven declared ABI signatures and two shared types. It runs the fixture and Script3 read probes, creates and replays a snapshot, and checks both lending policy modes using compiled WASM. Python assertions verify expected observations, state changes and exit codes.

The run writes `target/review-evidence/run.*/` by default. `environment.txt` records the Git base, working-tree status and tool versions. `source.sha256` and `source-after.sha256` identify the source bytes at the beginning and end. `commands.txt` records commands and status, with separate stdout and stderr files. `hashes.stdout` identifies the binary, WASM and lockfile. `snapshot-hashes.stdout` identifies the exact replay inputs. The snapshot files, typed reports and parsed contract interfaces are included in the evidence directory.

| Gate | Expected observation |
| --- | --- |
| Seeded oracle WASM | 19 successful read probes across seven SEP-40 methods. |
| Imported fixture snapshot | 13 successful read probes, including a two-record window and an unavailable timestamp. Each starts from the same ledger. |
| Mutated snapshot or case | Incorrect price exits 1 with four value mismatches. Missing target state exits 3. WASM that does not match the contract hash exits 2. |
| Lending fixture WASM | The same faults run with and without policy. Rejected borrows preserve debt, valuation and valuation count. The control stores debt on stale, future, excessive-movement and TWAP-deviation inputs. |
| Script3 WASM | 16 of 19 probes pass. The three unknown-asset calls return contract error 2 and the checker exits 1. |

## Provenance and limits

The checked-in [historical evidence](evidence/) documents the earlier run leading to commit `b9921b16e62d12f0834cccc261d155436e4a7603`. Its manifests and output belong to that measurement. GitHub Actions [run 46799839313](https://github.com/oluwafunmilayo-coder/sepcheck40/actions/runs/46799839313) passed on that exact commit. Read hosted evidence for the SHA containing the change you are reviewing.

A snapshot replay verifies explicit expectations against included state. It does not establish that the snapshot includes every relevant ledger entry or that the state came from a particular network. The runner samples one ledger, so it cannot verify stable oracle metadata or address-preserving upgrades. The consumer fixture records a model position and does not transfer tokens or exercise a live pool.

See [external validation](EXTERNAL_VALIDATION.md) for deployment and upstream results and [security and licensing](SECURITY_NOTES.md) for unresolved review findings.
