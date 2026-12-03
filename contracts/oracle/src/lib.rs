#![no_std]

use sep_40_oracle::{Asset, PriceData, PriceFeedTrait};
use soroban_sdk::{contract, contractimpl, contracttype, symbol_short, Env, Map, Vec};

#[contracttype]
enum Key {
    Assets,
    Decimals,
    Resolution,
    History(Asset),
}

#[contract]
pub struct Sep40OracleContract;

#[contractimpl]
impl Sep40OracleContract {
    pub fn __constructor(env: Env, assets: Vec<Asset>, decimals: u32, resolution: u32) {
        assert!(resolution > 0);
        env.storage().instance().set(&Key::Assets, &assets);
        env.storage().instance().set(&Key::Decimals, &decimals);
        env.storage().instance().set(&Key::Resolution, &resolution);
    }

    // Only for isolated tests. Accepts invalid values so consumer policy can be exercised.
    pub fn set_price(env: Env, asset: Asset, price: i128, timestamp: u64) {
        assert!(Self::assets(env.clone()).contains(&asset));
        assert_eq!(timestamp % u64::from(Self::resolution(env.clone())), 0);
        let key = Key::History(asset);
        let mut history = Self::history(&env, &key);
        history.set(timestamp, price);
        env.storage().persistent().set(&key, &history);
    }

    fn history(env: &Env, key: &Key) -> Map<u64, i128> {
        env.storage()
            .persistent()
            .get(key)
            .unwrap_or_else(|| Map::new(env))
    }
}

#[contractimpl]
impl PriceFeedTrait for Sep40OracleContract {
    fn base(_env: Env) -> Asset {
        Asset::Other(symbol_short!("USD"))
    }

    fn assets(env: Env) -> Vec<Asset> {
        env.storage().instance().get(&Key::Assets).unwrap()
    }

    fn decimals(env: Env) -> u32 {
        env.storage().instance().get(&Key::Decimals).unwrap()
    }

    fn resolution(env: Env) -> u32 {
        env.storage().instance().get(&Key::Resolution).unwrap()
    }

    fn price(env: Env, asset: Asset, timestamp: u64) -> Option<PriceData> {
        let resolution = u64::from(Self::resolution(env.clone()));
        let timestamp = timestamp - timestamp % resolution;
        let price = Self::history(&env, &Key::History(asset)).get(timestamp)?;
        Some(PriceData { price, timestamp })
    }

    fn prices(env: Env, asset: Asset, records: u32) -> Option<Vec<PriceData>> {
        let mut result = Vec::new(&env);
        let history = Self::history(&env, &Key::History(asset));
        for (timestamp, price) in history.iter().rev().take(records as usize) {
            result.push_back(PriceData { price, timestamp });
        }
        (!result.is_empty()).then_some(result)
    }

    fn lastprice(env: Env, asset: Asset) -> Option<PriceData> {
        #[cfg(feature = "snapshot-regression")]
        if let Asset::Other(symbol) = &asset {
            if *symbol == symbol_short!("UNKNOWN") {
                env.storage()
                    .persistent()
                    .extend_ttl(&Key::History(asset.clone()), 1, 2);
            }
            if *symbol == symbol_short!("BUDGET") {
                while !env.storage().persistent().has(&Key::History(asset.clone())) {}
            }
            if *symbol == symbol_short!("TRAP") {
                panic!("fixture execution trap");
            }
        }
        let (timestamp, price) = Self::history(&env, &Key::History(asset))
            .iter()
            .next_back()?;
        Some(PriceData { price, timestamp })
    }
}
