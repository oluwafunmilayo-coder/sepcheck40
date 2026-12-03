use crate::{
    Asset, ContractProbe, HostAsset, HostPriceData, OracleMetadata, OracleResilienceOutcome,
    OracleResilienceReport, Sep40OracleContractClient,
};
use serde::{Deserialize, Serialize};
use soroban_sdk::{
    symbol_short,
    testutils::{EnvTestConfig, Ledger},
    vec,
    xdr::{
        ContractDataDurability, ContractExecutable, LedgerEntry, LedgerEntryData, LedgerKey,
        LedgerKeyContractCode, LedgerKeyContractData, ScAddress, ScErrorCode, ScErrorType, ScVal,
    },
    Address, Bytes, Env, Error, IntoVal, Symbol, TryFromVal, Val, Vec,
};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotObservation {
    pub contract: String,
    pub method: String,
    pub args: ScVal,
    pub expected: ScVal,
    pub returned: Option<ScVal>,
    pub error: Option<ScVal>,
    pub unsupported: bool,
    pub unavailable_reason: Option<String>,
    pub ledger_changes: std::vec::Vec<LedgerChange>,
}

type EntryState = (Box<LedgerEntry>, Option<u32>);
type Entries<'a> = BTreeMap<&'a LedgerKey, &'a EntryState>;

fn check_executable(
    env: &Env,
    contract: &str,
    entries: &Entries<'_>,
) -> Result<Option<String>, String> {
    let address = Address::from_str(env, contract);
    let address: Val = address.into_val(env);
    let Ok(ScVal::Address(ScAddress::Contract(contract))) = ScVal::try_from_val(env, &address)
    else {
        return Err("could not encode the target contract address".into());
    };
    let instance_key = LedgerKey::ContractData(LedgerKeyContractData {
        contract: ScAddress::Contract(contract),
        key: ScVal::LedgerKeyContractInstance,
        durability: ContractDataDurability::Persistent,
    });
    let sequence = env.ledger().sequence();
    let live = |key| {
        entries
            .get(key)
            .filter(|(_, ttl)| ttl.is_some_and(|ttl| ttl >= sequence))
            .map(|(entry, _)| &entry.data)
    };
    let Some(LedgerEntryData::ContractData(instance)) = live(&instance_key) else {
        return Ok(Some("target contract instance is absent or expired".into()));
    };
    let ScVal::ContractInstance(instance) = &instance.val else {
        return Err("snapshot has an invalid contract instance entry".into());
    };
    let ContractExecutable::Wasm(hash) = &instance.executable else {
        return Ok(Some("target is not backed by snapshot WASM".into()));
    };
    let code_key = LedgerKey::ContractCode(LedgerKeyContractCode { hash: hash.clone() });
    let Some(LedgerEntryData::ContractCode(code)) = live(&code_key) else {
        return Ok(Some("target contract WASM is absent or expired".into()));
    };
    let digest = env
        .crypto()
        .sha256(&Bytes::from_slice(env, code.code.as_slice()));
    if digest.to_array() != hash.0 {
        return Err("snapshot WASM does not match the contract instance hash".into());
    }
    Ok(None)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerChange {
    pub key: LedgerKey,
    pub before: Option<EntryState>,
    pub after: Option<EntryState>,
}

pub fn prepare_fixture(wasm: &[u8], directory: &Path) -> Result<(), String> {
    let env = Env::new_with_config(EnvTestConfig {
        capture_snapshot_at_drop: false,
    });
    env.ledger()
        .with_mut(|ledger| ledger.timestamp = 1_700_000_100);
    let btc = HostAsset::Other(symbol_short!("BTC"));
    let contract = env.register(wasm, (vec![&env, btc.clone()], 2u32, 300u32));
    let writer = Sep40OracleContractClient::new(&env, &contract);
    writer.set_price(&btc, &175, &1_699_999_800);
    writer.set_price(&btc, &200, &1_700_000_100);
    let asset = Asset::Other("BTC".into());
    let case = SnapshotCase {
        contract: contract.to_string().to_string(),
        metadata: OracleMetadata {
            base: Asset::Other("USD".into()),
            decimals: 2,
            resolution: 300,
            assets: std::vec![asset.clone()],
        },
        quoted_asset: asset,
        history: [("200", 1_700_000_100), ("175", 1_699_999_800)]
            .map(|(price, timestamp)| ExpectedQuote {
                price: price.into(),
                timestamp,
            })
            .into(),
        missing_timestamp: 1_699_999_500,
        unsupported_asset: Asset::Other("UNKNOWN".into()),
    };
    fs::create_dir(directory).map_err(|e| format!("create {:?}: {e}", directory))?;
    env.to_ledger_snapshot()
        .write_file(directory.join("ledger.json"))
        .map_err(|e| format!("write ledger snapshot: {e:?}"))?;
    let case = serde_json::to_vec_pretty(&case).map_err(|e| e.to_string())?;
    fs::write(directory.join("case.json"), case).map_err(|e| format!("write case: {e}"))
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotCase {
    pub contract: String,
    pub metadata: OracleMetadata,
    pub quoted_asset: Asset,
    /// Known most recent observations, newest first. At least two are required.
    pub history: std::vec::Vec<ExpectedQuote>,
    pub missing_timestamp: u64,
    pub unsupported_asset: Asset,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedQuote {
    pub price: String,
    pub timestamp: u64,
}

fn asset(env: &Env, asset: &Asset) -> Result<HostAsset, String> {
    if !asset.is_valid_sep40_asset() {
        return Err(format!("invalid SEP-40 asset {asset}"));
    }
    Ok(match asset {
        Asset::Stellar(address) => HostAsset::Stellar(Address::from_str(env, address)),
        Asset::Other(symbol) => HostAsset::Other(Symbol::new(env, symbol)),
    })
}

pub fn check_snapshot(env: &Env, case: &SnapshotCase) -> Result<OracleResilienceReport, String> {
    if stellar_strkey::Contract::from_string(&case.contract).is_err() {
        return Err("snapshot case contract must be a contract StrKey".into());
    }
    if case.metadata.resolution == 0 || case.history.len() < 2 {
        return Err(
            "snapshot case requires positive resolution and at least two known observations".into(),
        );
    }
    if !case.metadata.assets.contains(&case.quoted_asset)
        || case.metadata.assets.contains(&case.unsupported_asset)
        || case.metadata.base == case.unsupported_asset
    {
        return Err(
            "snapshot case requires a listed quote asset and an unlisted, non-base asset".into(),
        );
    }
    let resolution = u64::from(case.metadata.resolution);
    let missing_bucket = case.missing_timestamp - case.missing_timestamp % resolution;
    if case
        .history
        .windows(2)
        .any(|pair| pair[0].timestamp <= pair[1].timestamp)
        || case
            .history
            .iter()
            .any(|quote| quote.timestamp % resolution != 0 || quote.timestamp == missing_bucket)
    {
        return Err("expectations require descending and distinct aligned observations outside the missing bucket".into());
    }
    let base = asset(env, &case.metadata.base)?;
    let mut assets = Vec::new(env);
    for item in &case.metadata.assets {
        assets.push_back(asset(env, item)?);
    }
    let quoted = asset(env, &case.quoted_asset)?;
    let unsupported = asset(env, &case.unsupported_asset)?;
    let mut history = Vec::new(env);
    for quote in &case.history {
        let price = quote
            .price
            .parse()
            .map_err(|_| format!("invalid i128 price {:?}", quote.price))?;
        history.push_back(HostPriceData {
            price,
            timestamp: quote.timestamp,
        });
    }
    let mut probes = std::vec::Vec::new();
    macro_rules! probe {
        ($name:expr, $method:literal, $expected:expr $(, $arg:expr)*) => {
            probes.push(ContractProbe {
                scenario: $name.into(), method: Symbol::new(env, $method),
                args: vec![env $(, $arg.into_val(env))*],
                expected: $expected.into_val(env),
            })
        };
    }
    probe!("base", "base", base);
    probe!("assets", "assets", assets);
    probe!("decimals", "decimals", case.metadata.decimals);
    probe!("resolution", "resolution", case.metadata.resolution);
    probe!("lastprice", "lastprice", history.first(), quoted);
    probe!(
        "prices",
        "prices",
        Some(history.clone()),
        quoted,
        history.len()
    );
    probe!(
        "prices_one",
        "prices",
        Some(vec![env, history.first().unwrap()]),
        quoted,
        1u32
    );
    for quote in history {
        probe!(
            format!("price_at_{}", quote.timestamp),
            "price",
            Some(quote.clone()),
            quoted,
            quote.timestamp
        );
    }
    probe!(
        "missing_history",
        "price",
        None::<HostPriceData>,
        quoted,
        case.missing_timestamp
    );
    probe!(
        "lastprice_unsupported",
        "lastprice",
        None::<HostPriceData>,
        unsupported
    );
    probe!(
        "price_unsupported",
        "price",
        None::<HostPriceData>,
        unsupported,
        case.history[0].timestamp
    );
    probe!(
        "prices_unsupported",
        "prices",
        None::<Vec<HostPriceData>>,
        unsupported,
        1u32
    );

    let snapshot = env.to_ledger_snapshot();
    let before: BTreeMap<_, _> = snapshot
        .entries()
        .into_iter()
        .map(|(key, value)| (&**key, value))
        .collect();
    if before.len() != snapshot.ledger_entries.len()
        || before
            .iter()
            .any(|(key, (entry, _))| **key != entry.to_key())
    {
        return Err("snapshot contains duplicate or inconsistent ledger keys".into());
    }
    let unavailable = check_executable(env, &case.contract, &before)?;
    let outcomes = probes
        .iter()
        .map(|probe| {
            let method = probe.method.to_string();
            let arg_value: Val = probe.args.into_val(env);
            let args = ScVal::try_from_val(env, &arg_value)
                .map_err(|e| format!("encode arguments: {e:?}"))?;
            let expected = ScVal::try_from_val(env, &probe.expected)
                .map_err(|e| format!("encode expectation: {e:?}"))?;

            // Values belong to the host that created them. Rebuild them before entering a fresh host.
            let mut isolated = Env::from_ledger_snapshot(snapshot.clone());
            isolated.set_config(EnvTestConfig {
                capture_snapshot_at_drop: false,
            });
            let contract = Address::from_str(&isolated, &case.contract);
            let call_args = Vec::<Val>::try_from_val(&isolated, &args)
                .map_err(|e| format!("decode arguments: {e:?}"))?;
            let mut observation = SnapshotObservation {
                contract: case.contract.clone(),
                method: method.clone(),
                args,
                expected,
                returned: None,
                error: None,
                unsupported: unavailable.is_some(),
                unavailable_reason: unavailable.clone(),
                ledger_changes: std::vec::Vec::new(),
            };
            let observed = if let Some(reason) = &unavailable {
                reason.clone()
            } else {
                let result = isolated.try_invoke_contract::<Val, Error>(
                    &contract,
                    &Symbol::new(&isolated, &method),
                    call_args,
                );
                match result {
                    Ok(Ok(value)) => {
                        let value = ScVal::try_from_val(&isolated, &value)
                            .map_err(|e| format!("export return value: {e:?}"))?;
                        let detail = format!("{value:?}");
                        observation.returned = Some(value);
                        detail
                    }
                    Err(Ok(error)) => {
                        observation.unsupported = (error.is_type(ScErrorType::Storage)
                            && error.is_code(ScErrorCode::MissingValue))
                            || error.is_type(ScErrorType::Budget);
                        observation.error = Some(
                            ScVal::try_from(error).map_err(|e| format!("export error: {e:?}"))?,
                        );
                        format!("{error:?}")
                    }
                    Ok(Err(error)) => return Err(format!("decode return value: {error:?}")),
                    Err(Err(error)) => format!("host invocation error: {error:?}"),
                }
            };
            let after_snapshot = isolated.to_ledger_snapshot();
            let after: BTreeMap<_, _> = after_snapshot
                .entries()
                .into_iter()
                .map(|(key, value)| (&**key, value))
                .collect();
            for key in before
                .keys()
                .chain(after.keys().filter(|key| !before.contains_key(*key)))
            {
                let prior = before.get(key).copied();
                let current = after.get(key).copied();
                if prior != current {
                    observation.ledger_changes.push(LedgerChange {
                        key: (*key).clone(),
                        before: prior.cloned(),
                        after: current.cloned(),
                    });
                }
            }
            Ok(OracleResilienceOutcome {
                scenario: probe.scenario.clone(),
                passed: observation.returned.as_ref() == Some(&observation.expected),
                detail: format!(
                    "call {method}{:?}, expected {:?}, observed {observed}, {} ledger changes",
                    observation.args,
                    observation.expected,
                    observation.ledger_changes.len(),
                ),
                states: std::vec::Vec::new(),
                snapshot_probe: Some(observation),
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(OracleResilienceReport {
        schema_version: 1,
        backend: "ledger-snapshot".into(),
        protocol_version: snapshot.protocol_version,
        ledger_sequence: snapshot.sequence_number,
        ledger_timestamp: snapshot.timestamp,
        outcomes,
    })
}
