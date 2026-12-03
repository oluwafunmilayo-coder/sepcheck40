use sepcheck40::{
    ContractProbe, HostAsset, PriceFeedClient, Sep40OracleContract, Sep40OracleContractClient,
};
use soroban_sdk::{
    contract, contractimpl, symbol_short, testutils::EnvTestConfig, vec, Env, IntoVal,
};

fn env() -> Env {
    Env::new_with_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    })
}

#[test]
fn fixture_keeps_asset_identity_and_timestamp_order() {
    let env = env();
    let usdc = HostAsset::Other(symbol_short!("USDC"));
    let id = env.register(
        Sep40OracleContract,
        (vec![&env, usdc.clone()], 14u32, 300u32),
    );
    let writer = Sep40OracleContractClient::new(&env, &id);
    let client = PriceFeedClient::new(&env, &id);
    assert_eq!(client.decimals(), 14);
    assert_eq!(client.resolution(), 300);
    assert!(client.lastprice(&usdc).is_none());

    writer.set_price(&usdc, &100_000_000_000_000, &1_700_000_100);
    writer.set_price(&usdc, &80_000_000_000_000, &1_699_999_500);
    writer.set_price(&usdc, &85_000_000_000_000, &1_699_999_500);
    let quote = client.lastprice(&usdc).expect("quote should exist");
    assert_eq!(quote.price, 100_000_000_000_000);
    assert_eq!(quote.timestamp, 1_700_000_100);
    assert_eq!(
        client.price(&usdc, &1_699_999_500).unwrap().price,
        85_000_000_000_000
    );
    assert!(client.price(&usdc, &1_699_999_800).is_none());
    assert!(client.price(&usdc, &1_700_000_400).is_none());
    assert_eq!(client.prices(&usdc, &u32::MAX).unwrap().len(), 2);
    assert!(client.prices(&usdc, &0).is_none());
    assert!(writer.try_set_price(&usdc, &200, &1_700_000_101).is_err());
    assert_eq!(client.lastprice(&usdc).unwrap().timestamp, 1_700_000_100);
}

#[contract]
struct MalformedOracle;

#[contractimpl]
impl MalformedOracle {
    pub fn base() -> soroban_sdk::Symbol {
        symbol_short!("USD")
    }

    pub fn lastprice(_asset: soroban_sdk::Symbol) -> Option<i128> {
        Some(100)
    }

    pub fn decimals(env: Env) -> u32 {
        env.panic_with_error(soroban_sdk::Error::from_contract_error(42))
    }
}

#[test]
fn rejects_wrong_abi_and_missing_function() {
    let env = env();
    let id = env.register(MalformedOracle, ());
    let report = sepcheck40::run_contract_probes(
        &env,
        &id,
        "malformed-test",
        &[
            ContractProbe {
                scenario: "wrong base".into(),
                method: symbol_short!("base"),
                args: vec![&env],
                expected: HostAsset::Other(symbol_short!("USD")).into_val(&env),
            },
            ContractProbe {
                scenario: "wrong argument".into(),
                method: symbol_short!("lastprice"),
                args: vec![&env, HostAsset::Other(symbol_short!("BTC")).into_val(&env)],
                expected: soroban_sdk::Val::VOID.into(),
            },
            ContractProbe {
                scenario: "missing method".into(),
                method: symbol_short!("assets"),
                args: vec![&env],
                expected: 14u32.into_val(&env),
            },
        ],
    );
    assert!(!report.all_passed());
    assert_eq!(report.outcomes.len(), 3);
    assert!(report.outcomes.iter().all(|outcome| !outcome.passed));
    use sepcheck40::host_runner::ProbeStatus;
    assert_eq!(report.exit_code(), 1);
    assert_eq!(
        report.outcomes[0].probe_status,
        Some(ProbeStatus::ConformanceFailure)
    );
    for outcome in &report.outcomes[1..] {
        assert_eq!(outcome.probe_status, Some(ProbeStatus::ExecutionFailure));
    }
    assert!(report.outcomes[0].detail.contains("observed Symbol"));
    assert!(report.outcomes[1].detail.contains("host invocation error"));
    assert!(report.outcomes[2].detail.contains("host invocation error"));
}

#[test]
fn contract_error_on_a_required_value_is_an_execution_failure() {
    use sepcheck40::host_runner::ProbeStatus;
    let env = env();
    let id = env.register(MalformedOracle, ());
    let report = sepcheck40::run_contract_probes(
        &env,
        &id,
        "required-value-test",
        &[ContractProbe {
            scenario: "required decimals".into(),
            method: symbol_short!("decimals"),
            args: vec![&env],
            expected: 14u32.into_val(&env),
        }],
    );
    assert_eq!(report.exit_code(), 5);
    assert_eq!(
        report.outcomes[0].probe_status,
        Some(ProbeStatus::ExecutionFailure)
    );
    assert!(report.outcomes[0]
        .detail
        .contains("contract error: Error(Contract, #42)"));
}

#[test]
fn upstream_wasm_passes_known_quotes_and_exposes_unknown_asset_errors() {
    let report = sepcheck40::SorobanOracleRunner::run_interface(None, true);
    let failures: Vec<_> = report.outcomes.iter().filter(|item| !item.passed).collect();
    assert_eq!(failures.len(), 3, "{report:#?}");
    assert!(failures
        .iter()
        .all(|item| item.scenario.ends_with("_unknown_asset")
            && item.detail.contains("contract error: Error(Contract, #2)")));
    assert!(report
        .outcomes
        .iter()
        .any(|item| item.scenario == "prices_descending" && item.passed));
}
