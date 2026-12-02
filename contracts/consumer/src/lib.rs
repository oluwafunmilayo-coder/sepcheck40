#![no_std]

use sep_40_oracle::{Asset, PriceFeedClient};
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

        let quote = PriceFeedClient::new(&env, &oracle)
            .lastprice(&asset)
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
}
