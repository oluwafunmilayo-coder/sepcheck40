use crate::{
    run_contract_probes, Asset, ContractProbe, HostAsset, HostPriceData, OracleMetadata,
    OracleResilienceReport,
};
use serde::{Deserialize, Serialize};
use soroban_sdk::{vec, Address, Env, IntoVal, Symbol, Vec};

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
    let contract = Address::from_str(env, &case.contract);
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

    Ok(run_contract_probes(
        env,
        &contract,
        "ledger-snapshot",
        &probes,
    ))
}
