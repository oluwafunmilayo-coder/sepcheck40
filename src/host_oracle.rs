use soroban_sdk::{contract, contractimpl, contracttype, symbol_short, Address, Env, Symbol, Vec};

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostPriceData {
    pub price: i128,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OracleKey {
    Base,
    Assets,
    Decimals,
    Resolution,
    Price(Symbol),
    History(Symbol),
}

/// Complete 7-method SEP-40 compatible Soroban oracle contract (`base`, `assets`, `decimals`,
/// `resolution`, `lastprice`, `price`, `prices`) with deterministic fault-injection helpers.
#[contract]
pub struct Sep40OracleContract;

#[contractimpl]
impl Sep40OracleContract {
    pub fn init(env: Env, decimals: u32, resolution: u32) {
        env.storage()
            .instance()
            .set(&OracleKey::Base, &symbol_short!("USD"));
        env.storage().instance().set(&OracleKey::Decimals, &decimals);
        env.storage()
            .instance()
            .set(&OracleKey::Resolution, &resolution);
        let empty: Vec<Symbol> = Vec::new(&env);
        env.storage().instance().set(&OracleKey::Assets, &empty);
    }

    /// SEP-40 method 1/7: Return the base asset symbol (e.g. USD).
    pub fn base(env: Env) -> Symbol {
        env.storage()
            .instance()
            .get(&OracleKey::Base)
            .unwrap_or_else(|| symbol_short!("USD"))
    }

    /// SEP-40 method 2/7: Return the list of all quoted assets supported by this oracle.
    pub fn assets(env: Env) -> Vec<Symbol> {
        env.storage()
            .instance()
            .get(&OracleKey::Assets)
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// SEP-40 method 3/7: Return fixed-point decimal precision for returned prices.
    pub fn decimals(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&OracleKey::Decimals)
            .unwrap_or(14)
    }

    /// SEP-40 method 4/7: Return nominal update resolution in seconds.
    pub fn resolution(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&OracleKey::Resolution)
            .unwrap_or(300)
    }

    /// Admin/test helper to push a new price observation and append it to the asset's history.
    pub fn set_price(env: Env, asset: Symbol, price: i128, timestamp: u64) {
        let data = HostPriceData { price, timestamp };
        env.storage()
            .persistent()
            .set(&OracleKey::Price(asset.clone()), &data);

        let hist_key = OracleKey::History(asset.clone());
        let mut history: Vec<HostPriceData> = env
            .storage()
            .persistent()
            .get(&hist_key)
            .unwrap_or_else(|| Vec::new(&env));
        history.push_back(data);
        env.storage().persistent().set(&hist_key, &history);

        let mut list: Vec<Symbol> = env
            .storage()
            .instance()
            .get(&OracleKey::Assets)
            .unwrap_or_else(|| Vec::new(&env));
        if !list.contains(&asset) {
            list.push_back(asset);
            env.storage().instance().set(&OracleKey::Assets, &list);
        }
    }

    /// SEP-40 method 5/7: Return the most recent price observation for `asset`.
    pub fn lastprice(env: Env, asset: Symbol) -> Option<HostPriceData> {
        env.storage().persistent().get(&OracleKey::Price(asset))
    }

    /// SEP-40 method 6/7: Return the historical price at or immediately preceding `timestamp`.
    pub fn price(env: Env, asset: Symbol, timestamp: u64) -> Option<HostPriceData> {
        let history: Vec<HostPriceData> = env
            .storage()
            .persistent()
            .get(&OracleKey::History(asset))?;
        let mut best: Option<HostPriceData> = None;
        for entry in history.iter() {
            if entry.timestamp <= timestamp {
                match &best {
                    None => best = Some(entry),
                    Some(prev) if entry.timestamp >= prev.timestamp => best = Some(entry),
                    _ => {}
                }
            }
        }
        best
    }

    /// SEP-40 method 7/7: Return up to `records` most recent historical observations in reverse chronological order.
    pub fn prices(env: Env, asset: Symbol, records: u32) -> Option<Vec<HostPriceData>> {
        if records == 0 {
            return Some(Vec::new(&env));
        }
        let history: Vec<HostPriceData> = env
            .storage()
            .persistent()
            .get(&OracleKey::History(asset))?;
        if history.is_empty() {
            return None;
        }
        let mut out: Vec<HostPriceData> = Vec::new(&env);
        let len = history.len();
        let take = len.min(records);
        for offset in 0..take {
            let idx = len - 1 - offset;
            if let Some(item) = history.get(idx) {
                out.push_back(item);
            }
        }
        Some(out)
    }
}

/// Real Soroban DeFi lending consumer contract that queries a SEP-40 oracle before
/// approving a collateralized borrow. Enforces staleness and non-positive price guards.
#[contract]
pub struct LendingConsumerContract;

#[contractimpl]
impl LendingConsumerContract {
    /// Returns maximum borrowable USD value (scaled by oracle decimals) if the oracle quote
    /// is present, positive, and fresher than `max_age_seconds`. Returns `None` if unsafe.
    pub fn safe_borrow_limit(
        env: Env,
        oracle_id: Address,
        asset: Symbol,
        collateral_units: i128,
        max_age_seconds: u64,
    ) -> Option<i128> {
        let oracle = Sep40OracleContractClient::new(&env, &oracle_id);
        let quote = oracle.lastprice(&asset)?;
        if quote.price <= 0 {
            return None;
        }
        let now = env.ledger().timestamp();
        if now.saturating_sub(quote.timestamp) > max_age_seconds {
            return None;
        }
        // 50% LTV safety factor
        Some((collateral_units * quote.price) / 2)
    }
}

/// Intentionally vulnerable lending consumer that ignores oracle staleness and
/// non-positive price guards — used as a negative control for resilience testing.
#[contract]
pub struct VulnerableLendingConsumer;

#[contractimpl]
impl VulnerableLendingConsumer {
    pub fn unsafe_borrow_limit(
        env: Env,
        oracle_id: Address,
        asset: Symbol,
        collateral_units: i128,
    ) -> Option<i128> {
        let oracle = Sep40OracleContractClient::new(&env, &oracle_id);
        let quote = oracle.lastprice(&asset)?;
        // BUG: No staleness check and no non-positive price guard!
        Some((collateral_units * quote.price) / 2)
    }
}
