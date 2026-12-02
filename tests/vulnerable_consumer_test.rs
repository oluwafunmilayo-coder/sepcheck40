use sepcheck40::SorobanOracleRunner;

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
