use sepcheck40::{
    BorrowError, HostAsset, LendingConsumerContract, LendingConsumerContractClient, Position,
    SorobanOracleRunner,
};
use soroban_sdk::{
    contract, contracterror, contractimpl, symbol_short, testutils::EnvTestConfig, Env,
};

#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
enum OracleFault {
    NoData = 10,
}

#[contract]
struct FaultyOracle;

#[contractimpl]
impl FaultyOracle {
    pub fn lastprice(asset: HostAsset) -> Result<i128, OracleFault> {
        match asset {
            HostAsset::Other(symbol) if symbol == symbol_short!("ERROR") => {
                Err(OracleFault::NoData)
            }
            _ => Ok(10_000),
        }
    }
}

#[test]
fn malformed_or_error_returns_fail_closed_in_both_modes() {
    let env = Env::new_with_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    });
    let oracle = env.register(FaultyOracle, ());
    let empty = Position {
        debt: 0,
        collateral_value: 0,
        valuations: 0,
    };
    for enforce in [true, false] {
        for symbol in [symbol_short!("ERROR"), symbol_short!("MALFORMED")] {
            let asset = HostAsset::Other(symbol);
            let id = env.register(LendingConsumerContract, (&oracle, &asset, enforce, 300u64));
            let client = LendingConsumerContractClient::new(&env, &id);
            assert_eq!(
                client.try_assess(&8_000),
                Err(Ok(BorrowError::OracleUnavailable))
            );
            assert_eq!(client.position(), empty);
        }
    }
}

#[test]
fn stale_and_future_change_control_debt_but_leave_safe_storage_unchanged() {
    let audit = SorobanOracleRunner::run_comparative_audit();
    assert!(audit.all_passed(), "{audit:#?}");
    for scenario in ["stale_price_fault_rejected", "future_quote_rejected"] {
        let detail = &audit
            .outcomes
            .iter()
            .find(|item| item.scenario == scenario)
            .unwrap()
            .detail;
        assert!(detail.contains("after=Position { debt: 0, collateral_value: 0, valuations: 0 }"));
        assert!(detail
            .contains("after=Position { debt: 8000, collateral_value: 20000, valuations: 1 }"));
    }
    let zero = &audit
        .outcomes
        .iter()
        .find(|item| item.scenario == "zero_price_fault_rejected")
        .unwrap()
        .detail;
    assert!(zero.contains("before=Position { debt: 0, collateral_value: 20000, valuations: 1 }"));
    assert!(zero.contains("after=Position { debt: 0, collateral_value: 20000, valuations: 1 }"));
    assert!(zero.contains("after=Position { debt: 0, collateral_value: 0, valuations: 2 }"));
    let missing = &audit
        .outcomes
        .iter()
        .find(|item| item.scenario == "missing_quote_rejected")
        .unwrap()
        .detail;
    assert_eq!(missing.matches("returned=Err(Ok(MissingQuote))").count(), 2);
}
