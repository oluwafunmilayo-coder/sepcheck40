use std::fs;
use std::process::Command;

#[test]
fn cli_resilience_subcommand_json_and_markdown() {
    let bin = env!("CARGO_BIN_EXE_sepcheck40");

    let out = Command::new(bin)
        .args(["resilience", "--format", "json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["outcomes"].as_array().unwrap().len(), 15);

    let md = Command::new(bin)
        .args(["resilience", "--format", "markdown"])
        .output()
        .unwrap();
    assert!(md.status.success());
    let text = String::from_utf8(md.stdout).unwrap();
    assert!(text.contains("# Soroban host verification"));
    assert!(text.contains("**Status:** PASS"));
}

#[test]
fn cli_compare_proves_safe_vs_vulnerable_divergence() {
    let bin = env!("CARGO_BIN_EXE_sepcheck40");
    let out = Command::new(bin).args(["compare"]).output().unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let outcomes = json["outcomes"].as_array().unwrap();
    assert_eq!(outcomes.len(), 15);
    let stale = outcomes
        .iter()
        .find(|item| item["scenario"] == "stale_price_fault_rejected")
        .unwrap();
    let detail = stale["detail"].as_str().unwrap();
    assert!(
        detail.contains("Err(Ok(StaleQuote))") && detail.contains("after=Position { debt: 8000")
    );
}

#[test]
fn cli_verify_feed_passes_fixture_and_catches_negative_price() {
    let bin = env!("CARGO_BIN_EXE_sepcheck40");
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/fixtures/price_ticks.json"
    );
    let out = Command::new(bin)
        .args(["verify-feed", fixture, "--format", "json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["ticks_analyzed"], 6);
    assert_eq!(json["positive_prices_ok"], true);
    assert_eq!(json["series"].as_array().unwrap().len(), 2);
    assert_eq!(
        json["series"][0]["input_rows"],
        serde_json::json!([1, 3, 5])
    );
    assert_eq!(json["series"][0]["twap_price"], "10001666");
    assert_eq!(json["series"][0]["jitter"]["mean_interval_seconds"], 450.0);
    assert_eq!(
        json["series"][1]["input_rows"],
        serde_json::json!([2, 4, 6])
    );
    assert_eq!(json["series"][1]["twap_price"], "1262500");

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

#[test]
fn cli_verify_feed_outlier_policy_sarif_and_out_file() {
    let bin = env!("CARGO_BIN_EXE_sepcheck40");
    let spike_path = std::env::temp_dir().join("sepcheck40_spike_ticks.json");
    let sarif_out = std::env::temp_dir().join("sepcheck40_spike_sarif.json");
    let _ = fs::remove_file(&sarif_out);

    fs::write(
        &spike_path,
        r#"[
          {"asset":"XLM","price":1000000,"timestamp":1000},
          {"asset":"XLM","price":1010000,"timestamp":1060},
          {"asset":"XLM","price":5000000,"timestamp":1120}
        ]"#,
    )
    .unwrap();

    let out = Command::new(bin)
        .args([
            "verify-feed",
            spike_path.to_str().unwrap(),
            "--max-deviation-bps",
            "1000",
            "--format",
            "sarif",
            "--out",
            sarif_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let _ = fs::remove_file(&spike_path);

    assert_eq!(out.status.code(), Some(1));
    let sarif: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&sarif_out).unwrap()).unwrap();
    let _ = fs::remove_file(&sarif_out);
    assert_eq!(sarif["version"], "2.1.0");
    assert_eq!(sarif["runs"][0]["results"].as_array().unwrap().len(), 1);
}

#[test]
fn cli_verify_metadata_passes_valid_and_rejects_zero_resolution() {
    let bin = env!("CARGO_BIN_EXE_sepcheck40");
    let ok_path = std::env::temp_dir().join("sepcheck40_meta_ok.json");
    let bad_path = std::env::temp_dir().join("sepcheck40_meta_bad.json");

    fs::write(
        &ok_path,
        r#"{"base":{"Other":"USD"},"decimals":14,"resolution":300,"assets":[{"Other":"XLM"}]}"#,
    )
    .unwrap();
    let ok = Command::new(bin)
        .args([
            "verify-metadata",
            ok_path.to_str().unwrap(),
            "--format",
            "markdown",
        ])
        .output()
        .unwrap();
    let _ = fs::remove_file(&ok_path);
    assert!(ok.status.success());
    assert!(String::from_utf8(ok.stdout).unwrap().contains("**PASS**"));

    fs::write(
        &bad_path,
        r#"{"base":{"Other":"USD"},"decimals":99,"resolution":0,"assets":[{"Stellar":"XLM"}]}"#,
    )
    .unwrap();
    let bad = Command::new(bin)
        .args([
            "verify-metadata",
            bad_path.to_str().unwrap(),
            "--format",
            "sarif",
        ])
        .output()
        .unwrap();
    let _ = fs::remove_file(&bad_path);
    assert_eq!(bad.status.code(), Some(1));
    let sarif: serde_json::Value = serde_json::from_slice(&bad.stdout).unwrap();
    assert_eq!(sarif["runs"][0]["results"].as_array().unwrap().len(), 2);
}

#[test]
fn cli_conformance_verifies_all_seven_sep40_methods() {
    let bin = env!("CARGO_BIN_EXE_sepcheck40");
    let out = Command::new(bin)
        .args(["conformance", "--format", "json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let outcomes = json["outcomes"].as_array().unwrap();
    assert_eq!(outcomes.len(), 19);
    assert!(outcomes.iter().all(|o| o["passed"] == true));
}
