use sepcheck40::{
    Asset, ConformanceChecker, FeedJitterMetrics, JitterAnalyzer, OracleMetadata, OutlierFilter,
    PriceData, SorobanOracleRunner, TwapAggregator,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{env, fs, io, process::ExitCode};

const USAGE: &str = "Usage: sepcheck40 <command> [options]

Commands:
  prepare-snapshot DIRECTORY --oracle-wasm FILE
      Export an initialized fixture ledger and its independent expectations.
  conformance [--oracle-wasm FILE | --script3 | --snapshot FILE --case FILE]
      Probe all seven SEP-40 methods against a fixture or an imported ledger snapshot.
  resilience [--oracle-wasm FILE] [--consumer-wasm FILE]
      Exercise the bundled lending fixture with an oracle fault matrix.
  compare [--oracle-wasm FILE] [--consumer-wasm FILE]
      Run that matrix with policy enabled and disabled and verify storage.
  verify-feed FILE [--max-deviation-bps N] [--now UNIX --max-age SECONDS] [--resolution SECONDS]
      Audit ordered tick histories and report per-asset measurements.
  verify-metadata FILE
      Validate the asset representations and resolution in a metadata document.

All commands accept --format json|markdown|sarif (default json) and --out FILE.
WASM options take builds of the repository fixture contracts.
Exit codes: 0 pass, 1 verification failed, 2 invocation or input error, 3 unsupported, 4 resource-limited, 5 execution failure.";

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum TickAsset {
    Label(String),
    Sep40(Asset),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TickInput {
    asset: Option<TickAsset>,
    price: i128,
    timestamp: u64,
}

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
enum FeedKey {
    Unlabeled,
    Label(String),
    Stellar(String),
    Other(String),
}

impl FeedKey {
    fn parse(input: Option<TickAsset>) -> Result<Self, String> {
        match input {
            None => Ok(Self::Unlabeled),
            Some(TickAsset::Label(label)) if !label.trim().is_empty() => Ok(Self::Label(label)),
            Some(TickAsset::Sep40(asset)) if asset.is_valid_sep40_asset() => Ok(match asset {
                Asset::Stellar(address) => Self::Stellar(address),
                Asset::Other(symbol) => Self::Other(symbol),
            }),
            _ => Err("invalid asset identity".into()),
        }
    }
}

#[derive(Serialize)]
struct AssetReport {
    asset: FeedKey,
    input_rows: Vec<usize>,
    first_timestamp: u64,
    last_timestamp: u64,
    twap_price: Option<String>,
    jitter: Option<FeedJitterMetrics>,
    outlier_rows: Vec<usize>,
}

#[derive(Serialize)]
struct FeedReport {
    schema_version: u32,
    source_path: String,
    ticks_analyzed: usize,
    positive_prices_ok: bool,
    monotonic_timestamps_ok: bool,
    max_deviation_bps: Option<u32>,
    reference_timestamp: Option<u64>,
    max_age_seconds: Option<u64>,
    resolution_seconds: Option<u64>,
    series: Vec<AssetReport>,
    violations: Vec<String>,
}

#[derive(Default)]
struct Options<'a> {
    format: &'a str,
    out: Option<&'a str>,
    max_deviation_bps: Option<u32>,
    now: Option<u64>,
    max_age: Option<u64>,
    resolution: Option<u64>,
    oracle_wasm: Option<&'a str>,
    consumer_wasm: Option<&'a str>,
    script3: bool,
    snapshot: Option<&'a str>,
    case: Option<&'a str>,
}

fn parse_opts<'a>(command: &str, args: &'a [String]) -> Result<Options<'a>, String> {
    let mut opts = Options {
        format: "json",
        ..Options::default()
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut args = args.iter().map(String::as_str);
    let host = matches!(command, "conformance" | "resilience" | "compare");
    while let Some(flag) = args.next() {
        if !seen.insert(flag) {
            return Err(format!("duplicate option {flag}"));
        }
        if flag == "--script3" && command == "conformance" {
            opts.script3 = true;
            continue;
        }
        let value = args
            .next()
            .filter(|value| !value.starts_with("--"))
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag {
            "--format" if matches!(value, "json" | "markdown" | "sarif") => opts.format = value,
            "--format" => return Err(format!("unsupported format {value}")),
            "--out" => opts.out = Some(value),
            "--snapshot" if command == "conformance" => opts.snapshot = Some(value),
            "--case" if command == "conformance" => opts.case = Some(value),
            "--oracle-wasm" if host => opts.oracle_wasm = Some(value),
            "--consumer-wasm" if matches!(command, "resilience" | "compare") => {
                opts.consumer_wasm = Some(value)
            }
            "--max-deviation-bps" if command == "verify-feed" => {
                opts.max_deviation_bps = Some(number(flag, value)?)
            }
            "--now" if command == "verify-feed" => opts.now = Some(number(flag, value)?),
            "--max-age" if command == "verify-feed" => opts.max_age = Some(number(flag, value)?),
            "--resolution" if command == "verify-feed" => {
                opts.resolution = Some(number(flag, value)?)
            }
            _ => return Err(format!("unexpected option {flag} for {command}")),
        }
    }
    if opts.now.is_some() != opts.max_age.is_some() {
        return Err("--now and --max-age must be supplied together".into());
    }
    if opts.resolution == Some(0) {
        return Err("--resolution must be greater than zero".into());
    }
    if opts.snapshot.is_some() != opts.case.is_some() {
        return Err("--snapshot and --case must be supplied together".into());
    }
    if usize::from(opts.oracle_wasm.is_some())
        + usize::from(opts.script3)
        + usize::from(opts.snapshot.is_some())
        > 1
    {
        return Err("--oracle-wasm, --script3, and --snapshot are mutually exclusive".into());
    }
    Ok(opts)
}

fn number<T: std::str::FromStr>(flag: &str, value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("invalid value for {flag}: {value}"))
}

fn json<T: Serialize>(report: &T) -> Result<String, String> {
    serde_json::to_string_pretty(report)
        .map_err(|error| format!("could not encode report: {error}"))
}

fn sarif(rule: &str, violations: impl IntoIterator<Item = String>) -> Result<String, String> {
    let results: Vec<_> = violations
        .into_iter()
        .map(|message| {
            serde_json::json!({
                "ruleId": rule, "level": "error", "message": { "text": message }
            })
        })
        .collect();
    json(&serde_json::json!({
        "$schema": "https://docs.oasis-open.org/sarif/sarif/v2.1.0/cs01/schemas/sarif-schema-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": { "name": "sepcheck40", "version": env!("CARGO_PKG_VERSION") } },
            "results": results
        }]
    }))
}

fn feed(path: &str, raw: &[u8], opts: &Options<'_>) -> Result<FeedReport, String> {
    let ticks: Vec<TickInput> =
        serde_json::from_slice(raw).map_err(|error| format!("invalid tick history: {error}"))?;
    let mut report = FeedReport {
        schema_version: 1,
        source_path: path.into(),
        ticks_analyzed: ticks.len(),
        positive_prices_ok: true,
        monotonic_timestamps_ok: true,
        max_deviation_bps: opts.max_deviation_bps,
        reference_timestamp: opts.now,
        max_age_seconds: opts.max_age,
        resolution_seconds: opts.resolution,
        series: Vec::new(),
        violations: Vec::new(),
    };
    if ticks.is_empty() {
        report.violations.push("no price observations".into());
    }
    let mut grouped = BTreeMap::<FeedKey, Vec<(usize, PriceData)>>::new();
    for (i, tick) in ticks.into_iter().enumerate() {
        let asset =
            FeedKey::parse(tick.asset).map_err(|error| format!("row {}: {error}", i + 1))?;
        grouped.entry(asset).or_default().push((
            i + 1,
            PriceData {
                price: tick.price,
                timestamp: tick.timestamp,
            },
        ));
    }
    for (asset, rows) in grouped {
        let (input_rows, records): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        let timestamps: Vec<_> = records.iter().map(|point| point.timestamp).collect();
        let first_timestamp = timestamps[0];
        let last_timestamp = timestamps[timestamps.len() - 1];
        let mut valid_prices = true;
        let mut ordered = true;
        for (index, point) in records.iter().enumerate() {
            let row = input_rows[index];
            if point.price <= 0 {
                valid_prices = false;
                report.violations.push(format!(
                    "row {row} ({asset:?}): non-positive price {}",
                    point.price
                ));
            }
            if index > 0 && point.timestamp <= timestamps[index - 1] {
                ordered = false;
                report.violations.push(format!(
                    "row {row} ({asset:?}): duplicate or decreasing timestamp {}",
                    point.timestamp
                ));
            }
            if let Some(resolution) = opts.resolution {
                if point.timestamp % resolution != 0 {
                    report.violations.push(format!(
                        "row {row} ({asset:?}): timestamp {} is off the {resolution}s grid",
                        point.timestamp
                    ));
                }
            }
            if let Some(now) = opts.now {
                if point.timestamp > now {
                    report.violations.push(format!(
                        "row {row} ({asset:?}): future timestamp {} exceeds {now}",
                        point.timestamp
                    ));
                }
            }
        }
        if let (Some(now), Some(max_age)) = (opts.now, opts.max_age) {
            let latest = timestamps.iter().max().copied().unwrap();
            if now.checked_sub(latest).is_some_and(|age| age > max_age) {
                report.violations.push(format!(
                    "{asset:?}: latest quote {latest} is older than {max_age}s at {now}"
                ));
            }
        }
        let mut outlier_rows = Vec::new();
        if let Some(bps) = opts.max_deviation_bps {
            match OutlierFilter::outlier_indices(&records, bps) {
                Some(indices) => {
                    for index in indices {
                        let row = input_rows[index];
                        outlier_rows.push(row);
                        report.violations.push(format!(
                            "row {row} ({asset:?}): price exceeds {bps} bps from median"
                        ));
                    }
                }
                None => report.violations.push(format!(
                    "{asset:?}: outlier evaluation requires at least three positive observations"
                )),
            }
        }
        report.positive_prices_ok &= valid_prices;
        report.monotonic_timestamps_ok &= ordered;
        let twap_price = if valid_prices {
            TwapAggregator::compute_twap(&records).map(|value| value.to_string())
        } else {
            None
        };
        report.series.push(AssetReport {
            asset,
            input_rows,
            first_timestamp,
            last_timestamp,
            twap_price,
            jitter: JitterAnalyzer::calculate(&timestamps),
            outlier_rows,
        });
    }
    Ok(report)
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| format!("could not read {path:?}: {error}"))
}

fn run(args: &[String]) -> Result<u8, String> {
    let Some((command, args)) = args.split_first() else {
        return Err("a command is required (see --help)".into());
    };
    if !matches!(
        command.as_str(),
        "prepare-snapshot"
            | "conformance"
            | "resilience"
            | "compare"
            | "verify-feed"
            | "verify-metadata"
    ) {
        return Err(format!("unknown command {command:?} (see --help)"));
    }
    if args == ["--help"] || args == ["-h"] {
        println!("{USAGE}");
        return Ok(0);
    }
    if command == "prepare-snapshot" {
        let [directory, flag, wasm] = args else {
            return Err("usage: prepare-snapshot DIRECTORY --oracle-wasm FILE".into());
        };
        if flag != "--oracle-wasm" {
            return Err("prepare-snapshot requires --oracle-wasm FILE".into());
        }
        let wasm = read(wasm)?;
        std::panic::catch_unwind(|| {
            sepcheck40::snapshot_case::prepare_fixture(&wasm, directory.as_ref())
        })
        .map_err(|_| "could not initialize fixture WASM".to_string())??;
        return Ok(0);
    }
    let (path, options) = if matches!(command.as_str(), "verify-feed" | "verify-metadata") {
        let (path, options) = args
            .split_first()
            .ok_or_else(|| format!("{command} requires a file"))?;
        (Some(path.as_str()), options)
    } else {
        (None, args)
    };
    let opts = parse_opts(command, options)?;
    let (status, rendered) = match (command.as_str(), path) {
        ("verify-feed", Some(path)) => {
            let report = feed(path, &read(path)?, &opts)?;
            let passed = report.violations.is_empty();
            let output = match opts.format {
                "sarif" => sarif("FEED-POLICY", report.violations)?,
                "markdown" => format!(
                    "# Oracle feed audit\n\n**Status:** {}\n\n```json\n{}\n```\n",
                    if passed { "PASS" } else { "FAIL" },
                    json(&report)?
                ),
                _ => json(&report)?,
            };
            (u8::from(!passed), output)
        }
        ("verify-metadata", Some(path)) => {
            let metadata: OracleMetadata = serde_json::from_slice(&read(path)?)
                .map_err(|error| format!("invalid metadata: {error}"))?;
            let report = ConformanceChecker::verify_metadata(&metadata);
            let output = match opts.format {
                "markdown" => report.to_markdown_scorecard(),
                "sarif" => sarif(
                    "METADATA-INPUT",
                    report.violations.iter().map(ToString::to_string),
                )?,
                _ => json(&report)?,
            };
            (u8::from(!report.is_conformant()), output)
        }
        _ => {
            let oracle = opts.oracle_wasm.map(read).transpose()?;
            let consumer = opts.consumer_wasm.map(read).transpose()?;
            let report = std::panic::catch_unwind(|| {
                if let (Some(snapshot), Some(case)) = (opts.snapshot, opts.case) {
                    let snapshot = soroban_ledger_snapshot::LedgerSnapshot::read_file(snapshot)
                        .map_err(|error| format!("invalid ledger snapshot: {error}"))?;
                    let case = serde_json::from_slice(&read(case)?)
                        .map_err(|error| format!("invalid snapshot case: {error}"))?;
                    let mut env = soroban_sdk::Env::from_ledger_snapshot(snapshot);
                    env.set_config(soroban_sdk::testutils::EnvTestConfig {
                        capture_snapshot_at_drop: false,
                    });
                    return sepcheck40::snapshot_case::check_snapshot(&env, &case);
                }
                Ok(if command == "conformance" {
                    SorobanOracleRunner::run_interface(oracle.as_deref(), opts.script3)
                } else {
                    SorobanOracleRunner::run_consumer_suite(
                        oracle.as_deref(),
                        consumer.as_deref(),
                        command == "compare",
                    )
                })
            })
            .map_err(|_| "host setup or checker execution failed".to_string())??;
            let output = match opts.format {
                "markdown" => report.to_markdown(),
                "sarif" => sarif(
                    "HOST-VERIFICATION",
                    report
                        .outcomes
                        .iter()
                        .filter(|item| !item.passed)
                        .map(|item| format!("{}: {}", item.scenario, item.detail)),
                )?,
                _ => json(&report)?,
            };
            (report.exit_code(), output)
        }
    };
    if let Some(path) = opts.out {
        fs::write(path, format!("{rendered}\n"))
            .map_err(|error| format!("could not write {path:?}: {error}"))?;
    }
    use io::Write as _;
    writeln!(io::stdout().lock(), "{rendered}")
        .map_err(|error| format!("could not write report: {error}"))?;
    Ok(status)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if args == ["--help"] || args == ["-h"] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(2)
        }
    }
}
