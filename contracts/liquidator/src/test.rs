//! Against Blend's own pool contract: `blend/pool.wasm` is the v2 release that runs on Stellar,
//! and the tests refuse any other bytes. Only its backstop, which plays no part in a liquidation,
//! is replaced by a stub that says the pool is insured.

extern crate std;

use crate::{Liquidated, LiquidatorContract, LiquidatorContractClient, LiquidatorError};
use clearexit_oracle_guard::{Asset as GuardAsset, OracleGuardContract};
use clearexit_price_feed::{Asset, PriceFeedContract, PriceFeedContractClient};
use clearexit_vault::{ClearExitVaultContract, ClearExitVaultContractClient};
use soroban_sdk::{
    contract, contractimpl,
    testutils::{Address as _, Events as _, IssuerFlags, Ledger as _},
    token::{StellarAssetClient, TokenClient},
    vec, Address, Bytes, Env, Event as _, String, Vec,
};

mod blend {
    soroban_sdk::contractimport!(file = "./blend/pool.wasm");
}

/// `lendingPoolV2` in github.com/blend-capital/blend-utils, for Testnet, and the hash of the pools
/// that Blend's factory deploys on mainnet.
const BLEND_POOL_V2: &str = "a41fc53d6753b6c04eb15b021c55052366a4c8e0e21bc72700f461264ec1350e";
const ONE: i128 = 10_000_000;
const DAY: u64 = 86_400;
const NAV: i128 = 10_425_000; // 1.0425 USDC

#[soroban_sdk::contracttype]
pub struct PoolBackstopData {
    pub blnd: i128,
    pub q4w_pct: i128,
    pub shares: i128,
    pub token_spot_price: i128,
    pub tokens: i128,
    pub usdc: i128,
}

#[contract]
pub struct InsuredBackstop;

#[contractimpl]
impl InsuredBackstop {
    pub fn pool_data(_env: Env, _pool: Address) -> PoolBackstopData {
        PoolBackstopData {
            blnd: 1_000_000 * ONE,
            q4w_pct: 0,
            shares: 100_000 * ONE,
            token_spot_price: ONE / 2,
            tokens: 100_000 * ONE,
            usdc: 25_000 * ONE,
        }
    }
}

struct Weekend {
    env: Env,
    usdc: StellarAssetClient<'static>,
    rwa: StellarAssetClient<'static>,
    feed: PriceFeedContractClient<'static>,
    operator: Address,
    pool: blend::Client<'static>,
    vault: ClearExitVaultContractClient<'static>,
    liquidator: LiquidatorContractClient<'static>,
    borrower: Address,
}

fn reserve(c_factor: u32, l_factor: u32) -> blend::ReserveConfig {
    blend::ReserveConfig {
        decimals: 7,
        c_factor,
        l_factor,
        util: 8_000_000,
        max_util: 9_500_000,
        r_base: 100_000,
        r_one: 500_000,
        r_two: 5_000_000,
        r_three: 1_5000000,
        reactivity: 20,
        index: 0,
        supply_cap: 100_000_000 * ONE,
        enabled: true,
    }
}

/// The operator states the NAV once, with its yield, valid for four days.
fn attest(feed: &PriceFeedContractClient, operator: &Address, usdc: &Address, rwa: &Address) {
    let until = feed.env.ledger().timestamp() + 4 * DAY;
    for (asset, nav, yield_bps) in [(usdc, ONE, 0), (rwa, NAV, 400)] {
        feed.attest_nav(
            operator,
            &Asset::Stellar(asset.clone()),
            &nav,
            &yield_bps,
            &until,
        );
    }
}

impl Weekend {
    /// Friday: a Blend pool takes the fund as collateral, and a borrower uses all of its credit.
    fn friday() -> Self {
        let env = Env::default();
        env.mock_all_auths_allowing_non_root_auth(); // the setup deploys from outside any contract
        env.ledger().with_mut(|l| {
            l.timestamp = 1_800_000_000;
            l.sequence_number = 1_000;
            l.max_entry_ttl = 3_110_400;
            l.min_persistent_entry_ttl = 2_073_600;
        });
        let admin = Address::generate(&env);
        let asset = |flags: &[IssuerFlags]| {
            let sac = env.register_stellar_asset_contract_v2(Address::generate(&env));
            flags.iter().for_each(|f| sac.issuer().set_flag(*f));
            StellarAssetClient::new(&env, &sac.address())
        };
        let usdc = asset(&[]);
        let rwa = asset(&[IssuerFlags::RequiredFlag, IssuerFlags::RevocableFlag]);

        let operator = Address::generate(&env);
        let feed = PriceFeedContractClient::new(
            &env,
            &env.register(
                PriceFeedContract,
                (
                    &admin,
                    &operator,
                    7_u32,
                    Asset::Stellar(usdc.address.clone()),
                ),
            ),
        );
        attest(&feed, &operator, &usdc.address, &rwa.address);
        let guard = env.register(
            OracleGuardContract,
            (
                &admin,
                GuardAsset::Stellar(rwa.address.clone()),
                vec![&env, feed.address.clone()],
                1_u32,
                3_600_u64,
                200_u32,
                50_u32,
            ),
        );
        let vault = ClearExitVaultContractClient::new(
            &env,
            &env.register(
                ClearExitVaultContract,
                (
                    &admin,
                    &rwa.address,
                    &usdc.address,
                    &guard,
                    25_u32,
                    500_u32,
                    1_000_u32,
                    86_400_u64,
                ),
            ),
        );
        let pool = blend::Client::new(
            &env,
            &env.register(
                blend::WASM,
                (
                    &admin,
                    String::from_str(&env, "Funds"),
                    &feed.address,
                    1_000_000_u32,
                    4_u32,
                    ONE,
                    env.register(InsuredBackstop, ()),
                    Address::generate(&env),
                ),
            ),
        );
        let liquidator = LiquidatorContractClient::new(&env, &env.register(LiquidatorContract, ()));
        for holder in [&vault.address, &pool.address, &liquidator.address] {
            rwa.set_authorized(holder, &true);
        }
        pool.queue_set_reserve(&usdc.address, &reserve(9_500_000, 9_500_000));
        pool.set_reserve(&usdc.address);
        pool.queue_set_reserve(&rwa.address, &reserve(9_000_000, 9_000_000));
        pool.set_reserve(&rwa.address);
        pool.set_status(&0);

        let borrower = Address::generate(&env);
        let w = Weekend {
            env,
            usdc,
            rwa,
            feed,
            operator,
            pool,
            vault,
            liquidator,
            borrower,
        };
        let lp = Address::generate(&w.env);
        w.usdc.mint(&lp, &(200_000 * ONE));
        w.vault.deposit_usdc(&lp, &(100_000 * ONE));
        w.submit(&lp, &[(2, &w.usdc.address, 10_000 * ONE)]);
        w.rwa.set_authorized(&w.borrower, &true);
        w.rwa.mint(&w.borrower, &(10_000 * ONE));
        w.submit(
            &w.borrower,
            &[
                (2, &w.rwa.address, 10_000 * ONE),
                (4, &w.usdc.address, 8_913 * ONE),
            ],
        );
        w.env.mock_all_auths(); // from here on, a contract that signs for itself has to say so
        w
    }

    fn submit(&self, who: &Address, requests: &[(u32, &Address, i128)]) {
        let mut list: Vec<blend::Request> = Vec::new(&self.env);
        for (request_type, address, amount) in requests {
            list.push_back(blend::Request {
                request_type: *request_type,
                address: (*address).clone(),
                amount: *amount,
            });
        }
        self.pool.submit(who, who, who, &list);
    }

    fn pass(&self, secs: u64) {
        self.env.ledger().with_mut(|l| {
            l.timestamp += secs;
            l.sequence_number += (secs / 5) as u32;
        });
    }

    fn open_auction(&self) {
        self.pool.new_auction(
            &0,
            &self.borrower,
            &vec![&self.env, self.usdc.address.clone()],
            &vec![&self.env, self.rwa.address.clone()],
            &50,
        );
    }

    fn balance(&self, who: &Address) -> i128 {
        TokenClient::new(&self.env, &self.usdc.address).balance(who)
    }
}

#[test]
fn the_pool_is_the_one_blend_released() {
    let env = Env::default();
    let hash = env
        .crypto()
        .sha256(&Bytes::from_slice(&env, blend::WASM))
        .to_array();
    let hash: std::string::String = hash.iter().map(|b| std::format!("{b:02x}")).collect();
    assert_eq!(hash, BLEND_POOL_V2);
}

/// Sunday: the interest has eaten the margin. Somebody with cash and no approval from the issuer
/// repays the loan, sells the fund and leaves with a profit, in one transaction.
#[test]
fn a_loan_is_liquidated_on_a_sunday_by_someone_the_issuer_never_approved() {
    // A hundred million shares of a fund with 18 decimals still count as all of the collateral.
    assert!(super::EVERYTHING > 100_000_000 * 10_i128.pow(18));
    let w = Weekend::friday();
    w.pass(2 * DAY);
    w.open_auction();
    w.pass(200 * 5 + 5);

    let someone = Address::generate(&w.env);
    let cash = 6_000 * ONE;
    w.usdc.mint(&someone, &cash);
    let rwa = TokenClient::new(&w.env, &w.rwa.address);
    let owed_before = w.balance(&w.pool.address);
    // Half of the loan, about 4,457 USDC, for collateral worth about 7% more, less the vault's fee.
    let expected = 3_177_104_595;
    // The recorder that mocks the signatures spends more than the default budget. The real
    // transaction is held to the network's limits below, and on Testnet.
    w.env.cost_estimate().budget().reset_unlimited();
    let profit = w.liquidator.liquidate(
        &someone,
        &w.pool.address,
        &w.borrower,
        &100,
        &w.vault.address,
        &cash,
        &expected, // what it asks for is exactly what it gets
    );
    let events = w.env.events().all();
    let used = w.env.cost_estimate().resources();
    assert!(used.instructions < 400_000_000 && used.write_entries < 200);

    assert_eq!(profit, expected);
    assert_eq!(w.balance(&someone), cash + profit);
    let told = Liquidated {
        pool: w.pool.address.clone(),
        borrower: w.borrower.clone(),
        liquidator: someone,
        debt_repaid: w.balance(&w.pool.address) - owed_before,
        rwa_sold: rwa.balance(&w.vault.address),
        usdc_back: cash + profit,
        profit,
    };
    assert_eq!(
        events.filter_by_contract(&w.liquidator.address).events(),
        [told.to_xdr(&w.env, &w.liquidator.address)]
    );
    assert_eq!(
        (
            w.balance(&w.liquidator.address),
            rwa.balance(&w.liquidator.address)
        ),
        (0, 0)
    );
    assert!(w.vault.check_invariants().all_hold);
}

/// Whatever goes wrong on the way, the liquidator still has all of its cash.
#[test]
fn a_liquidation_that_does_not_pay_is_undone() {
    let w = Weekend::friday();
    w.pass(2 * DAY);
    w.open_auction();
    let someone = Address::generate(&w.env);
    w.usdc.mint(&someone, &(6_000 * ONE));
    let attempt = |cash: i128, min_profit: i128| {
        w.env.cost_estimate().budget().reset_unlimited();
        let result = w.liquidator.try_liquidate(
            &someone,
            &w.pool.address,
            &w.borrower,
            &100,
            &w.vault.address,
            &cash,
            &min_profit,
        );
        assert_eq!(w.balance(&w.liquidator.address), 0);
        result.map(|r| r.unwrap()).map_err(|e| e.ok())
    };

    w.pass(100 * 5); // the auction offers only half of the collateral yet
    assert_eq!(
        attempt(6_000 * ONE, 0),
        Err(Some(LiquidatorError::ProfitTooSmall))
    );
    w.pass(100 * 5 + 5);
    assert_eq!(
        attempt(6_000 * ONE, 330 * ONE),
        Err(Some(LiquidatorError::ProfitTooSmall))
    );
    assert_eq!(attempt(0, 0), Err(Some(LiquidatorError::InvalidAmount)));
    assert!(attempt(4_000 * ONE, 0).is_err()); // less than the debt: Blend refuses
    w.rwa.set_authorized(&w.liquidator.address, &false);
    assert!(attempt(6_000 * ONE, 0).is_err()); // the issuer withdrew its approval
    w.rwa.set_authorized(&w.liquidator.address, &true);
    w.vault.set_paused(&true);
    assert!(attempt(6_000 * ONE, 0).is_err()); // nobody buys the collateral
    w.vault.set_paused(&false);
    assert_eq!(w.balance(&someone), 6_000 * ONE);

    assert!(attempt(6_000 * ONE, 300 * ONE).unwrap() > 300 * ONE);
}

/// The vault buys one fund. If the auction also pays with something else, keeping it is not an option.
#[test]
fn collateral_the_vault_does_not_buy_undoes_the_liquidation() {
    let w = Weekend::friday();
    w.usdc.mint(&w.borrower, &(100 * ONE));
    w.submit(
        &w.borrower,
        &[
            (2, &w.usdc.address, 100 * ONE),
            (4, &w.usdc.address, 90 * ONE),
        ],
    );
    w.pass(2 * DAY);
    w.pool.new_auction(
        &0,
        &w.borrower,
        &vec![&w.env, w.usdc.address.clone()],
        &vec![&w.env, w.rwa.address.clone(), w.usdc.address.clone()],
        &50,
    );
    w.pass(200 * 5 + 5);
    let someone = Address::generate(&w.env);
    w.usdc.mint(&someone, &(6_000 * ONE));
    w.env.cost_estimate().budget().reset_unlimited();
    let refused = w.liquidator.try_liquidate(
        &someone,
        &w.pool.address,
        &w.borrower,
        &100,
        &w.vault.address,
        &(6_000 * ONE),
        &0,
    );
    assert_eq!(refused, Err(Ok(LiquidatorError::PositionLeftOpen)));
    assert_eq!(w.balance(&someone), 6_000 * ONE);
}

/// Blend refuses a price older than a day. A fund that publishes Friday's NAV as Friday's price
/// leaves the pool unable to open a liquidation on Sunday; a NAV with its yield and an expiry does not.
#[test]
fn a_friday_price_leaves_the_pool_blind_on_sunday() {
    let w = Weekend::friday();
    let friday = w.env.ledger().timestamp();
    let fund = Asset::Stellar(w.rwa.address.clone());
    w.pass(2 * DAY);
    w.feed.set_price(&w.operator, &fund, &NAV, &friday);
    let refused = w.pool.try_new_auction(
        &0,
        &w.borrower,
        &vec![&w.env, w.usdc.address.clone()],
        &vec![&w.env, w.rwa.address.clone()],
        &50,
    );
    let invalid_price = soroban_sdk::Error::from_contract_error(1210);
    assert_eq!(refused.unwrap_err().unwrap(), invalid_price);

    attest(&w.feed, &w.operator, &w.usdc.address, &w.rwa.address);
    w.open_auction();
}
