use sepcheck40::SorobanOracleRunner;

#[test]
fn host_resilience_checks_specific_results_and_rollback() {
    let report = SorobanOracleRunner::run_resilience_suite();
    assert!(report.all_passed(), "{report:#?}");
    assert_eq!(report.outcomes.len(), 15);
    let md = report.to_markdown();
    assert!(md.contains("**Status:** PASS"));
    assert!(md.contains("future_quote_rejected"));
    assert!(md.contains("Err(Ok(FutureQuote))"));
    assert!(md.contains("arithmetic_overflow_rejected"));
}
