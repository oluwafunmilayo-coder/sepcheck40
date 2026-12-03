# Security and licensing

A 2026-12-03 OSV batch query checked all 229 registry packages pinned in `Cargo.lock`. It returned the same advisory IDs as the [retained inventory](evidence/dependency-advisories.txt). The lockfile remains pinned. The findings below concern dependencies of the local verification tool. The two bundled WASM fixtures contain no signing keys.

| Match and path | Exposure and remediation |
| --- | --- |
| `crypto-bigint 0.5.5` through the host's elliptic-curve stack, [RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387.html) | The host can execute cryptographic guest calls. SEPCheck40 supplies public input and does not load private signing keys. The timing advisory concerns operations on secrets. The patched 0.7.6 line requires a compatible upstream dependency update and a rerun of snapshot and WASM tests. |
| `curve25519-dalek 4.1.3` through `ed25519-dalek 2.2.0` in the SDK and host, [RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html) | Signature verification may run in the host. The affected 4.x backend requires a nightly compiler and AVX-512 support. The supported stable build avoids it. The host's separate 5.1.0 dependency is patched. Upgrade the 4.x path when the upstream Ed25519 stack supports it and recheck signature verification behavior. |
| `heapless 0.8.0` through `stellar-strkey 0.0.16` in the CLI and SDK, RUSTSEC-2026-0574 through RUSTSEC-2026-0582 | The advisory APIs include find/mutate views, SPSC queues, maps, lists, deques and pools. The inspected StrKey path uses fixed-capacity strings and vectors. No path from CLI address parsing to those advisory APIs was identified. Upgrade through compatible SDK and StrKey versions, then test both asset variants and boundary inputs. |
| `chrono 0.4.45`, [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) | Maintenance notice. No active host or fixture WASM target path was identified. Recheck if target or feature selection changes. |
| `paste 1.0.15` through Arkworks and Wasmi, [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436.html) | Maintenance notice for a compile-time macro. A guest cannot invoke that macro at runtime. Track upstream migration and retest generated contract bindings after any change. |

The GitHub workflow uses read-only repository permissions, pinned Actions and a digest-checked Stellar CLI archive. Snapshot replay runs local WASM with supplied state. State and captured diagnostics can contain sensitive application data. The SDK test host has different execution and authorization conditions from a live transaction, and the tool does not certify network safety.

The repository has no first-party license file, and GitHub lists no detected license. Cargo metadata omits a first-party license claim pending [rights-holder confirmation](LICENSING_DECISION.md). The vendored Script3 interface, bindings and mock WASM carry their own [MIT notice](../vendor/script3-sep40/LICENSE).
