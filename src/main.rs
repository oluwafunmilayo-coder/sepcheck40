use sepcheck40::{
    Asset, ConformanceChecker, PriceData, SorobanOracleRunner, TwapAggregator,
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
    twap_price: Option<i128>,
    violations: Vec<String>,
}

fn print_usage() {
    eprintln!(
        "Usage: sepcheck40 <command> [options]

Commands:
  resilience [--format json|markdown]             Run real Soroban host SEP-40 oracle fault-injection suite
  compare [--format json|markdown]                Compare safe vs vulnerable lending consumers on stale oracle feed
  verify-feed <ticks.json> [--format json|markdown] Validate oracle price ticks (positivity, timestamps, TWAP)
"
    );
}

fn parse_format(args: &[String]) -> Result<&str, String> {
    let mut format = "json";
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => {
                if i + 1 >= args.len() {
                    return Err("--format requires a value (json or markdown)".to_string());
                }
                format = args[i + 1].as_str();
                i += 2;
            }
            other => return Err(format!("unexpected option: {other}")),
        }
    }
    if format != "json" && format != "markdown" {
        return Err(format!(
            "unsupported format '{format}' (expected json or markdown)"
        ));
    }
    Ok(format)
}

fn run_verify_feed(path: &Path, format: &str) -> Result<bool, String> {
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
    for (asset_name, series) in &by_asset {
        let conf = ConformanceChecker::verify_price_series(
            &Asset::Stellar(asset_name.clone()),
            series,
        );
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
    }

    let twap_price = TwapAggregator::compute_twap(&price_data);
    let passed = positive_ok && monotonic_ok;

    let report = FeedAuditReport {
        source_path: path.display().to_string(),
        ticks_analyzed: price_data.len(),
        positive_prices_ok: positive_ok,
        monotonic_timestamps_ok: monotonic_ok,
        twap_price,
        violations,
    };

    if format == "markdown" {
        let status = if passed { "PASS" } else { "FAIL" };
        println!(
            "# SEP-40 Feed Audit: {}\n\n- **Status:** {}\n- **Ticks Analyzed:** {}\n- **Positive Prices:** {}\n- **Monotonic Timestamps:** {}\n- **TWAP:** {:?}\n- **Violations:** {}\n",
            report.source_path,
            status,
            report.ticks_analyzed,
            report.positive_prices_ok,
            report.monotonic_timestamps_ok,
            report.twap_price,
            if report.violations.is_empty() {
                "none".to_string()
            } else {
                report.violations.join("; ")
            }
        );
    } else {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );
    }

    Ok(passed)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_usage();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "resilience" => {
            let format = match parse_format(&args[1..]) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            };
            let report = SorobanOracleRunner::run_resilience_suite();
            if format == "markdown" {
                println!("{}", report.to_markdown());
            } else {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).unwrap_or_default()
                );
            }
            if report.all_passed() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        "compare" => {
            let format = match parse_format(&args[1..]) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            };
            let report = SorobanOracleRunner::run_comparative_audit();
            if format == "markdown" {
                println!("{}", report.to_markdown());
            } else {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).unwrap_or_default()
                );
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
            let format = match parse_format(&args[2..]) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::from(2);
                }
            };
            match run_verify_feed(feed_path, format) {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::from(1),
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::from(2)
                }
            }
        }
        other => {
            eprintln!("error: unknown command '{other}'");
            print_usage();
            ExitCode::from(2)
        }
    }
}
