use sep_40_oracle::testutils::{Asset as MockAsset, MockPriceOracleClient, MockPriceOracleWASM};
use sepcheck40::snapshot_case::{ExpectedQuote, SnapshotCase};
use sepcheck40::{Asset, OracleMetadata};
use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, EnvTestConfig, Ledger},
    vec, Address, Env,
};
use std::{fs, process::Command};

#[test]
fn cli_replays_external_wasm_from_ledger_snapshot() {
    let env = Env::new_with_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    });
    env.ledger()
        .with_mut(|ledger| ledger.timestamp = 1_700_000_100);
    let oracle_id = env.register(MockPriceOracleWASM, ());
    let asset = MockAsset::Other(symbol_short!("BTC"));
    let oracle = MockPriceOracleClient::new(&env, &oracle_id);
    oracle.mock_all_auths().set_data(
        &Address::generate(&env),
        &MockAsset::Other(symbol_short!("USD")),
        &vec![&env, asset],
        &2,
        &300,
    );
    oracle
        .mock_all_auths()
        .set_price(&vec![&env, 175], &1_699_999_800);
    oracle
        .mock_all_auths()
        .set_price(&vec![&env, 200], &1_700_000_100);

    let case = SnapshotCase {
        contract: oracle_id.to_string().to_string(),
        metadata: OracleMetadata {
            base: Asset::Other("USD".into()),
            decimals: 2,
            resolution: 300,
            assets: std::vec![Asset::Other("BTC".into())],
        },
        quoted_asset: Asset::Other("BTC".into()),
        history: [("200", 1_700_000_100), ("175", 1_699_999_800)]
            .map(|(price, timestamp)| ExpectedQuote {
                price: price.into(),
                timestamp,
            })
            .into_iter()
            .collect(),
        missing_timestamp: 1_699_999_500,
        unsupported_asset: Asset::Other("UNKNOWN".into()),
    };
    let destination =
        std::env::temp_dir().join(format!("sepcheck40-snapshot-{}", std::process::id()));
    fs::create_dir(&destination).unwrap();
    let snapshot = destination.join("ledger.json");
    let expectations = destination.join("case.json");
    env.to_ledger_snapshot_file(&snapshot);
    fs::write(&expectations, serde_json::to_vec_pretty(&case).unwrap()).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_sepcheck40"))
        .arg("conformance")
        .arg("--snapshot")
        .arg(&snapshot)
        .arg("--case")
        .arg(&expectations)
        .output()
        .unwrap();
    fs::remove_file(snapshot).unwrap();
    fs::remove_file(expectations).unwrap();
    fs::remove_dir(destination).unwrap();

    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["backend"], "ledger-snapshot");
    let checks = report["outcomes"].as_array().unwrap();
    assert_eq!(checks.len(), 13);
    for check in checks {
        let name = check["scenario"].as_str().unwrap();
        assert_eq!(check["passed"], !name.ends_with("_unsupported"), "{check}");
        let observed = &check["snapshot_probe"];
        assert_eq!(observed["unsupported"], false);
        assert_eq!(observed["ledger_changes"], serde_json::json!([]));
        if name.ends_with("_unsupported") {
            assert_eq!(check["probe_status"], "conformance_failure");
            assert_eq!(
                observed["error"],
                serde_json::json!({"error": {"contract": 2}})
            );
        } else {
            assert_eq!(check["probe_status"], "pass");
            assert_eq!(observed["returned"], observed["expected"], "{check}");
        }
    }
}
