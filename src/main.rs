use sepcheck40::{
    Asset, ConformanceChecker, FeedJitterMetrics, JitterAnalyzer, OracleMetadata, OutlierFilter,
    PriceData, SorobanOracleRunner, TwapAggregator,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

#[derive(Debug, Deserialize)]
struct TickInput {
    #[serde(default)]
    asset: Option<String>,
    price: i128,
    timestamp: u64,
}

#[derive(Debug, Serialize)]
struct FeedAuditReport {
    source_path: String,
    ticks_analyzed: usize,
    positive_prices_ok: bool,
    monotonic_timestamps_ok: bool,
    outliers_filtered: usize,
    twap_price: Option<i128>,
    jitter: Option<FeedJitterMetrics>,
    violations: Vec<String>,
}

struct CliOpts<'a> {
    format: &'a str,
    out_path: Option<&'a str>,
    max_deviation_bps: Option<u32>,
}

fn print_usage() {
    eprintln!(
        "Usage: sepcheck40 <command> [options]

Commands:
  conformance [--format json|markdown] [--out <file>]
      Run full 7-method SEP-40 interface conformance suite (base, assets, decimals, resolution, lastprice, price, prices)
  resilience [--format json|markdown] [--out <file>]
      Run real Soroban host SEP-40 oracle fault-injection suite
  compare [--format json|markdown] [--out <file>]
      Compare safe vs vulnerable lending consumers on stale oracle feed
  verify-feed <ticks.json> [--format json|markdown|sarif] [--max-deviation-bps <N>] [--out <file>]
      Validate oracle price ticks (positivity, timestamps, outlier spike detection, jitter, TWAP)
  verify-metadata <meta.json> [--format json|markdown|sarif] [--out <file>]
      Validate SEP-40 OracleMetadata JSON (resolution > 0, 0 < decimals <= 18)
"
    );
}

fn parse_opts(args: &[String], allow_sarif: bool) -> Result<CliOpts<'_>, String> {
    let mut format = "json";
    let mut out_path = None;
    let mut max_deviation_bps = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => {
                if i + 1 >= args.len() {
                    return Err("--format requires a value".to_string());
                }
                format = args[i + 1].as_str();
                i += 2;
            }
            "--out" => {
                if i + 1 >= args.len() {
                    return Err("--out requires a file path".to_string());
                }
                out_path = Some(args[i + 1].as_str());
                i += 2;
            }
            "--max-deviation-bps" => {
                if i + 1 >= args.len() {
                    return Err("--max-deviation-bps requires an integer value".to_string());
                }
                let bps = args[i + 1]
                    .parse::<u32>()
                    .map_err(|_| format!("invalid --max-deviation-bps '{}'", args[i + 1]))?;
                max_deviation_bps = Some(bps);
                i += 2;
            }
            other => return Err(format!("unexpected option: {other}")),
        }
    }
    let valid = format == "json" || format == "markdown" || (allow_sarif && format == "sarif");
    if !valid {
        return Err(format!("unsupported format '{format}'"));
    }
    Ok(CliOpts {
        format,
        out_path,
        max_deviation_bps,
    })
}

fn emit_output(content: &str, out_path: Option<&str>) -> Result<(), String> {
    if let Some(p) = out_path {
        fs::write(p, format!("{content}\n"))
            .map_err(|e| format!("failed to write report to {p}: {e}"))?;
    }
    println!("{content}");
    Ok(())
}

fn run_verify_feed(path: &Path, opts: &CliOpts<'_>) -> Result<bool, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("failed to read feed file {}: {e}", path.display()))?;
    let inputs: Vec<TickInput> = serde_json::from_str(&raw)
        .map_err(|e| format!("failed to parse JSON price ticks: {e}"))?;
    if inputs.is_empty() {
        return Err("feed file contains zero price ticks".to_string());
    }
    let price_data: Vec<PriceData> = inputs
        .iter()
        .map(|t| PriceData {
            price: t.price,
            timestamp: t.timestamp,
        })
        .collect();

    let mut by_asset: BTreeMap<String, Vec<PriceData>> = BTreeMap::new();
    for t in &inputs {
        let label = t.asset.clone().unwrap_or_else(|| "DEFAULT".to_string());
        by_asset.entry(label).or_default().push(PriceData {
            price: t.price,
            timestamp: t.timestamp,
        });
    }

    let mut violations = Vec::new();
    let mut positive_ok = true;
    let mut monotonic_ok = true;
    let mut outliers_filtered = 0usize;
    let max_dev_ratio = opts.max_deviation_bps.map(|bps| (bps as f64) / 10_000.0);

    for (asset_name, series) in &by_asset {
        let conf =
            ConformanceChecker::verify_price_series(&Asset::Stellar(asset_name.clone()), series);
        for v in &conf.violations {
            let msg = v.to_string();
            if msg.contains("Zero or negative price") {
                positive_ok = false;
            }
            if msg.contains("Non-monotonic timestamp") {
                monotonic_ok = false;
            }
            violations.push(msg);
        }
        if let Some(ratio) = max_dev_ratio {
            let kept = OutlierFilter::filter_outliers(series, ratio);
            let dropped = series.len().saturating_sub(kept.len());
            if dropped > 0 {
                outliers_filtered += dropped;
                violations.push(format!(
                    "asset {asset_name} had {dropped} outlier tick(s) exceeding {} bps deviation from median",
                    opts.max_deviation_bps.unwrap_or(0)
                ));
            }
        }
    }

    let timestamps: Vec<u64> = price_data.iter().map(|p| p.timestamp).collect();
    let jitter = JitterAnalyzer::calculate(&timestamps);
    let twap_price = TwapAggregator::compute_twap(&price_data);
    let passed = positive_ok && monotonic_ok && outliers_filtered == 0;

    let report = FeedAuditReport {
        source_path: path.display().to_string(),
        ticks_analyzed: price_data.len(),
        positive_prices_ok: positive_ok,
        monotonic_timestamps_ok: monotonic_ok,
        outliers_filtered,
        twap_price,
        jitter,
        violations,
    };

    let rendered = match opts.format {
        "markdown" => {
            let status = if passed { "PASS" } else { "FAIL" };
            format!(
                "# SEP-40 Feed Audit: {}\n\n- **Status:** {}\n- **Ticks Analyzed:** {}\n- **Positive Prices:** {}\n- **Monotonic Timestamps:** {}\n- **Outliers Filtered:** {}\n- **TWAP:** {:?}\n- **Violations:** {}\n",
                report.source_path,
                status,
                report.ticks_analyzed,
                report.positive_prices_ok,
                report.monotonic_timestamps_ok,
                report.outliers_filtered,
                report.twap_price,
                if report.violations.is_empty() {
                    "none".to_string()
                } else {
                    report.violations.join("; ")
                }
            )
        }
        "sarif" => {
            let results: Vec<serde_json::Value> = report
                .violations
                .iter()
                .map(|v| {
                    serde_json::json!({
                        "ruleId": "SEP40-FEED-POLICY",
                        "level": "error",
                        "message": { "text": v }
                    })
                })
                .collect();
            let sarif = serde_json::json!({
                "$schema": "https://raw.githubusercontent.com/oasis-tcs/sarif-spec/master/Schemata/sarif-schema-2.1.0.json",
                "version": "2.1.0",
                "runs": [{
                    "tool": {
                        "driver": {
                            "name": "sepcheck40",
                            "version": env!("CARGO_PKG_VERSION")
                        }
                    },
                    "results": results
                }]
            });
            serde_json::to_string_pretty(&sarif).unwrap_or_default()
        }
        _ => serde_json::to_string_pretty(&report).unwrap_or_default(),
    };

    emit_output(&rendered, opts.out_path)?;
    Ok(passed)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_usage();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "conformance" => {
            let opts = match parse_opts(&args[1..], false) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            };
            let report = SorobanOracleRunner::run_sep40_interface_suite();
            let rendered = if opts.format == "markdown" {
                report.to_markdown()
            } else {
                serde_json::to_string_pretty(&report).unwrap_or_default()
            };
            if let Err(e) = emit_output(&rendered, opts.out_path) {
                eprintln!("error: {e}");
                return ExitCode::from(2);
            }
            if report.all_passed() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        "resilience" => {
            let opts = match parse_opts(&args[1..], false) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            };
            let report = SorobanOracleRunner::run_resilience_suite();
            let rendered = if opts.format == "markdown" {
                report.to_markdown()
            } else {
                serde_json::to_string_pretty(&report).unwrap_or_default()
            };
            if let Err(e) = emit_output(&rendered, opts.out_path) {
                eprintln!("error: {e}");
                return ExitCode::from(2);
            }
            if report.all_passed() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        "compare" => {
            let opts = match parse_opts(&args[1..], false) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            };
            let report = SorobanOracleRunner::run_comparative_audit();
            let rendered = if opts.format == "markdown" {
                report.to_markdown()
            } else {
                serde_json::to_string_pretty(&report).unwrap_or_default()
            };
            if let Err(e) = emit_output(&rendered, opts.out_path) {
                eprintln!("error: {e}");
                return ExitCode::from(2);
            }
            if report.divergence_proven {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        "verify-feed" => {
            if args.len() < 2 {
                eprintln!("error: verify-feed requires <ticks.json>");
                return ExitCode::from(2);
            }
            let feed_path = Path::new(&args[1]);
            let opts = match parse_opts(&args[2..], true) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            };
            match run_verify_feed(feed_path, &opts) {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::from(1),
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::from(2)
                }
            }
        }
        "verify-metadata" => {
            if args.len() < 2 {
                eprintln!("error: verify-metadata requires <meta.json>");
                return ExitCode::from(2);
            }
            let meta_path = Path::new(&args[1]);
            let opts = match parse_opts(&args[2..], true) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            };
            let raw = match fs::read_to_string(meta_path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("error: failed to read metadata file: {e}");
                    return ExitCode::from(2);
                }
            };
            let meta: OracleMetadata = match serde_json::from_str(&raw) {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("error: invalid OracleMetadata JSON: {e}");
                    return ExitCode::from(2);
                }
            };
            let report = ConformanceChecker::verify_metadata(&meta);
            let rendered = match opts.format {
                "markdown" => report.to_markdown_scorecard(),
                "sarif" => report.to_sarif(),
                _ => serde_json::to_string_pretty(&report).unwrap_or_default(),
            };
            if let Err(e) = emit_output(&rendered, opts.out_path) {
                eprintln!("error: {e}");
                return ExitCode::from(2);
            }
            if report.is_conformant() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        other => {
            eprintln!("error: unknown command '{other}'");
            print_usage();
            ExitCode::from(2)
        }
    }
}
