use crate::types::{Asset, OracleMetadata, PriceData};
use num_bigint::BigInt;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Error, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConformanceViolation {
    #[error("Non-monotonic timestamp sequence: previous {prev}, current {curr}")]
    NonMonotonicTimestamp { prev: u64, curr: u64 },

    #[error("Zero or negative price detected for asset '{asset}': price={price}")]
    InvalidPriceValue { asset: String, price: i128 },

    #[error("Zero resolution configured; resolution must be positive number of seconds")]
    ZeroResolution,

    #[error("Invalid representation of asset {0}")]
    InvalidAsset(Asset),

    #[error("Insufficient or invalid data for {0}")]
    InvalidInput(String),

    #[error("Oracle timestamp {timestamp}s is after reference time {current_time}s")]
    FutureTimestamp { timestamp: u64, current_time: u64 },

    #[error("Requested asset '{0}' not supported by oracle")]
    AssetNotFound(String),

    #[error("Stale oracle price detected: age={age}s exceeds threshold {max_allowed}s")]
    StalePrice { age: u64, max_allowed: u64 },

    #[error("Oracle cross-feed price divergence {divergence_bps} bps exceeds max tolerance {max_bps} bps")]
    PriceDivergenceExceeded {
        divergence_bps: String,
        max_bps: u32,
    },

    #[error("Oracle heartbeat exceeded: update gap of {interval_secs}s exceeds max allowed heartbeat of {max_heartbeat}s")]
    HeartbeatExceeded {
        interval_secs: u64,
        max_heartbeat: u64,
    },

    #[error("Sub-tick price granularity detected for asset '{asset}': price {price} does not align with minimum tick {min_tick}")]
    SubPennyTickDisallowed {
        asset: String,
        price: i128,
        min_tick: i128,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConformanceReport {
    pub total_checks: usize,
    pub passed_checks: usize,
    pub violations: Vec<ConformanceViolation>,
}

impl ConformanceReport {
    pub fn is_conformant(&self) -> bool {
        self.total_checks > 0
            && self.passed_checks == self.total_checks
            && self.violations.is_empty()
    }

    pub fn has_heartbeat_violations(&self) -> bool {
        self.violations
            .iter()
            .any(|v| matches!(v, ConformanceViolation::HeartbeatExceeded { .. }))
    }

    pub fn to_markdown_scorecard(&self) -> String {
        let mut out = String::new();
        out.push_str("# Oracle input and policy checks\n\n");
        if self.is_conformant() {
            out.push_str("Status: **PASS**\n\n");
            out.push_str("All evaluated checks passed.\n");
        } else {
            out.push_str("Status: **FAIL**\n\n");
            out.push_str(&format!(
                "Total Violations Detected: {}\n\n",
                self.violations.len()
            ));
            for (i, v) in self.violations.iter().enumerate() {
                out.push_str(&format!("{}. {}\n", i + 1, v));
            }
        }
        out
    }

    pub fn to_csv(&self) -> String {
        let mut out = String::from("check_category,passed,failed,is_conformant\n");
        let failed = self.violations.len();
        out.push_str(&format!(
            "oracle_conformance,{},{},{}\n",
            self.passed_checks,
            failed,
            self.is_conformant()
        ));
        out
    }

    pub fn to_sarif(&self) -> String {
        let results: Vec<serde_json::Value> = self
            .violations
            .iter()
            .map(|v| {
                serde_json::json!({
                    "ruleId": "ORACLE-INPUT",
                    "level": "error",
                    "message": {
                        "text": v.to_string()
                    }
                })
            })
            .collect();

        let sarif = serde_json::json!({
            "version": "2.1.0",
            "$schema": "https://raw.githubusercontent.com/oasis-tcs/sarif-spec/master/Schemata/sarif-schema-2.1.0.json",
            "runs": [
                {
                    "tool": {
                        "driver": {
                            "name": "sepcheck40",
                            "version": env!("CARGO_PKG_VERSION"),
                            "informationUri": "https://github.com/oluwafunmilayo-coder/sepcheck40"
                        }
                    },
                    "results": results
                }
            ]
        });

        serde_json::to_string_pretty(&sarif).unwrap_or_else(|_| "{}".to_string())
    }
}

pub struct ConformanceChecker;

impl ConformanceChecker {
    pub fn verify_metadata(meta: &OracleMetadata) -> ConformanceReport {
        let mut report = ConformanceReport {
            total_checks: 2 + meta.assets.len(),
            ..Default::default()
        };

        if meta.resolution == 0 {
            report.violations.push(ConformanceViolation::ZeroResolution);
        } else {
            report.passed_checks += 1;
        }

        for asset in std::iter::once(&meta.base).chain(&meta.assets) {
            if asset.is_valid_sep40_asset() {
                report.passed_checks += 1;
            } else {
                report
                    .violations
                    .push(ConformanceViolation::InvalidAsset(asset.clone()));
            }
        }

        report
    }

    pub fn verify_price_series(asset: &Asset, records: &[PriceData]) -> ConformanceReport {
        let mut report = ConformanceReport::default();

        if records.is_empty() {
            return invalid_input("price series");
        }
        let mut last_timestamp = None;
        for record in records {
            report.total_checks += 2;

            if record.price <= 0 {
                report
                    .violations
                    .push(ConformanceViolation::InvalidPriceValue {
                        asset: asset.to_string(),
                        price: record.price,
                    });
            } else {
                report.passed_checks += 1;
            }

            if let Some(prev) = last_timestamp {
                if record.timestamp <= prev {
                    report
                        .violations
                        .push(ConformanceViolation::NonMonotonicTimestamp {
                            prev,
                            curr: record.timestamp,
                        });
                } else {
                    report.passed_checks += 1;
                }
            } else {
                report.passed_checks += 1;
            }

            last_timestamp = Some(record.timestamp);
        }

        report
    }

    pub fn verify_tick_granularity(
        asset: &Asset,
        records: &[PriceData],
        min_tick: i128,
    ) -> ConformanceReport {
        let mut report = ConformanceReport::default();
        if min_tick <= 0 || records.is_empty() {
            return invalid_input("tick granularity");
        }
        for r in records {
            report.total_checks += 1;
            if r.price % min_tick != 0 {
                report
                    .violations
                    .push(ConformanceViolation::SubPennyTickDisallowed {
                        asset: asset.to_string(),
                        price: r.price,
                        min_tick,
                    });
            } else {
                report.passed_checks += 1;
            }
        }
        report
    }

    pub fn verify_freshness(
        record: &PriceData,
        current_time: u64,
        max_staleness_secs: u64,
    ) -> ConformanceReport {
        let mut report = ConformanceReport::default();
        report.total_checks += 1;

        let Some(age) = current_time.checked_sub(record.timestamp) else {
            report
                .violations
                .push(ConformanceViolation::FutureTimestamp {
                    timestamp: record.timestamp,
                    current_time,
                });
            return report;
        };
        if age > max_staleness_secs {
            report.violations.push(ConformanceViolation::StalePrice {
                age,
                max_allowed: max_staleness_secs,
            });
        } else {
            report.passed_checks += 1;
        }

        report
    }

    pub fn verify_cross_feed_tolerance(
        _asset: &Asset,
        feeds: &[PriceData],
        max_divergence_bps: u32,
    ) -> ConformanceReport {
        let mut report = ConformanceReport::default();
        report.total_checks += 1;

        let prices: Vec<i128> = feeds.iter().map(|f| f.price).collect();
        let Some((numerator, minimum)) =
            crate::normalizer::DecimalNormalizer::divergence_ratio(&prices)
        else {
            return invalid_input("cross-feed tolerance");
        };
        if feeds
            .iter()
            .any(|point| point.timestamp != feeds[0].timestamp)
        {
            return invalid_input("cross-feed tolerance requires matching timestamps");
        }
        if numerator > BigInt::from(minimum) * max_divergence_bps {
            report
                .violations
                .push(ConformanceViolation::PriceDivergenceExceeded {
                    divergence_bps: (numerator / minimum).to_string(),
                    max_bps: max_divergence_bps,
                });
        } else {
            report.passed_checks += 1;
        }
        report
    }

    pub fn verify_heartbeat(records: &[PriceData], max_heartbeat_secs: u64) -> ConformanceReport {
        let mut report = ConformanceReport::default();
        if records.len() < 2 {
            return invalid_input("heartbeat");
        }

        for window in records.windows(2) {
            report.total_checks += 1;
            let prev = window[0].timestamp;
            let curr = window[1].timestamp;
            let Some(gap) = curr.checked_sub(prev).filter(|&gap| gap > 0) else {
                report
                    .violations
                    .push(ConformanceViolation::NonMonotonicTimestamp { prev, curr });
                continue;
            };
            if gap > max_heartbeat_secs {
                report
                    .violations
                    .push(ConformanceViolation::HeartbeatExceeded {
                        interval_secs: gap,
                        max_heartbeat: max_heartbeat_secs,
                    });
            } else {
                report.passed_checks += 1;
            }
        }

        report
    }
}

fn invalid_input(context: &str) -> ConformanceReport {
    ConformanceReport {
        total_checks: 1,
        passed_checks: 0,
        violations: vec![ConformanceViolation::InvalidInput(context.to_string())],
    }
}
