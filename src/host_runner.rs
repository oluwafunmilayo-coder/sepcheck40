use crate::host_oracle::{
    BorrowError, HostAsset, HostPriceData, LendingConsumerContract, LendingConsumerContractClient,
    Position, Sep40OracleContract, Sep40OracleContractClient,
};
use sep_40_oracle::testutils::{Asset as MockAsset, MockPriceOracleClient, MockPriceOracleWASM};
use serde::{Deserialize, Serialize};
use soroban_sdk::{
    symbol_short,
    testutils::EnvTestConfig,
    testutils::Ledger,
    vec,
    xdr::{
        HostFunction, InvokeContractArgs, ScAddress, ScError, ScErrorCode, ScErrorType, ScSymbol,
        ScVal,
    },
    Address, Env, IntoVal, Symbol, TryFromVal, Val, Vec,
};

const NOW: u64 = 1_700_000_100;
const MAX_AGE: u64 = 300;
const RESOLUTION: u32 = 300;
const DECIMALS: u32 = 2;
const STELLAR_ASSET: &str = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeStatus {
    Pass,
    Unsupported,
    ResourceLimited,
    ConformanceFailure,
    ExecutionFailure,
}

impl ProbeStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Unsupported => "UNSUPPORTED",
            Self::ResourceLimited => "RESOURCE LIMITED",
            Self::ConformanceFailure => "CONFORMANCE FAILURE",
            Self::ExecutionFailure => "EXECUTION FAILURE",
        }
    }
}

pub(crate) struct ProbeFailure {
    pub status: ProbeStatus,
    pub error: Option<ScError>,
    pub detail: String,
}

pub(crate) fn invoke_probe(
    env: &Env,
    contract: &ScAddress,
    method: &str,
    args: &ScVal,
    expected: &ScVal,
) -> Result<ScVal, ProbeFailure> {
    let invalid_argument = || ProbeFailure {
        status: ProbeStatus::ExecutionFailure,
        error: None,
        detail: "checker could not encode the probe invocation".into(),
    };
    let ScVal::Vec(Some(args)) = args else {
        return Err(invalid_argument());
    };
    let function = HostFunction::InvokeContract(InvokeContractArgs {
        contract_address: contract.clone(),
        function_name: ScSymbol(
            method
                .as_bytes()
                .try_into()
                .map_err(|_| invalid_argument())?,
        ),
        args: args.0.clone(),
    });

    // The SDK's guest-style try_call deliberately flattens recoverable host errors
    // and traps on budget exhaustion. The host entry point retains the actual error.
    // Replace the SDK's panicking transaction-limit assertion with the
    // finite Soroban host CPU and memory limits.
    let cost = env.cost_estimate();
    cost.disable_resource_limits();
    cost.budget().reset_default();
    env.host().invoke_function(function).map_err(|failure| {
        let error = failure.error;
        let contract_error = error.is_type(ScErrorType::Contract);
        let missing_value =
            error.is_type(ScErrorType::Storage) && error.is_code(ScErrorCode::MissingValue);
        let status =
            if error.is_type(ScErrorType::Budget) && error.is_code(ScErrorCode::ExceededLimit) {
                ProbeStatus::ResourceLimited
            } else if *expected == ScVal::Void && (contract_error || missing_value) {
                // Invalid SEP-40 lookups in these cases promise an explicit None.
                ProbeStatus::ConformanceFailure
            } else {
                ProbeStatus::ExecutionFailure
            };
        let kind = if contract_error {
            "contract error"
        } else {
            "host invocation error"
        };
        ProbeFailure {
            status,
            error: ScError::try_from(error).ok(),
            detail: format!("{kind}: {error:?}"),
        }
    })
}

pub(crate) fn probe_address(env: &Env, address: &Address) -> Option<ScAddress> {
    let value: Val = address.into_val(env);
    match ScVal::try_from_val(env, &value) {
        Ok(ScVal::Address(address)) => Some(address),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleResilienceOutcome {
    pub scenario: String,
    pub passed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe_status: Option<ProbeStatus>,
    pub detail: String,
    #[serde(skip_serializing_if = "std::vec::Vec::is_empty", default)]
    pub states: std::vec::Vec<ConsumerObservation>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub snapshot_probe: Option<crate::snapshot_case::SnapshotObservation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsumerObservation {
    pub policy_enforced: bool,
    pub expected: String,
    pub result: String,
    pub before: PositionObservation,
    pub after: PositionObservation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionObservation {
    pub debt: String,
    pub collateral_value: String,
    pub valuations: u32,
}

impl From<&Position> for PositionObservation {
    fn from(position: &Position) -> Self {
        Self {
            debt: position.debt.to_string(),
            collateral_value: position.collateral_value.to_string(),
            valuations: position.valuations,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleResilienceReport {
    pub schema_version: u32,
    pub backend: String,
    pub protocol_version: u32,
    pub ledger_sequence: u32,
    pub ledger_timestamp: u64,
    pub outcomes: std::vec::Vec<OracleResilienceOutcome>,
}

impl OracleResilienceReport {
    pub fn all_passed(&self) -> bool {
        !self.outcomes.is_empty() && self.outcomes.iter().all(|o| o.passed)
    }

    fn status(&self) -> ProbeStatus {
        if self.outcomes.is_empty() {
            return ProbeStatus::ConformanceFailure;
        }
        [
            ProbeStatus::ConformanceFailure,
            ProbeStatus::ExecutionFailure,
            ProbeStatus::ResourceLimited,
            ProbeStatus::Unsupported,
        ]
        .into_iter()
        .find(|status| {
            self.outcomes
                .iter()
                .any(|outcome| outcome.status() == *status)
        })
        .unwrap_or(ProbeStatus::Pass)
    }

    pub fn exit_code(&self) -> u8 {
        match self.status() {
            ProbeStatus::Pass => 0,
            ProbeStatus::ConformanceFailure => 1,
            ProbeStatus::Unsupported => 3,
            ProbeStatus::ResourceLimited => 4,
            ProbeStatus::ExecutionFailure => 5,
        }
    }

    pub fn to_markdown(&self) -> String {
        let status = self.status().label();
        let mut out = format!(
            "# Soroban host verification\n\n- **Status:** {status}\n- **Backend:** {}\n- **Ledger timestamp:** {}\n",
            self.backend, self.ledger_timestamp
        );
        for outcome in &self.outcomes {
            let status = outcome.status().label();
            out.push_str(&format!(
                "\n## {} ({status})\n\n{:?}\n",
                outcome.scenario, outcome.detail
            ));
        }
        out
    }
}

impl OracleResilienceOutcome {
    fn status(&self) -> ProbeStatus {
        if let Some(status) = self.probe_status {
            status
        } else if self.passed {
            ProbeStatus::Pass
        } else if self
            .snapshot_probe
            .as_ref()
            .is_some_and(|probe| probe.unsupported)
        {
            ProbeStatus::Unsupported
        } else {
            ProbeStatus::ConformanceFailure
        }
    }
}

/// One invocation and its expected result, encoded with the upstream SEP-40 types.
pub struct ContractProbe {
    pub scenario: String,
    pub method: Symbol,
    pub args: Vec<Val>,
    pub expected: Val,
}

/// Executes typed expectations against any contract already loaded in the supplied host.
pub fn run_contract_probes(
    env: &Env,
    contract: &Address,
    backend: &str,
    probes: &[ContractProbe],
) -> OracleResilienceReport {
    let outcomes = probes
        .iter()
        .map(|probe| {
            let expected = ScVal::try_from_val(env, &probe.expected);
            let raw_args: Val = probe.args.into_val(env);
            let args = ScVal::try_from_val(env, &raw_args);
            let (status, observed) = match (probe_address(env, contract), &args, &expected) {
                (Some(address), Ok(args), Ok(expected)) => {
                    match invoke_probe(env, &address, &probe.method.to_string(), args, expected) {
                        Ok(actual) => {
                            let status = if &actual == expected {
                                ProbeStatus::Pass
                            } else {
                                ProbeStatus::ConformanceFailure
                            };
                            (status, format!("{actual:?}"))
                        }
                        Err(failure) => (failure.status, failure.detail),
                    }
                }
                _ => (
                    ProbeStatus::ExecutionFailure,
                    "checker could not encode probe".into(),
                ),
            };
            OracleResilienceOutcome {
                scenario: probe.scenario.clone(),
                passed: status == ProbeStatus::Pass,
                probe_status: Some(status),
                states: std::vec::Vec::new(),
                snapshot_probe: None,
                detail: format!(
                    "call {:?}{:?}, expected {expected:?}, observed {observed}",
                    probe.method, probe.args
                ),
            }
        })
        .collect();
    OracleResilienceReport {
        schema_version: 1,
        protocol_version: env.ledger().get().protocol_version,
        ledger_sequence: env.ledger().sequence(),
        backend: backend.to_string(),
        ledger_timestamp: env.ledger().timestamp(),
        outcomes,
    }
}

pub struct SorobanOracleRunner;

fn test_env() -> Env {
    let env = Env::new_with_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    });
    env.ledger().with_mut(|ledger| ledger.timestamp = NOW);
    env
}

fn assets(env: &Env) -> (HostAsset, HostAsset, HostAsset, HostAsset) {
    (
        HostAsset::Other(symbol_short!("BTC")),
        HostAsset::Stellar(Address::from_str(env, STELLAR_ASSET)),
        HostAsset::Other(symbol_short!("EMPTY")),
        HostAsset::Other(symbol_short!("UNKNOWN")),
    )
}

fn fixture_oracle(env: &Env, wasm: Option<&[u8]>, listed: Vec<HostAsset>) -> Address {
    let args = (listed, DECIMALS, RESOLUTION);
    match wasm {
        Some(wasm) => env.register(wasm, args),
        None => env.register(Sep40OracleContract, args),
    }
}

impl SorobanOracleRunner {
    pub fn run_sep40_interface_suite() -> OracleResilienceReport {
        Self::run_interface(None, false)
    }

    pub fn run_interface(wasm: Option<&[u8]>, script3: bool) -> OracleResilienceReport {
        let env = test_env();
        let (other, stellar, empty, unknown) = assets(&env);
        let base = HostAsset::Other(symbol_short!("USD"));
        let listed = vec![&env, other.clone(), stellar.clone(), empty.clone()];
        let older = HostPriceData {
            price: 175,
            timestamp: NOW - 300,
        };
        let newest = HostPriceData {
            price: 200,
            timestamp: NOW,
        };
        let stellar_quote = HostPriceData {
            price: 1_000,
            timestamp: NOW,
        };

        let (id, backend) = if script3 {
            let id = env.register(MockPriceOracleWASM, ());
            let oracle = MockPriceOracleClient::new(&env, &id);
            use soroban_sdk::testutils::Address as _;
            let admin = Address::generate(&env);
            let listed_val: Val = listed.into_val(&env);
            oracle.mock_all_auths().set_data(
                &admin,
                &MockAsset::Other(symbol_short!("USD")),
                &Vec::<MockAsset>::try_from_val(&env, &listed_val).unwrap(),
                &DECIMALS,
                &RESOLUTION,
            );
            oracle.mock_all_auths().set_price(
                &vec![&env, older.price, stellar_quote.price],
                &older.timestamp,
            );
            oracle.mock_all_auths().set_price(
                &vec![&env, newest.price, stellar_quote.price],
                &newest.timestamp,
            );
            (id, "script3-v1.4.0-wasm")
        } else {
            let id = fixture_oracle(&env, wasm, listed.clone());
            let writer = Sep40OracleContractClient::new(&env, &id);
            writer.set_price(&other, &newest.price, &newest.timestamp);
            writer.set_price(&other, &older.price, &older.timestamp);
            writer.set_price(&stellar, &stellar_quote.price, &stellar_quote.timestamp);
            (
                id,
                if wasm.is_some() {
                    "local-wasm"
                } else {
                    "local-native"
                },
            )
        };

        let mut probes = std::vec::Vec::new();
        macro_rules! probe {
            ($name:literal, $method:literal, $expected:expr $(, $arg:expr)*) => {
                probes.push(ContractProbe {
                    scenario: $name.into(), method: Symbol::new(&env, $method),
                    args: vec![&env $(, $arg.into_val(&env))*],
                    expected: $expected.into_val(&env),
                })
            };
        }
        probe!("base", "base", base);
        probe!("assets", "assets", listed);
        probe!("decimals", "decimals", DECIMALS);
        probe!("resolution", "resolution", RESOLUTION);
        probe!("lastprice_other", "lastprice", Some(newest.clone()), other);
        probe!(
            "lastprice_stellar",
            "lastprice",
            Some(stellar_quote.clone()),
            stellar
        );
        probe!(
            "price_stellar",
            "price",
            Some(stellar_quote.clone()),
            stellar,
            NOW
        );
        probe!(
            "prices_stellar",
            "prices",
            Some(vec![&env, stellar_quote]),
            stellar,
            1u32
        );
        probe!(
            "price_exact",
            "price",
            Some(older.clone()),
            other,
            older.timestamp
        );
        probe!(
            "price_inside_bucket",
            "price",
            Some(older.clone()),
            other,
            older.timestamp + 299
        );
        probe!(
            "price_missing_bucket",
            "price",
            None::<HostPriceData>,
            other,
            NOW + 300
        );
        probe!(
            "prices_one",
            "prices",
            Some(vec![&env, newest.clone()]),
            other,
            1u32
        );
        probe!(
            "prices_descending",
            "prices",
            Some(vec![&env, newest, older]),
            other,
            2u32
        );
        for (name, asset) in [("unknown_asset", unknown), ("empty_history", empty)] {
            for (method, args) in [
                ("lastprice", vec![&env, asset.into_val(&env)]),
                (
                    "price",
                    vec![&env, asset.into_val(&env), NOW.into_val(&env)],
                ),
                (
                    "prices",
                    vec![&env, asset.into_val(&env), 1u32.into_val(&env)],
                ),
            ] {
                probes.push(ContractProbe {
                    scenario: format!("{method}_{name}"),
                    method: Symbol::new(&env, method),
                    args,
                    expected: Val::VOID.into(),
                });
            }
        }
        run_contract_probes(&env, &id, backend, &probes)
    }

    pub fn run_resilience_suite() -> OracleResilienceReport {
        Self::run_consumer_suite(None, None, false)
    }

    pub fn run_comparative_audit() -> OracleResilienceReport {
        Self::run_consumer_suite(None, None, true)
    }

    pub fn run_consumer_suite(
        oracle_wasm: Option<&[u8]>,
        consumer_wasm: Option<&[u8]>,
        compare: bool,
    ) -> OracleResilienceReport {
        let env = test_env();
        let (asset, other, _, _) = assets(&env);
        let cases = [
            (
                "healthy_price_quote",
                Some((200, NOW)),
                8_000,
                Ok(20_000),
                Ok(20_000),
            ),
            (
                "freshness_boundary",
                Some((200, NOW - MAX_AGE)),
                8_000,
                Ok(20_000),
                Ok(20_000),
            ),
            (
                "stale_price_fault_rejected",
                Some((200, NOW - 600)),
                8_000,
                Err(BorrowError::StaleQuote),
                Ok(20_000),
            ),
            (
                "zero_price_fault_rejected",
                Some((0, NOW)),
                0,
                Err(BorrowError::NonPositiveQuote),
                Ok(0),
            ),
            (
                "negative_price_fault_rejected",
                Some((-1, NOW)),
                0,
                Err(BorrowError::NonPositiveQuote),
                Err(BorrowError::InsufficientCollateral),
            ),
            (
                "future_quote_rejected",
                Some((200, NOW + 300)),
                8_000,
                Err(BorrowError::FutureQuote),
                Ok(20_000),
            ),
            (
                "missing_quote_rejected",
                None,
                8_000,
                Err(BorrowError::MissingQuote),
                Err(BorrowError::MissingQuote),
            ),
            (
                "excessive_movement_rejected",
                Some((300, NOW)),
                14_000,
                Err(BorrowError::ExcessiveMovement),
                Ok(30_000),
            ),
            (
                "twap_deviation_rejected",
                Some((240, NOW)),
                11_000,
                Err(BorrowError::TwapDeviation),
                Ok(24_000),
            ),
            (
                "twap_boundary_accepted",
                Some((216, NOW)),
                8_000,
                Ok(21_600),
                Ok(21_600),
            ),
            (
                "incomplete_history_rejected",
                Some((200, NOW)),
                8_000,
                Err(BorrowError::InvalidHistory),
                Ok(20_000),
            ),
            (
                "cross_asset_quote_isolated",
                None,
                8_000,
                Err(BorrowError::MissingQuote),
                Err(BorrowError::MissingQuote),
            ),
            (
                "invalid_asset_rejected",
                None,
                8_000,
                Err(BorrowError::MissingQuote),
                Err(BorrowError::MissingQuote),
            ),
            (
                "oracle_unavailable",
                None,
                8_000,
                Err(BorrowError::OracleUnavailable),
                Err(BorrowError::OracleUnavailable),
            ),
            (
                "arithmetic_overflow_rejected",
                Some((i128::MAX, NOW)),
                8_000,
                Err(BorrowError::Arithmetic),
                Err(BorrowError::Arithmetic),
            ),
        ];
        let mut outcomes = std::vec::Vec::new();
        for (scenario, quote, draw, safe_expectation, control_expectation) in cases {
            let listed = if scenario == "invalid_asset_rejected" {
                vec![&env, other.clone()]
            } else {
                vec![&env, asset.clone(), other.clone()]
            };
            let id = if scenario == "oracle_unavailable" {
                use soroban_sdk::testutils::Address as _;
                Address::generate(&env)
            } else {
                let id = fixture_oracle(&env, oracle_wasm, listed);
                let writer = Sep40OracleContractClient::new(&env, &id);
                writer.set_price(&other, &10_000, &NOW);
                if let Some((price, timestamp)) = quote {
                    writer.set_price(&asset, &price, &timestamp);
                    if scenario != "incomplete_history_rejected" {
                        let oldest = match scenario {
                            "twap_deviation_rejected" | "twap_boundary_accepted" => 160,
                            _ => 200,
                        };
                        writer.set_price(&asset, &oldest, &(timestamp - 600));
                        writer.set_price(&asset, &200, &(timestamp - 300));
                    }
                }
                id
            };
            let mut passed = true;
            let mut states = std::vec::Vec::new();
            let mut detail =
                format!("asset=Other(BTC); quote={quote:?}; draw={draw}; max_age={MAX_AGE}");
            for (enforce, expected) in [(true, safe_expectation), (false, control_expectation)] {
                if !enforce && !compare {
                    continue;
                }
                let args = (&id, &asset, enforce, MAX_AGE);
                let consumer_id = match consumer_wasm {
                    Some(wasm) => env.register(wasm, args),
                    None => env.register(LendingConsumerContract, args),
                };
                let consumer = LendingConsumerContractClient::new(&env, &consumer_id);
                let mut initial = Position {
                    debt: 0,
                    collateral_value: 0,
                    valuations: 0,
                };
                if quote == Some((0, NOW)) {
                    let oracle = Sep40OracleContractClient::new(&env, &id);
                    oracle.set_price(&asset, &200, &NOW);
                    initial.collateral_value = 20_000;
                    initial.valuations = 1;
                    passed &= matches!(consumer.try_assess(&0), Ok(Ok(value)) if value == initial);
                    oracle.set_price(&asset, &0, &NOW);
                }
                let before = consumer.position();
                let actual = consumer.try_assess(&draw);
                let after = consumer.position();
                let expected_after = expected.map_or_else(
                    |_| before.clone(),
                    |collateral_value| Position {
                        collateral_value,
                        debt: draw,
                        valuations: initial.valuations + 1,
                    },
                );
                let expected_result = expected.map(|_| expected_after.clone());
                let correct_result = match (&actual, &expected_result) {
                    (Ok(Ok(actual)), Ok(expected)) => actual == expected,
                    (Err(Ok(actual)), Err(expected)) => actual == expected,
                    _ => false,
                };
                passed &= correct_result && before == initial && after == expected_after;
                states.push(ConsumerObservation {
                    policy_enforced: enforce,
                    result: format!("{actual:?}"),
                    expected: format!("{expected_result:?}"),
                    before: (&before).into(),
                    after: (&after).into(),
                });
                detail.push_str(&format!(
                    "; policy_enforced={enforce}; expected={expected_result:?}; returned={actual:?}; before={before:?}; after={after:?}"
                ));
            }
            outcomes.push(OracleResilienceOutcome {
                scenario: scenario.into(),
                states,
                snapshot_probe: None,
                probe_status: None,
                passed,
                detail,
            });
        }
        OracleResilienceReport {
            schema_version: 1,
            protocol_version: env.ledger().get().protocol_version,
            ledger_sequence: env.ledger().sequence(),
            backend: format!(
                "oracle={}, consumer={}",
                backend_name(oracle_wasm),
                backend_name(consumer_wasm)
            ),
            ledger_timestamp: NOW,
            outcomes,
        }
    }
}

fn backend_name(wasm: Option<&[u8]>) -> &'static str {
    if wasm.is_some() {
        "wasm"
    } else {
        "native"
    }
}
