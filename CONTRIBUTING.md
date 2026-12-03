# Contributing to SEPCheck40

Run `./scripts/verify-all.sh` from the repository root. For a conformance change, include the spec passage, initial ledger or fixture inputs, expected and observed XDR values, and the command's exit status. For a consumer change, assert the return value and resulting storage in both policy modes. Keep network and upstream-only results identified by contract address, artifact hash and source revision.

## Open technical work

| Problem | Acceptance and tests |
| --- | --- |
| A third-party replay needs a complete ledger footprint. | Build an importer for one pinned oracle and ledger. Preserve protocol, network ID, timestamps, entries, TTLs and raw provenance. Match independent same-ledger RPC simulations and reject mixed-ledger or incomplete captures in tests. |
| One replay case exercises one populated asset. | Verify two distinct populated assets with deliberately different histories. Add a contract that returns one asset's prices for both and assert it fails the replay. |
| The lending fixture does not test actual pool balances. | Run a pinned Blend pool against independently controlled quote conditions. Assert contract results, borrower debt, reserve collateral and token balances for accepted and rejected borrows. |
