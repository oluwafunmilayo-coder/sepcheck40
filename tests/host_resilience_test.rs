use sepcheck40::SorobanOracleRunner;

#[test]
fn test_real_soroban_oracle_and_consumer_resilience_suite() {
    let report = SorobanOracleRunner::run_resilience_suite();
    assert!(report.all_passed(), "all oracle resilience checks must pass");
    assert_eq!(report.outcomes.len(), 4);

    let audit = SorobanOracleRunner::run_comparative_audit();
    assert!(audit.safe_consumer_blocked_stale);
    assert!(audit.vulnerable_consumer_exploited);
    assert!(audit.divergence_proven);

    let md = report.to_markdown();
    assert!(md.contains("SEP-40 Oracle Resilience Report"));
    assert!(md.contains("stale_price_fault_rejected"));

    let audit_md = audit.to_markdown();
    assert!(audit_md.contains("Divergence Proven:** true"));
}
