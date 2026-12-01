use crate::host_oracle::{
    LendingConsumerContract, LendingConsumerContractClient, Sep40OracleContract,
    Sep40OracleContractClient, VulnerableLendingConsumer, VulnerableLendingConsumerClient,
};
use serde::{Deserialize, Serialize};
use soroban_sdk::{symbol_short, testutils::Ledger, Env};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparativeAuditReport {
    pub safe_consumer_blocked_stale: bool,
    pub vulnerable_consumer_exploited: bool,
    pub divergence_proven: bool,
}

impl ComparativeAuditReport {
    pub fn to_markdown(&self) -> String {
        format!(
            "# SEP-40 Comparative Consumer Audit\n\n- **Safe Consumer Blocked Stale Quote:** {}\n- **Vulnerable Consumer Exploited:** {}\n- **Divergence Proven:** {}\n",
            self.safe_consumer_blocked_stale,
            self.vulnerable_consumer_exploited,
            self.divergence_proven
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleResilienceOutcome {
    pub scenario: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleResilienceReport {
    pub outcomes: Vec<OracleResilienceOutcome>,
}

impl OracleResilienceReport {
    pub fn all_passed(&self) -> bool {
        !self.outcomes.is_empty() && self.outcomes.iter().all(|o| o.passed)
    }

    pub fn to_markdown(&self) -> String {
        let status = if self.all_passed() { "PASS" } else { "FAIL" };
        let mut out = format!(
            "# SEP-40 Oracle Resilience Report\n\n- **Status:** {}\n- **Scenarios:** {}\n\n| Scenario | Status | Detail |\n| :--- | :---: | :--- |\n",
            status,
            self.outcomes.len()
        );
        for o in &self.outcomes {
            let s = if o.passed { "PASS" } else { "FAIL" };
            out.push_str(&format!("| `{}` | {} | {} |\n", o.scenario, s, o.detail));
        }
        out
    }
}

/// Real Soroban host resilience harness that deploys a SEP-40 oracle contract and a
/// consuming DeFi lending contract, then injects adversarial oracle faults.
pub struct SorobanOracleRunner;

impl SorobanOracleRunner {
    pub fn run_resilience_suite() -> OracleResilienceReport {
        let env = Env::default();
        env.ledger().with_mut(|l| l.timestamp = 1_000_000);

        let oracle_id = env.register(Sep40OracleContract, ());
        let oracle = Sep40OracleContractClient::new(&env, &oracle_id);
        oracle.init(&14, &300);

        let consumer_id = env.register(LendingConsumerContract, ());
        let consumer = LendingConsumerContractClient::new(&env, &consumer_id);

        let xlm = symbol_short!("XLM");
        let mut outcomes = Vec::new();

        // 1. Healthy quote -> borrow succeeds
        oracle.set_price(&xlm, &120_000_000_000_000, &999_950);
        let healthy = consumer.safe_borrow_limit(&oracle_id, &xlm, &100, &300);
        outcomes.push(OracleResilienceOutcome {
            scenario: "healthy_price_quote".to_string(),
            passed: healthy == Some(6_000_000_000_000_000),
            detail: "lending consumer computes 50% LTV borrow limit on fresh quote".to_string(),
        });

        // 2. Stale price fault (> 300s old) -> consumer must safely reject
        oracle.set_price(&xlm, &120_000_000_000_000, &999_000);
        let stale = consumer.safe_borrow_limit(&oracle_id, &xlm, &100, &300);
        outcomes.push(OracleResilienceOutcome {
            scenario: "stale_price_fault_rejected".to_string(),
            passed: stale.is_none(),
            detail: "lending consumer rejected borrow when oracle timestamp exceeded max_age".to_string(),
        });

        // 3. Zero / negative price fault -> consumer must safely reject
        oracle.set_price(&xlm, &0, &999_990);
        let zero = consumer.safe_borrow_limit(&oracle_id, &xlm, &100, &300);
        outcomes.push(OracleResilienceOutcome {
            scenario: "zero_price_fault_rejected".to_string(),
            passed: zero.is_none(),
            detail: "lending consumer rejected borrow on zero price fault".to_string(),
        });

        // 4. Missing asset quote -> consumer must safely reject
        let missing = consumer.safe_borrow_limit(&oracle_id, &symbol_short!("NOASSET"), &100, &300);
        outcomes.push(OracleResilienceOutcome {
            scenario: "missing_quote_rejected".to_string(),
            passed: missing.is_none(),
            detail: "lending consumer rejected borrow when asset has no oracle price".to_string(),
        });

        OracleResilienceReport { outcomes }
    }

    /// Run a comparative audit executing both the safe and vulnerable lending consumers
    /// against the exact same stale oracle quote in a real Soroban host.
    pub fn run_comparative_audit() -> ComparativeAuditReport {
        let env = Env::default();
        env.ledger().with_mut(|l| l.timestamp = 2_000_000);

        let oracle_id = env.register(Sep40OracleContract, ());
        let oracle = Sep40OracleContractClient::new(&env, &oracle_id);
        oracle.init(&14, &300);

        let xlm = symbol_short!("XLM");
        oracle.set_price(&xlm, &500_000_000_000_000, &1_990_000); // Stale (> 300s)

        let safe_id = env.register(LendingConsumerContract, ());
        let safe = LendingConsumerContractClient::new(&env, &safe_id);
        let safe_blocked = safe.safe_borrow_limit(&oracle_id, &xlm, &100, &300).is_none();

        let vuln_id = env.register(VulnerableLendingConsumer, ());
        let vuln = VulnerableLendingConsumerClient::new(&env, &vuln_id);
        let vuln_exploited = vuln.unsafe_borrow_limit(&oracle_id, &xlm, &100).is_some();

        ComparativeAuditReport {
            safe_consumer_blocked_stale: safe_blocked,
            vulnerable_consumer_exploited: vuln_exploited,
            divergence_proven: safe_blocked && vuln_exploited,
        }
    }

    /// Verify all 7 official SEP-40 interface methods (`base`, `assets`, `decimals`, `resolution`,
    /// `lastprice`, `price`, `prices`) against a real deployed `Sep40OracleContract` inside `soroban_sdk::Env`.
    pub fn run_sep40_interface_suite() -> OracleResilienceReport {
        let env = Env::default();
        env.ledger().with_mut(|l| l.timestamp = 1_700_000_900);

        let oracle_id = env.register(Sep40OracleContract, ());
        let oracle = Sep40OracleContractClient::new(&env, &oracle_id);
        oracle.init(&14, &300);

        let xlm = symbol_short!("XLM");
        let usdc = symbol_short!("USDC");
        oracle.set_price(&xlm, &110_000_000_000_000, &1_700_000_000);
        oracle.set_price(&xlm, &115_000_000_000_000, &1_700_000_300);
        oracle.set_price(&xlm, &120_000_000_000_000, &1_700_000_600);
        oracle.set_price(&usdc, &100_000_000_000_000, &1_700_000_600);

        let mut outcomes = Vec::new();

        // 1. base()
        let base_ok = oracle.base() == symbol_short!("USD");
        outcomes.push(OracleResilienceOutcome {
            scenario: "sep40_base".to_string(),
            passed: base_ok,
            detail: "base() returns configured quote currency symbol (USD)".to_string(),
        });

        // 2. assets()
        let listed = oracle.assets();
        let assets_ok = listed.len() == 2 && listed.contains(&xlm) && listed.contains(&usdc);
        outcomes.push(OracleResilienceOutcome {
            scenario: "sep40_assets".to_string(),
            passed: assets_ok,
            detail: "assets() enumerates all quoted assets (XLM, USDC)".to_string(),
        });

        // 3. decimals()
        let dec_ok = oracle.decimals() == 14;
        outcomes.push(OracleResilienceOutcome {
            scenario: "sep40_decimals".to_string(),
            passed: dec_ok,
            detail: "decimals() returns configured precision (14)".to_string(),
        });

        // 4. resolution()
        let res_ok = oracle.resolution() == 300;
        outcomes.push(OracleResilienceOutcome {
            scenario: "sep40_resolution".to_string(),
            passed: res_ok,
            detail: "resolution() returns update cadence in seconds (300)".to_string(),
        });

        // 5. lastprice(asset)
        let last = oracle.lastprice(&xlm);
        let last_ok = last
            .as_ref()
            .map(|p| p.price == 120_000_000_000_000 && p.timestamp == 1_700_000_600)
            .unwrap_or(false);
        outcomes.push(OracleResilienceOutcome {
            scenario: "sep40_lastprice".to_string(),
            passed: last_ok,
            detail: "lastprice(XLM) returns latest recorded quote and timestamp".to_string(),
        });

        // 6. price(asset, timestamp)
        let hist = oracle.price(&xlm, &1_700_000_450);
        let price_ok = hist
            .as_ref()
            .map(|p| p.price == 115_000_000_000_000 && p.timestamp == 1_700_000_300)
            .unwrap_or(false);
        outcomes.push(OracleResilienceOutcome {
            scenario: "sep40_price_at_timestamp".to_string(),
            passed: price_ok,
            detail: "price(XLM, ts) returns latest observation at or before requested timestamp".to_string(),
        });

        // 7. prices(asset, records)
        let series = oracle.prices(&xlm, &2);
        let prices_ok = series
            .as_ref()
            .map(|v| {
                v.len() == 2
                    && v.get(0).map(|p| p.timestamp) == Some(1_700_000_600)
                    && v.get(1).map(|p| p.timestamp) == Some(1_700_000_300)
            })
            .unwrap_or(false);
        outcomes.push(OracleResilienceOutcome {
            scenario: "sep40_prices_window".to_string(),
            passed: prices_ok,
            detail: "prices(XLM, 2) returns reverse-chronological historical ticks bounded by records".to_string(),
        });

        OracleResilienceReport { outcomes }
    }
}
