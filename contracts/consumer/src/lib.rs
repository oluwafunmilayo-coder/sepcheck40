#![no_std]

use sep_40_oracle::{Asset, PriceData, PriceFeedClient};
use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, symbol_short, Address, Env,
};

#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum BorrowError {
    MissingQuote = 1,
    NonPositiveQuote = 2,
    FutureQuote = 3,
    StaleQuote = 4,
    Arithmetic = 5,
    InsufficientCollateral = 6,
    OracleUnavailable = 7,
    InvalidHistory = 8,
    ExcessiveMovement = 9,
    TwapDeviation = 10,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Position {
    pub debt: i128,
    pub collateral_value: i128,
    pub valuations: u32,
}

#[contract]
pub struct LendingConsumerContract;

#[contractimpl]
impl LendingConsumerContract {
    pub fn __constructor(
        env: Env,
        oracle: Address,
        asset: Asset,
        enforce_policy: bool,
        max_age: u64,
    ) {
        let storage = env.storage().instance();
        storage.set(&symbol_short!("oracle"), &oracle);
        storage.set(&symbol_short!("asset"), &asset);
        storage.set(&symbol_short!("enforce"), &enforce_policy);
        storage.set(&symbol_short!("max_age"), &max_age);
        storage.set(
            &symbol_short!("position"),
            &Position {
                debt: 0,
                collateral_value: 0,
                valuations: 0,
            },
        );
    }

    pub fn position(env: Env) -> Position {
        env.storage()
            .instance()
            .get(&symbol_short!("position"))
            .unwrap()
    }

    // Fixture model: 100 whole collateral units, a 50% LTV, and debt in oracle quote units.
    pub fn assess(env: Env, draw: i128) -> Result<Position, BorrowError> {
        let storage = env.storage().instance();
        let oracle = storage.get(&symbol_short!("oracle")).unwrap();
        let asset = storage.get(&symbol_short!("asset")).unwrap();
        let enforce: bool = storage.get(&symbol_short!("enforce")).unwrap();
        let max_age: u64 = storage.get(&symbol_short!("max_age")).unwrap();
        let mut position = Self::position(env.clone());
        position.valuations = position
            .valuations
            .checked_add(1)
            .ok_or(BorrowError::Arithmetic)?;
        // A provisional write makes the rollback check observable when the call fails.
        storage.set(&symbol_short!("position"), &position);

        let client = PriceFeedClient::new(&env, &oracle);
        let quote = client
            .try_lastprice(&asset)
            .map_err(|_| BorrowError::OracleUnavailable)?
            .map_err(|_| BorrowError::OracleUnavailable)?
            .ok_or(BorrowError::MissingQuote)?;
        if enforce {
            if quote.price <= 0 {
                return Err(BorrowError::NonPositiveQuote);
            }
            let age = env
                .ledger()
                .timestamp()
                .checked_sub(quote.timestamp)
                .ok_or(BorrowError::FutureQuote)?;
            if age > max_age {
                return Err(BorrowError::StaleQuote);
            }
        }
        position.collateral_value = quote
            .price
            .checked_mul(100)
            .ok_or(BorrowError::Arithmetic)?;
        if enforce {
            Self::check_history(&client, &asset, &quote)?;
        }
        let debt = position
            .debt
            .checked_add(draw)
            .ok_or(BorrowError::Arithmetic)?;
        if draw < 0 || debt > position.collateral_value / 2 {
            return Err(BorrowError::InsufficientCollateral);
        }
        position.debt = debt;
        storage.set(&symbol_short!("position"), &position);
        Ok(position)
    }

    fn check_history(
        client: &PriceFeedClient<'_>,
        asset: &Asset,
        spot: &PriceData,
    ) -> Result<(), BorrowError> {
        let history = client
            .try_prices(asset, &3)
            .map_err(|_| BorrowError::OracleUnavailable)?
            .map_err(|_| BorrowError::OracleUnavailable)?
            .ok_or(BorrowError::InvalidHistory)?;
        if history.len() != 3 {
            return Err(BorrowError::InvalidHistory);
        }
        let read = |index| {
            history
                .try_get(index)
                .map_err(|_| BorrowError::OracleUnavailable)?
                .ok_or(BorrowError::InvalidHistory)
        };
        let latest = read(0)?;
        let previous = read(1)?;
        let oldest = read(2)?;
        if latest.price != spot.price
            || latest.timestamp != spot.timestamp
            || previous.price <= 0
            || oldest.price <= 0
            || latest.timestamp.checked_sub(previous.timestamp) != Some(300)
            || previous.timestamp.checked_sub(oldest.timestamp) != Some(300)
        {
            return Err(BorrowError::InvalidHistory);
        }

        if spot.price.abs_diff(previous.price) > (previous.price as u128) / 3 {
            return Err(BorrowError::ExcessiveMovement);
        }
        // Linear interpolation over the preceding interval, excluding the spot quote.
        let low = previous.price.min(oldest.price);
        let high = previous.price.max(oldest.price);
        let twap = low + (high - low) / 2;
        if spot.price.abs_diff(twap) > (twap as u128) / 5 {
            return Err(BorrowError::TwapDeviation);
        }
        Ok(())
    }
}
