use std::fs;
use std::process::Command;

#[test]
fn cli_resilience_subcommand_json_and_markdown() {
    let bin = env!("CARGO_BIN_EXE_sepcheck40");

    let out = Command::new(bin)
        .args(["resilience", "--format", "json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["outcomes"].as_array().unwrap().len(), 4);

    let md = Command::new(bin)
        .args(["resilience", "--format", "markdown"])
        .output()
        .unwrap();
    assert!(md.status.success());
    let text = String::from_utf8(md.stdout).unwrap();
    assert!(text.contains("# SEP-40 Oracle Resilience Report"));
    assert!(text.contains("**Status:** PASS"));
}

#[test]
fn cli_compare_proves_safe_vs_vulnerable_divergence() {
    let bin = env!("CARGO_BIN_EXE_sepcheck40");
    let out = Command::new(bin).args(["compare"]).output().unwrap();
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["safe_consumer_blocked_stale"], true);
    assert_eq!(json["vulnerable_consumer_exploited"], true);
    assert_eq!(json["divergence_proven"], true);
}

#[test]
fn cli_verify_feed_passes_fixture_and_catches_negative_price() {
    let bin = env!("CARGO_BIN_EXE_sepcheck40");
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/fixtures/price_ticks.json");
    let out = Command::new(bin)
        .args(["verify-feed", fixture, "--format", "json"])
        .output()
        .unwrap();
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["ticks_analyzed"], 3);
    assert_eq!(json["positive_prices_ok"], true);

    let bad_path = std::env::temp_dir().join("sepcheck40_bad_ticks.json");
    fs::write(
        &bad_path,
        r#"[{"asset":"XLM","price":-5,"timestamp":1000},{"asset":"XLM","price":10,"timestamp":900}]"#,
    )
    .unwrap();
    let bad_out = Command::new(bin)
        .args(["verify-feed", bad_path.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = fs::remove_file(&bad_path);
    assert_eq!(bad_out.status.code(), Some(1));
    let bad_json: serde_json::Value = serde_json::from_slice(&bad_out.stdout).unwrap();
    assert_eq!(bad_json["positive_prices_ok"], false);
}
