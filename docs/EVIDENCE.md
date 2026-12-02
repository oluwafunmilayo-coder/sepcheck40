# Verification evidence

## Baseline

The supplied repository was on `main` at `0eb3ea8abb6b22cb99e0bf834a885008b7a71b06`. The fetch and push remote was `git@github-ini:oluwafunmilayo-coder/sepcheck40.git`, and a public `git ls-remote` resolved HEAD to the same commit. The non-ignored working tree was clean. The baseline had an ignored lockfile, local planning files, and build outputs. No repository or ancestor AGENTS.md applied.

The original CLI had five commands. It ran native contracts in the Soroban host, probed its own oracle using the generated implementation client, computed a borrow limit, and audited offline metadata and price history. Its 35 tests passed. Formatting failed. There was no tracked workflow, no WASM comparison, and no independent proof. The host used bare symbols in place of SEP-40's asset union. Historical lookup picked any earlier record, freshness saturated future timestamps to age zero, and the CLI combined different assets in TWAP and jitter. The comparison measured an `Option` rather than lending storage.

## Local results

The evaluated revision is the above base plus the uncommitted source listed in [source.sha256](evidence/source.sha256). [Changed files](evidence/changed-files.txt) lists the exact working-tree changes. The result establishes a successful build and execution from this tree with a reused dependency cache.

Run `./scripts/verify-all.sh` from the repository root. Rust 1.95.0, Cargo 1.95.0, Stellar CLI 28.1.0 and Soroban SDK/host 29.0.1 were used locally. The host simulations use ledger timestamp `1700000100` and protocol 29. Neither fixture runs on a public network.

| Gate | Result |
| --- | --- |
| Format, Clippy, CLI build, two Stellar CLI WASM builds | All exited 0. |
| Rust integration, CLI and property tests | 43 passed, 0 failed, 0 ignored. |
| WASM interface | 19 probes passed across all seven methods. |
| WASM resilience and comparison | Eight scenarios passed. Safe rejection preserved storage. The unchecked control recorded 8,000 raw debt units for stale and future quotes. It also changed the recorded collateral valuation from 20,000 to zero on a zero-price revaluation. |
| Negative CLI paths | Script3 unknown assets and invalid feed exited 1. Unsupported option and missing or malformed WASM exited 2. |
| Reports | JSON, Markdown and SARIF assertions passed. |
| Workflow syntax | `go run github.com/rhysd/actionlint/cmd/actionlint@v1.7.7 .github/workflows/verify.yml` exited 0. |

[Local command transcript](evidence/local-commands.txt), [Rust test output](evidence/local-tests.txt), [artifact hashes](evidence/local-hashes.txt), [WASM conformance](evidence/local-conformance.json) and [WASM comparison](evidence/local-compare.json) are retained. The complete local stdout and stderr are under `target/review-evidence/`. The published-style copies omit machine-specific build paths. The [Script3 report](evidence/script3-conformance.json) records its three expected failures. [External validation](EXTERNAL_VALIDATION.md) records the Testnet simulations and three passing upstream Blend V1 host tests.

## Commands and unsuccessful attempts

- Baseline: `git status --short --branch`, `git rev-parse HEAD`, `git remote -v`, `git log --oneline --all`, `git ls-files`, `cargo fmt --all -- --check` (1), and `cargo test --locked --offline -j 2` (0) with a writable Cargo target directory. The first test invocation in the read-only sandbox exited 101 before building.
- Lock and lint: `cargo generate-lockfile --offline`, `cargo check --offline -j 2`, `cargo fmt --all`, `bash -n scripts/verify-all.sh`, and `git diff --check`. Intermediate builds caught import/type errors and stale test assertions. Those checks passed after fixes.
- WASM: the first raw `cargo build --locked --release --target wasm32v1-none` attempt exited 101 because the SDK requires Stellar CLI build metadata. The runner now uses `stellar contract build` as recorded in the transcript.
- External: `git ls-remote` and temporary checkouts pinned the Stellar protocol, Script3, Reflector and Blend revisions. The Reflector transcript records the exact successful simulation commands. The initial attempt supplying a JSON array for an asset exited 1 during CLI argument parsing. The trace uses the CLI's tagged JSON asset syntax. `stellar contract fetch --network testnet --id CCYOZJCOPG34LLQQ7N24YXBM7LL62R7ONMZ3G6WZAAYPB5OYKOMJRN63 --out-file reflector-testnet.wasm --no-cache` exited 0. `stellar contract info interface --wasm reflector-testnet.wasm --output json` exited 0.
- Blend: the [raw transcript](evidence/blend-v1-test.txt) records the upstream filtered test commands, a disk quota failure, missing cached crates, missing WASM imports, and the successful retry using the pinned SDK artifacts.
- Hosted: `gh run list --repo oluwafunmilayo-coder/sepcheck40 --limit 5 --json status,conclusion,headSha,url` returned `[]`. The new workflow has no hosted result because these changes are local.
- Dependencies: queried OSV `/v1/querybatch` for every registry package version in `Cargo.lock`, then used `cargo tree --locked --offline -i PACKAGE@VERSION` to identify dependency paths. The [advisory list](evidence/dependency-advisories.txt) records the matches. Each match still needs a reachability assessment.

## Skeptical review

| Severity | Objection and impact | Smallest meaningful fix |
| --- | --- | --- |
| High | [Workflow](../.github/workflows/verify.yml) exists and local execution passed. The candidate lacks hosted execution and an immutable public revision. A reviewer cannot fetch this exact result from GitHub. | With publication authorization, push a review branch and link the exact-SHA successful run and its evidence artifact. |
| High | [Cargo metadata](../Cargo.toml) declares dual licensing and the first-party license grant files are absent. Redistributors need clear grant terms. | Have the rights holder confirm the intended license and add the associated notices and texts. |
| Medium | [Consumer fixture](../contracts/consumer/src/lib.rs) verifies a single-position debt and valuation model. It has no token movement or pool accounting. | Add a pinned Blend pool snapshot and test changes to balances, debt and collateral through actual pool entry points. |
| Medium | [Snapshot CLI](CLI_GUIDE.md#snapshot-case) requires a prebuilt snapshot and one known history. Reflector's public simulation is a separate procedure. | Add an RPC snapshot capture recipe or adapter that preserves the ledger, footprint and raw RPC responses. |
| Medium | [Dependency paths](evidence/dependency-advisories.txt) include SDK transitive advisory matches. The fixture signs no transactions and the stable toolchain avoids the published Dalek 4.x nightly configuration. Full reachability analysis remains open. | Triage advisory functions against the SDK paths and rerun the proofs on a compatible patched SDK when available. |
| Low | [Runtime probe suite](SPEC_VS_POLICY.md) samples specified calls at one ledger. It provides no evidence of metadata stability or address-preserving upgrades. | Compare signed deployment records or pinned snapshots across a known upgrade. |

Hosted verification and first-party license confirmation remain publication gates. The fixture provides a focused consumer regression proof. Economic safety, price-source integrity and adoption remain outside the evidence.
