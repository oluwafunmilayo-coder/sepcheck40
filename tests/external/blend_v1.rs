use pool::{PoolError, Request, RequestType};
use sep_40_oracle::{Asset, PriceData};
use soroban_sdk::{
    contract, contractimpl, testutils::Address as _, vec, Address, Env, Error, Symbol,
};
use test_suites::{
    create_fixture_with_data,
    test_fixture::{TestFixture, TokenIndex, SCALAR_7},
};

#[contract]
struct QuoteFixture;

#[contractimpl]
impl QuoteFixture {
    pub fn decimals() -> u32 {
        7
    }

    pub fn lastprice(env: Env, asset: Asset) -> Option<PriceData> {
        let Asset::Stellar(address) = asset else {
            return None;
        };
        env.storage().instance().get(&address)
    }
}

#[derive(Debug, PartialEq)]
struct State {
    collateral: Option<i128>,
    debt: Option<i128>,
    supply_positions: u32,
    borrower_balances: [i128; 2],
    pool_balances: [i128; 2],
    reserve_shares: [i128; 2],
}

fn state(fixture: &TestFixture, user: &Address) -> State {
    let pool = &fixture.pools[0];
    let stable = &fixture.tokens[TokenIndex::STABLE];
    let xlm = &fixture.tokens[TokenIndex::XLM];
    let positions = pool.pool.get_positions(user);
    State {
        collateral: positions.collateral.get(pool.reserves[&TokenIndex::STABLE]),
        debt: positions.liabilities.get(pool.reserves[&TokenIndex::XLM]),
        supply_positions: positions.supply.len(),
        borrower_balances: [stable.balance(user), xlm.balance(user)],
        pool_balances: [
            stable.balance(&pool.pool.address),
            xlm.balance(&pool.pool.address),
        ],
        reserve_shares: [
            fixture.read_reserve_data(0, TokenIndex::STABLE).b_supply,
            fixture.read_reserve_data(0, TokenIndex::XLM).d_supply,
        ],
    }
}

#[test]
fn blend_v1_submit_oracle_matrix() {
    for (name, price, age) in [
        ("healthy", Some(SCALAR_7), 0),
        ("stale", Some(SCALAR_7), 86_401),
        ("missing", None, 0),
        ("zero", Some(0), 0),
        ("large_fresh_movement", Some(3 * SCALAR_7), 0),
    ] {
        let fixture = create_fixture_with_data(true);
        let env = &fixture.env;
        let pool = &fixture.pools[0].pool;
        let stable = &fixture.tokens[TokenIndex::STABLE];
        let xlm = &fixture.tokens[TokenIndex::XLM];
        let oracle = env.register_contract(None, QuoteFixture);
        let mut config = fixture.read_pool_config(0);
        config.oracle = oracle.clone();
        env.as_contract(&pool.address, || {
            env.storage()
                .instance()
                .set(&Symbol::new(env, "Config"), &config);
        });
        let collateral_amount = 1_000 * 1_000_000;
        let borrow_amount = 100 * SCALAR_7;
        let now = env.ledger().timestamp();
        let timestamp = now - age;
        if name == "large_fresh_movement" {
            env.as_contract(&oracle, || {
                env.storage().instance().set(
                    &stable.address,
                    &PriceData {
                        price: SCALAR_7,
                        timestamp: now - 300,
                    },
                );
            });
            let baseline = QuoteFixtureClient::new(env, &oracle)
                .lastprice(&Asset::Stellar(stable.address.clone()))
                .unwrap();
            assert_eq!(baseline.price, SCALAR_7);
        }
        let user = Address::generate(env);
        stable.mint(&user, &collateral_amount);
        env.as_contract(&oracle, || {
            let storage = env.storage().instance();
            storage.set(
                &xlm.address,
                &PriceData {
                    price: SCALAR_7 / 10,
                    timestamp: now,
                },
            );
            match price {
                Some(price) => storage.set(&stable.address, &PriceData { price, timestamp }),
                None => storage.remove(&stable.address),
            }
        });
        let before = state(&fixture, &user);
        let request = vec![
            env,
            Request {
                request_type: RequestType::SupplyCollateral as u32,
                address: stable.address.clone(),
                amount: collateral_amount,
            },
            Request {
                request_type: RequestType::Borrow as u32,
                address: xlm.address.clone(),
                amount: borrow_amount,
            },
        ];
        let result = pool.try_submit(&user, &user, &user, &request);
        let after = state(&fixture, &user);
        let status = match (name, result) {
            ("healthy" | "large_fresh_movement", Ok(Ok(positions))) => {
                assert_eq!(
                    positions
                        .collateral
                        .get(fixture.pools[0].reserves[&TokenIndex::STABLE]),
                    after.collateral
                );
                assert_eq!(
                    positions
                        .liabilities
                        .get(fixture.pools[0].reserves[&TokenIndex::XLM]),
                    after.debt
                );
                assert!(after.collateral.unwrap() > 0 && after.debt.unwrap() > 0);
                assert_eq!(after.borrower_balances, [0, borrow_amount]);
                assert_eq!(
                    after.pool_balances,
                    [
                        before.pool_balances[0] + collateral_amount,
                        before.pool_balances[1] - borrow_amount
                    ]
                );
                assert_eq!(
                    after.reserve_shares[0] - before.reserve_shares[0],
                    after.collateral.unwrap()
                );
                assert_eq!(
                    after.reserve_shares[1] - before.reserve_shares[1],
                    after.debt.unwrap()
                );
                "accepted".to_owned()
            }
            ("stale", Err(Ok(error))) => {
                assert_eq!(
                    error,
                    Error::from_contract_error(PoolError::StalePrice as u32)
                );
                assert_eq!(before, after);
                format!("{error:?}")
            }
            ("zero", Err(Ok(error))) => {
                assert_eq!(
                    error,
                    Error::from_contract_error(PoolError::InvalidHf as u32)
                );
                assert_eq!(before, after);
                format!("{error:?}")
            }
            ("missing", Err(Ok(error))) => {
                assert_eq!(
                    error,
                    Error::from_type_and_code(
                        soroban_sdk::xdr::ScErrorType::Context,
                        soroban_sdk::xdr::ScErrorCode::InvalidAction,
                    )
                );
                assert_eq!(before, after);
                format!("{error:?}")
            }
            (_, Err(error)) => panic!("{name}: unexpected error {error:?}"),
            (_, Ok(_)) => panic!("{name}: unexpected result"),
        };
        println!("{name}: {status}\n  before={before:?}\n  after={after:?}");
    }
}
