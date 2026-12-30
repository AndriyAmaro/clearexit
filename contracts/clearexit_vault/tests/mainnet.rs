//! The contracts deployed on Testnet, byte for byte, running on Stellar mainnet's ledger.
//!
//! The assets are Circle's USDC and twenty tokenized funds, from BENJI to SAFO, SWEEP and JQQQ,
//! with the flags their issuers set and the contracts they wrote. The prices come from RedStone,
//! Reflector and XOXNO, operators who have nothing to do with us or with each other. `mainnet.txt` holds the entries; `node tools/fork_mainnet.mjs`
//! copies them again from the ledger of the moment.
//!
//! It is a copy: nothing here was sent to mainnet, and none of these companies takes part. In the
//! copy the tests sign for the issuers, which is how they mint, claw back and freeze.

#![allow(clippy::too_many_arguments)] // the liquidator's own signature

use clearexit_oracle_guard::{Asset, OracleError, OracleGuardContractClient};
use clearexit_price_feed::{Asset as FeedAsset, PriceFeedContractClient};
use clearexit_vault::{ClearExitVaultContractClient, SafePrice, VaultError};
use soroban_sdk::{
    contract, contractclient, contractimpl, contracttype,
    testutils::{
        Address as _, HostError, Ledger as _, LedgerInfo, SnapshotSource, SnapshotSourceInput,
    },
    token::{StellarAssetClient, TokenClient},
    vec,
    xdr::{LedgerEntry, LedgerKey, Limits, ReadXdr},
    Address, Bytes, BytesN, Env, IntoVal, Map, String, Symbol, Val, Vec,
};
use std::{collections::BTreeMap, rc::Rc};

const LEDGER: &str = include_str!("mainnet.txt");
const DEPLOYMENT: &str = concat!(
    include_str!("../../../deployment/testnet.json"),
    include_str!("../../../deployment/blend.json"),
    include_str!("../../../deployment/repo.json")
);
const ONE: i128 = 10_000_000;
const DAY: u64 = 86_400;

type Entry = (Rc<LedgerEntry>, Option<u32>);
struct Mainnet(BTreeMap<LedgerKey, Entry>);

impl SnapshotSource for Mainnet {
    fn get(&self, key: &Rc<LedgerKey>) -> Result<Option<Entry>, HostError> {
        Ok(self.0.get(key.as_ref()).cloned())
    }
}

fn records(kind: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    LEDGER.lines().filter_map(move |line| {
        let mut words = line.split(' ');
        (words.next() == Some(kind)).then(|| (words.next().unwrap(), words.next().unwrap()))
    })
}

fn record(kind: &'static str, name: &str) -> &'static str {
    records(kind).find(|(n, _)| *n == name).unwrap().1
}

fn unhex(s: &str) -> std::vec::Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn mainnet() -> Env {
    let entries = records("entry").map(|(live_until, xdr)| {
        let entry = LedgerEntry::from_xdr(unhex(xdr), Limits::none()).unwrap();
        let live_until = live_until.parse().ok().filter(|l| *l > 0);
        (entry.to_key(), (Rc::new(entry), live_until))
    });
    let (sequence, timestamp) = records("ledger").next().unwrap();
    let other = Env::default();
    let passphrase = b"Public Global Stellar Network ; September 2015";
    let env = Env::from_ledger_snapshot(SnapshotSourceInput {
        source: Rc::new(Mainnet(entries.collect())),
        ledger_info: Some(LedgerInfo {
            protocol_version: 30,
            sequence_number: sequence.parse().unwrap(),
            timestamp: timestamp.parse().unwrap(),
            network_id: other
                .crypto()
                .sha256(&Bytes::from_slice(&other, passphrase))
                .to_array(),
            base_reserve: 5_000_000,
            min_temp_entry_ttl: 17_280,
            min_persistent_entry_ttl: 2_073_600,
            max_entry_ttl: 3_110_400,
        }),
        snapshot: None,
    });
    env.mock_all_auths();
    env
}

fn at(env: &Env, name: &str) -> Address {
    Address::from_string(&String::from_str(env, record("address", name)))
}

/// The bytes Testnet runs, refused unless their hash is one of those in deployment/.
fn deployed(env: &Env, name: &str) -> std::vec::Vec<u8> {
    let wasm = unhex(record("wasm", name));
    let hash = env
        .crypto()
        .sha256(&Bytes::from_slice(env, &wasm))
        .to_array();
    let hash: std::string::String = hash.iter().map(|b| format!("{b:02x}")).collect();
    assert!(
        DEPLOYMENT.contains(&hash),
        "{name} is not what Testnet runs"
    );
    wasm
}

struct Pool {
    guard: OracleGuardContractClient<'static>,
    vault: ClearExitVaultContractClient<'static>,
    usdc: StellarAssetClient<'static>,
    rwa: StellarAssetClient<'static>,
    lp: Address,
    shares: i128,
}

/// A guard and a vault for `asset`, and an LP with 10,000 USDC in it.
fn open_pool(env: &Env, asset: &str, feeds: &[Address]) -> Pool {
    let admin = Address::generate(env);
    let rwa = at(env, asset);
    let guard = env.register(
        deployed(env, "oracle_guard").as_slice(),
        (
            &admin,
            Asset::Stellar(rwa.clone()),
            Vec::from_slice(env, feeds),
            feeds.len() as u32, // every feed must answer
            DAY,
            200_u32,
            50_u32,
        ),
    );
    open_vault(env, rwa, guard)
}

fn open_vault(env: &Env, rwa: Address, guard: Address) -> Pool {
    let admin = Address::generate(env);
    let vault = env.register(
        deployed(env, "vault").as_slice(),
        (
            &admin,
            &rwa,
            at(env, "USDC"),
            &guard,
            25_u32,
            500_u32,
            1_000_u32,
            DAY,
        ),
    );
    let vault = ClearExitVaultContractClient::new(env, &vault);
    let usdc = StellarAssetClient::new(env, &at(env, "USDC"));
    let lp = Address::generate(env);
    usdc.mint(&lp, &(10_000 * ONE));
    let shares = vault.deposit_usdc(&lp, &(10_000 * ONE));
    Pool {
        guard: OracleGuardContractClient::new(env, &guard),
        vault,
        usdc,
        rwa: StellarAssetClient::new(env, &rwa),
        lp,
        shares,
    }
}

fn ustry_pool(env: &Env) -> Pool {
    open_pool(env, "USTRY", &[at(env, "redstone"), at(env, "reflector")])
}

fn balance(env: &Env, token: &Address, who: &Address) -> i128 {
    TokenClient::new(env, token).balance(who)
}

#[test]
fn ustry_redeems_into_usdc_at_the_price_two_unrelated_oracles_agree_on() {
    let env = mainnet();
    let p = ustry_pool(&env);
    let price = p.guard.get_safe_price();
    assert_eq!((price.fresh_feeds, price.total_feeds), (2, 2));
    assert!(
        price.min_price < price.max_price,
        "two sources, not one twice"
    );
    assert!((ONE..2 * ONE).contains(&price.median_price));

    let holder = Address::generate(&env);
    p.rwa.mint(&holder, &(100 * ONE));
    let paid = p.vault.redeem(&holder, &(100 * ONE), &0);

    let gross = 100 * price.median_price;
    assert_eq!(paid, gross - (gross * 25 + 9_999) / 10_000);
    assert_eq!(balance(&env, &p.usdc.address, &holder), paid);
    assert_eq!(balance(&env, &p.rwa.address, &p.vault.address), 100 * ONE);

    // Half of the fee waited for whoever brings the dollars back.
    let desk = Address::generate(&env);
    p.usdc.mint(&desk, &gross);
    p.rwa.set_authorized(&desk, &true);
    let reward = p.vault.get_state().desk_pot;
    assert_eq!(reward, (gross - paid) / 2);
    let cost = p.vault.settle_rwa(&desk, &(100 * ONE), &gross);
    assert!((gross - cost - reward).abs() <= 1);
    assert_eq!(balance(&env, &p.rwa.address, &desk), 100 * ONE);
    assert!(p.vault.check_invariants().all_hold);
    println!(
        "ledger {}: USTRY at {} to {}, 100 redeemed for {paid} units of USDC",
        env.ledger().sequence(),
        price.min_price,
        price.max_price
    );
}

#[test]
fn ustry_clawed_back_and_frozen_by_its_issuer_does_not_trap_the_lp() {
    let env = mainnet();
    let p = ustry_pool(&env);
    let holder = Address::generate(&env);
    p.rwa.mint(&holder, &(1_000 * ONE));
    let paid = p.vault.redeem(&holder, &(1_000 * ONE), &0);

    // USTRY carries both flags on mainnet: the issuer can do this to any vault that holds it.
    p.rwa.clawback(&p.vault.address, &(400 * ONE));
    p.rwa.set_authorized(&p.vault.address, &false);

    let loss = p.vault.reconcile_clawback();
    assert_eq!(
        (loss.rwa_shortfall, loss.quarantined_now),
        (400 * ONE, true)
    );
    let (usdc_out, rwa_out) = p.vault.withdraw_pro_rata(&p.lp, &p.shares);
    assert_eq!((usdc_out, rwa_out), (10_000 * ONE - paid, 0)); // the desks' pot included
    assert_eq!(p.vault.claim_of(&p.lp), 600 * ONE);

    p.rwa.set_authorized(&p.vault.address, &true);
    assert_eq!(p.vault.claim_rwa(&p.lp, &holder), 600 * ONE);
}

#[test]
fn when_the_oracles_go_quiet_redemptions_stop_and_the_lp_still_leaves() {
    let env = mainnet();
    let p = ustry_pool(&env);
    let holder = Address::generate(&env);
    p.rwa.mint(&holder, &(100 * ONE));
    env.ledger().with_mut(|l| l.timestamp += 2 * DAY);

    assert_eq!(
        p.guard.try_get_safe_price(),
        Err(Ok(OracleError::StaleOrInsufficientFeeds))
    );
    assert_eq!(
        p.vault.try_redeem(&holder, &(100 * ONE), &0),
        Err(Ok(VaultError::OracleUnavailable))
    );
    assert_eq!(p.vault.withdraw_usdc(&p.lp, &p.shares), 10_000 * ONE);
}

/// How Reflector keeps its latest prices: one list for each round, newest first.
#[contracttype]
struct Round {
    mask: Bytes,
    prices: Vec<i128>,
}

/// Writes a USTRY price over the latest round in Reflector's own storage. Its own code reads it.
fn reflector_publishes(env: &Env, price: i128) {
    let id = at(env, "reflector");
    let reflector = PriceFeedContractClient::new(env, &id);
    let ustry = FeedAsset::Stellar(at(env, "USTRY"));
    let before = reflector.lastprice(&ustry).unwrap().price;
    env.as_contract(&id, || {
        let key = String::from_str(env, "cache");
        let mut rounds: Vec<(u64, Round)> = env.storage().instance().get(&key).unwrap();
        let (at, mut round) = rounds.get(0).unwrap();
        let ours = round.prices.first_index_of(before).unwrap();
        round.prices.set(ours, price);
        rounds.set(0, (at, round));
        env.storage().instance().set(&key, &rounds);
    });
    assert_eq!(reflector.lastprice(&ustry).unwrap().price, price);
}

/// A guard that does what the pool of February did: hands on the last price, whatever it is.
#[contract]
struct Believer;

#[contractimpl]
impl Believer {
    pub fn check_and_get_price(env: Env) -> SafePrice {
        let reflector = PriceFeedContractClient::new(&env, &at(&env, "reflector"));
        let last = reflector.lastprice(&FeedAsset::Stellar(at(&env, "USTRY")));
        let last = last.unwrap();
        let price = last.price / 10_000_000; // 14 decimals to 7
        SafePrice {
            median_price: price,
            anchor_price: price,
            min_price: price,
            max_price: price,
            spread_bps: 0,
            fresh_feeds: 1,
            total_feeds: 1,
            timestamp: last.timestamp,
        }
    }
}

/// Sunday, 22 February 2026, 00:10:21 UTC: somebody paid $5.35 for 0.05 USTRY on the Stellar DEX,
/// a hundred times its price (operation 263454423513071617). Nobody else was trading, so that was
/// the market, and Reflector reported it. Fourteen minutes later a lending pool that believed the
/// number had lent about $10 million against USTRY. Same asset, same oracle, same number, here.
#[test]
fn the_trade_that_emptied_a_lending_pool_in_february_gets_nothing_here() {
    const PUBLISHED: i128 = 10_673_728_301_028_137; // $106.737283, with 14 decimals

    // First without our guard, to see what is at stake: 84 USTRY, worth about $91, take all the
    // cash that the 10% reserve lets go.
    let env = mainnet();
    let p = open_vault(&env, at(&env, "USTRY"), env.register(Believer, ()));
    let who = Address::generate(&env);
    p.rwa.mint(&who, &(84 * ONE));
    reflector_publishes(&env, PUBLISHED);
    let taken = p.vault.redeem(&who, &(84 * ONE), &0);
    assert!(taken > 8_900 * ONE);
    println!("a vault that believes it pays {taken} units of USDC for 84 USTRY");

    // With a second operator the two disagree. Alone, as in that pool, the daily limit is left.
    for (feeds, refusal) in [
        (
            &["redstone", "reflector"][..],
            OracleError::OracleDeviationExceeded,
        ),
        (&["reflector"][..], OracleError::PriceMovedTooFast),
    ] {
        let env = mainnet();
        let feeds: std::vec::Vec<Address> = feeds.iter().map(|name| at(&env, name)).collect();
        let p = open_pool(&env, "USTRY", &feeds);
        let who = Address::generate(&env);
        p.rwa.mint(&who, &(1_000 * ONE));
        p.usdc.mint(&who, &(1_000 * ONE));
        p.vault.redeem(&who, &(100 * ONE), &0);
        let honest = PriceFeedContractClient::new(&env, &at(&env, "reflector"))
            .lastprice(&FeedAsset::Stellar(at(&env, "USTRY")))
            .unwrap()
            .price;

        reflector_publishes(&env, PUBLISHED);
        assert_eq!(p.guard.try_get_safe_price(), Err(Ok(refusal)));
        assert_eq!(
            p.vault.try_redeem(&who, &(84 * ONE), &0),
            Err(Ok(VaultError::OracleUnavailable))
        );

        // The same trick downwards would buy the vault's USTRY for a cent on the dollar.
        reflector_publishes(&env, honest / 100);
        assert_eq!(
            p.vault.try_settle_rwa(&who, &(100 * ONE), &(2 * ONE)),
            Err(Ok(VaultError::OracleUnavailable))
        );

        // The market comes back, and so do redemptions. Nobody had to be asked.
        reflector_publishes(&env, honest);
        assert!(p.vault.redeem(&who, &(84 * ONE), &0) > 84 * ONE);
        assert!(p.vault.check_invariants().all_hold);
    }
}

#[contracttype]
struct Request {
    request_type: u32,
    address: Address,
    amount: i128,
}

/// The settings of a Blend v2 pool, as it stores them.
#[contracttype]
struct PoolConfig {
    bstop_rate: u32,
    max_positions: u32,
    min_collateral: i128,
    oracle: Address,
    status: u32,
}

#[contractclient(name = "BlendPoolClient")]
#[allow(dead_code)]
trait BlendPool {
    fn submit(
        env: Env,
        from: Address,
        spender: Address,
        to: Address,
        requests: Vec<Request>,
    ) -> Val;
    fn new_auction(
        env: Env,
        auction_type: u32,
        user: Address,
        bid: Vec<Address>,
        lot: Vec<Address>,
        percent: u32,
    ) -> Val;
}

#[contractclient(name = "LiquidatorClient")]
#[allow(dead_code)]
trait Liquidator {
    fn liquidate(
        env: Env,
        liquidator: Address,
        pool: Address,
        borrower: Address,
        percent: u32,
        vault: Address,
        cash: i128,
        min_profit: i128,
    ) -> i128;
}

/// Etherfuse's lending pool on Blend takes USTRY as collateral. Its admin froze it, so in the copy
/// the test opens it again. The rest is as mainnet has it: the pool's code, its reserves, its loans,
/// its interest and its oracle, though the oracle wants prices of the last ten minutes, and in a
/// copy nobody publishes new ones: here the last ones count for a day. The liquidator is the
/// contract that Testnet runs.
#[test]
fn a_bad_loan_in_etherfuses_own_pool_is_liquidated_through_the_vault() {
    const SUPPLY_COLLATERAL: u32 = 2;
    const BORROW: u32 = 4;
    let env = mainnet();
    env.cost_estimate().budget().reset_unlimited(); // the recorder that mocks signatures costs more
    let p = open_pool(&env, "USTRY", &[at(&env, "reflector")]);
    let (pool, usdc, ustry) = (at(&env, "blend_pool"), &p.usdc.address, &p.rwa.address);
    env.as_contract(&pool, || {
        let (store, key) = (env.storage().instance(), Symbol::new(&env, "Config"));
        let mut config: PoolConfig = store.get(&key).unwrap();
        config.status = 0;
        config.min_collateral = 0;
        store.set(&key, &config);
    });
    let blend_oracle = at(&env, "blend_oracle");
    env.as_contract(&blend_oracle, || {
        let key = Symbol::new(&env, "MaxAge");
        env.storage().instance().set(&key, &DAY);
    });
    let blend = BlendPoolClient::new(&env, &pool);
    let submit = |who: &Address, requests: &[(u32, &Address, i128)]| {
        let mut list = Vec::new(&env);
        for (request_type, address, amount) in requests {
            list.push_back(Request {
                request_type: *request_type,
                address: (*address).clone(),
                amount: *amount,
            });
        }
        blend.try_submit(who, who, who, &list).is_ok()
    };
    let lender = Address::generate(&env);
    p.usdc.mint(&lender, &(5_000 * ONE));
    assert!(submit(&lender, &[(SUPPLY_COLLATERAL, usdc, 5_000 * ONE)]));

    // Somebody borrows what the pool has left to lend, with as little USTRY as it accepts: 90% of
    // the fund against 95% of the dollar, plus the 0.001% of margin that Blend insists on.
    let oracle = PriceFeedContractClient::new(&env, &blend_oracle);
    let price = |asset: &Address| {
        oracle
            .lastprice(&FeedAsset::Stellar(asset.clone()))
            .unwrap()
            .price
    };
    let (dollar, fund) = (price(usdc), price(ustry));
    let borrower = Address::generate(&env);
    p.rwa.mint(&borrower, &(20_000 * ONE));
    let loan = (1..1_000).rev().map(|tens| tens * 10 * ONE).find(|loan| {
        let collateral = loan * dollar / fund * 1_000_011 / 855_000;
        submit(
            &borrower,
            &[
                (SUPPLY_COLLATERAL, ustry, collateral),
                (BORROW, usdc, *loan),
            ],
        )
    });
    let loan = loan.expect("the pool lends nothing");

    let pass = |secs: u64| {
        env.ledger().with_mut(|l| {
            l.timestamp += secs;
            l.sequence_number += (secs / 5) as u32;
        })
    };
    let (bid, lot) = (vec![&env, usdc.clone()], vec![&env, ustry.clone()]);
    let open_auction = || {
        blend
            .try_new_auction(&0, &borrower, &bid, &lot, &50)
            .is_ok()
    };
    assert!(!open_auction(), "the loan is good, so Blend protects it");
    let hours = (1..20).find(|_| {
        pass(3_600);
        open_auction()
    });
    let hours = hours.expect("the interest never made it a bad loan");
    pass(195 * 5);

    let someone = Address::generate(&env);
    p.usdc.mint(&someone, &loan);
    let liquidator = env.register(deployed(&env, "liquidator").as_slice(), ());
    let profit = LiquidatorClient::new(&env, &liquidator).liquidate(
        &someone,
        &pool,
        &borrower,
        &100,
        &p.vault.address,
        &loan,
        &(loan / 100),
    );
    assert_eq!(balance(&env, usdc, &someone), loan + profit);
    for token in [usdc, ustry] {
        assert_eq!(balance(&env, token, &liquidator), 0);
    }
    let sold = balance(&env, ustry, &p.vault.address);
    assert!(sold > 0 && p.vault.check_invariants().all_hold);
    println!("a loan of {loan} units of USDC went bad in {hours} hours; {sold} of USTRY sold, {profit} of profit");
}

#[test]
fn benji_needs_its_issuer_to_approve_the_vault_and_never_the_lp() {
    let env = mainnet();
    // No SEP-40 feed publishes BENJI. It keeps a $1.00 share price, so our own feed says that.
    let admin = Address::generate(&env);
    let feed = env.register(
        deployed(&env, "price_feed").as_slice(),
        (&admin, &admin, 7_u32, FeedAsset::Stellar(at(&env, "USDC"))),
    );
    let benji = FeedAsset::Stellar(at(&env, "BENJI"));
    let now = env.ledger().timestamp();
    PriceFeedContractClient::new(&env, &feed).set_price(&admin, &benji, &ONE, &now);
    let p = open_pool(&env, "BENJI", &[feed]);

    let holder = Address::generate(&env);
    assert!(!p.rwa.authorized(&holder), "BENJI admits nobody by default");
    p.rwa.set_authorized(&holder, &true);
    p.rwa.mint(&holder, &(500 * ONE));
    assert!(p.vault.try_redeem(&holder, &(500 * ONE), &0).is_err());

    p.rwa.set_authorized(&p.vault.address, &true);
    let paid = p.vault.redeem(&holder, &(500 * ONE), &0);
    assert_eq!(paid, 498_750_000 * 10); // $500 minus 0.25%

    // The LP was never approved: dollars now, BENJI as a claim, sold back to the pool or sent on.
    let (usdc_out, rwa_out) = p.vault.withdraw_pro_rata(&p.lp, &p.shares);
    assert_eq!((usdc_out, rwa_out), (10_000 * ONE - paid, 0));
    assert_eq!(p.vault.claim_rwa(&p.lp, &holder), 500 * ONE);
}

/// The words each issuer's contract uses for the same three powers: to let a holder in, to shut it
/// out and to take shares back.
#[derive(Clone, Copy, PartialEq)]
enum Rules {
    /// Stellar's own asset contract.
    Classic,
    /// Spiko: roles kept in a contract of their own.
    Spiko,
    /// Centrifuge: the fund itself, for approved holders only.
    Allowlist,
    /// Centrifuge: the wrapped fund, for everybody who is not blocked. It has no clawback.
    Blocklist,
    /// Galaxy, for State Street: every holder is a registered user.
    Sweep,
}

/// SWEEP names a role by the hash of its name.
fn sweep_role(env: &Env) -> BytesN<32> {
    let name = Bytes::from_slice(env, b"Investor");
    env.crypto().sha256(&name).to_bytes()
}

/// A fund on mainnet and the hand of its issuer.
struct Fund<'a> {
    env: &'a Env,
    id: Address,
    rules: Rules,
    issuer: Address,
}

impl<'a> Fund<'a> {
    fn new(env: &'a Env, code: &str, rules: Rules) -> Self {
        let id = at(env, code);
        let issuer = match rules {
            Rules::Sweep => at(env, "sweep_admin"),
            _ => Address::generate(env),
        };
        let fund = Fund {
            env,
            id,
            rules,
            issuer,
        };
        let me = &fund.issuer;
        match rules {
            Rules::Classic => {}
            Rules::Spiko => {
                for role in ["MINTER", "BURNER"] {
                    fund.spiko("grant_role", me, role);
                }
            }
            Rules::Allowlist | Rules::Blocklist => {
                let admin: Address = fund.call("get_admin", ());
                for role in ["minter", "manager"] {
                    let role = Symbol::new(env, role);
                    if rules == Rules::Allowlist {
                        fund.call::<Val>("grant_role", (me, role, &admin));
                    } else {
                        fund.call::<Val>("grant_role", (&admin, me, role));
                    }
                }
            }
            Rules::Sweep => {
                let actions = vec![env, 0_u32, 1, 2, 3]; // subscribe, transfer, redeem
                let role = sweep_role(env);
                let name = String::from_str(env, "Investor");
                fund.call::<Val>("create_role", (me, role, name, actions));
            }
        }
        fund
    }

    fn call<T: soroban_sdk::TryFromVal<Env, Val>>(
        &self,
        name: &str,
        args: impl IntoVal<Env, Vec<Val>>,
    ) -> T {
        let name = Symbol::new(self.env, name);
        self.env
            .invoke_contract(&self.id, &name, args.into_val(self.env))
    }

    fn spiko(&self, name: &str, who: &Address, role: &str) {
        let roles = at(self.env, "spiko_roles");
        let role = Symbol::new(self.env, role);
        let admin: Address =
            self.env
                .invoke_contract(&roles, &Symbol::new(self.env, "get_admin"), vec![self.env]);
        let args = (admin, who, role).into_val(self.env);
        self.env
            .invoke_contract::<Val>(&roles, &Symbol::new(self.env, name), args);
    }

    fn admit(&self, who: &Address, yes: bool) {
        match self.rules {
            Rules::Classic => StellarAssetClient::new(self.env, &self.id).set_authorized(who, &yes),
            Rules::Spiko => {
                let name = if yes { "grant_role" } else { "revoke_role" };
                self.spiko(name, who, "WLISTED");
            }
            Rules::Allowlist => {
                let name = if yes { "allow_user" } else { "disallow_user" };
                self.call(name, (who, &self.issuer))
            }
            Rules::Blocklist => {
                let name = if yes { "unblock_user" } else { "block_user" };
                self.call(name, (who, &self.issuer))
            }
            Rules::Sweep if self.call("user_exists", (who,)) => {
                let name = if yes { "thaw_user" } else { "freeze_user" };
                self.call(name, (&self.issuer, who))
            }
            Rules::Sweep => {
                let word = |w| vec![self.env, Symbol::new(self.env, w)];
                let role = sweep_role(self.env);
                let kind = (word("Corporation"), word("International"));
                self.call::<Val>("create_user", (&self.issuer, who, role, kind.0, kind.1));
                self.call("whitelist_add", (&self.issuer, who, None::<BytesN<32>>))
            }
        }
    }

    fn mint(&self, to: &Address, amount: i128) {
        match self.rules {
            Rules::Classic => StellarAssetClient::new(self.env, &self.id).mint(to, &amount),
            Rules::Blocklist => self.call("mint_from", (to, amount, &self.issuer)),
            Rules::Sweep => self.call("mint", (&self.issuer, to, amount)),
            _ => self.call("mint", (to, amount, &self.issuer)),
        }
    }

    fn nav(&self) -> i128 {
        if self.rules != Rules::Sweep {
            return ONE;
        }
        let nav: Map<Symbol, i128> = self.call("get_current_nav", ());
        nav.get_unchecked(Symbol::new(self.env, "for_redemption")) / 10 // 8 decimals to 7
    }

    /// Takes shares back from any holder, if this issuer can.
    fn claw_back(&self, from: &Address, amount: i128) -> i128 {
        match self.rules {
            Rules::Classic => StellarAssetClient::new(self.env, &self.id).clawback(from, &amount),
            Rules::Spiko => self.call("burn", (from, amount, &self.issuer)),
            Rules::Allowlist => self.call("force_burn", (from, amount, &self.issuer)),
            Rules::Sweep => self.call("clawback", (&self.issuer, from, amount)),
            Rules::Blocklist => return 0,
        }
        amount
    }
}

/// A pool for a fund. Without a public price feed, the price is the NAV that SWEEP keeps in its
/// contract, or a dollar.
fn pool_for(fund: &Fund, code: &str, feeds: &[&str]) -> Pool {
    let env = fund.env;
    env.cost_estimate().budget().reset_unlimited();
    let feeds: std::vec::Vec<Address> = if feeds.is_empty() {
        let admin = Address::generate(env);
        let base = FeedAsset::Other(Symbol::new(env, "USD"));
        let feed = env.register(
            deployed(env, "price_feed").as_slice(),
            (&admin, &admin, 7_u32, base),
        );
        let asset = FeedAsset::Stellar(fund.id.clone());
        let now = env.ledger().timestamp();
        PriceFeedContractClient::new(env, &feed).set_price(&admin, &asset, &fund.nav(), &now);
        [feed].into()
    } else {
        feeds.iter().map(|name| at(env, name)).collect()
    };
    open_pool(env, code, &feeds)
}

/// Every step a fund share can go through, with the issuer's own contract and its own rules.
/// Returns what the page shows about the fund.
fn the_whole_life_of(code: &str, rules: Rules, feeds: &[&str]) -> std::string::String {
    let sources = match rules {
        Rules::Sweep => std::vec!["its own contract"],
        _ => feeds.to_vec(),
    };
    let env = mainnet();
    let fund = Fund::new(&env, code, rules);
    let p = pool_for(&fund, code, feeds);
    let (vault, token) = (&p.vault.address, TokenClient::new(&env, &fund.id));
    let share = 10_i128.pow(token.decimals());

    // A holder that the issuer knows sells 500 shares to a vault that it approved.
    let holder = Address::generate(&env);
    fund.admit(&holder, true);
    fund.mint(&holder, 500 * share);
    let open = p.vault.try_redeem(&holder, &(500 * share), &0).is_ok();
    if !open {
        fund.admit(vault, true);
        p.vault.redeem(&holder, &(500 * share), &0);
    }
    let paid = balance(&env, &p.usdc.address, &holder);
    let price = p.guard.get_safe_price().median_price;
    let gross = 500 * price;
    assert_eq!(paid, gross - (gross * 25 + 9_999) / 10_000, "{code}");

    // The issuer uses every power it has against the vault.
    let taken = fund.claw_back(vault, 200 * share);
    fund.admit(vault, false);
    let loss = p.vault.reconcile_clawback();
    assert_eq!(
        (loss.rwa_shortfall, loss.quarantined_now),
        (taken, taken > 0)
    );

    // The LP leaves in the same minute, with all the cash and a claim on what is left.
    let (cash, shares) = p.vault.withdraw_pro_rata(&p.lp, &p.shares);
    assert_eq!((cash, shares), (10_000 * ONE - paid, 0), "{code}");
    assert_eq!(p.vault.claim_of(&p.lp), 500 * share - taken);
    fund.admit(vault, true);
    p.vault.claim_rwa(&p.lp, &holder);
    assert_eq!(token.balance(&holder), 500 * share - taken);
    let issued: i128 = record("supply", code).parse().unwrap();
    format!(
        "  {{ \"code\": \"{code}\", \"contract\": \"{}\", \"decimals\": {}, \"shares\": {}, \"price\": {}, \"priced_by\": {sources:?}, \"asks_approval\": {}, \"claws_back\": {} }}",
        record("address", code),
        token.decimals(),
        issued / share,
        price as f64 / ONE as f64,
        !open,
        taken > 0
    )
}

#[contracttype]
#[derive(Clone)]
struct Terms {
    collateral: i128,
    cash: i128,
    repurchase: i128,
    term: u64,
}

#[contractclient(name = "RepoClient")]
#[allow(dead_code)]
trait Repo {
    fn offer(env: Env, terms: Terms);
    fn lend(env: Env, lender: Address, terms: Terms) -> u64;
    fn roll(env: Env, repurchase: i128, term: u64) -> u64;
    fn repay(env: Env) -> i128;
    fn settle(env: Env, rwa_amount: i128, min_usdc_out: i128) -> i128;
}

/// Cash for an hour against 500 shares, from a lender the issuer never heard of. The first deal is
/// rolled and repaid. In the second the borrower is gone, and frozen on top of it.
fn a_repo_on(code: &str, rules: Rules, feeds: &[&str]) {
    const HOUR: u64 = 3_600;
    let env = mainnet();
    let fund = Fund::new(&env, code, rules);
    let p = pool_for(&fund, code, feeds);
    let token = TokenClient::new(&env, &fund.id);
    let (borrower, lender) = (Address::generate(&env), Address::generate(&env));
    let repo = env.register(
        deployed(&env, "repo").as_slice(),
        (&borrower, &p.vault.address),
    );
    for holder in [&p.vault.address, &repo, &borrower] {
        fund.admit(holder, true);
    }
    let shares = 500 * 10_i128.pow(token.decimals());
    fund.mint(&borrower, shares);
    let cash = 490 * p.guard.get_safe_price().median_price; // 98% of what the shares are worth
    let terms = Terms {
        collateral: shares,
        cash,
        repurchase: cash + cash / 200_000,
        term: HOUR,
    };
    p.usdc.mint(&lender, &cash);
    p.usdc.mint(&borrower, &(cash / 100));

    let repo = RepoClient::new(&env, &repo);
    repo.offer(&terms);
    repo.lend(&lender, &terms);
    let rolled = cash + cash / 100_000;
    repo.roll(&rolled, &HOUR);
    assert_eq!(repo.repay(), shares, "{code}");
    assert_eq!(balance(&env, &p.usdc.address, &lender), rolled);

    repo.offer(&terms);
    repo.lend(&lender, &terms);
    fund.admit(&borrower, false);
    assert!(repo.try_settle(&shares, &0).is_err(), "not due yet");
    env.ledger().with_mut(|l| l.timestamp += HOUR);
    assert_eq!(repo.settle(&shares, &0), terms.repurchase, "{code}");
    assert_eq!(
        balance(&env, &p.usdc.address, &lender),
        rolled - cash + terms.repurchase
    );
    assert_eq!(token.balance(&repo.address), 0);
    assert!(p.vault.check_invariants().all_hold);
}

type Listed = (&'static str, Rules, &'static [&'static str]);

/// Twenty tokenized funds of mainnet, and who publishes a price for each.
fn funds() -> [Listed; 20] {
    use Rules::*;
    [
        ("USTRY", Classic, &["redstone", "reflector"]),
        ("CETES", Classic, &["redstone", "reflector"]),
        ("TESOURO", Classic, &["redstone", "reflector"]),
        ("EUROB", Classic, &["redstone"]),
        ("GILTS", Classic, &["redstone"]),
        ("KTB", Classic, &["redstone"]),
        ("USDY", Classic, &["redstone"]),
        ("BENJI", Classic, &[]),
        ("SAFO", Spiko, &["xoxno"]),
        ("eurSAFO", Spiko, &["xoxno"]),
        ("gbpSAFO", Spiko, &["xoxno"]),
        ("USTBL", Spiko, &["xoxno"]),
        ("EUTBL", Spiko, &["xoxno"]),
        ("UKTBL", Spiko, &["xoxno"]),
        ("SPKCC", Spiko, &["xoxno"]),
        ("eurSPKCC", Spiko, &["xoxno"]),
        ("deJTRSY", Blocklist, &["redstone"]),
        ("deJAAA", Blocklist, &["redstone"]),
        ("JQQQ", Allowlist, &[]),
        ("SWEEP", Sweep, &[]),
    ]
}

#[test]
fn a_repo_on_every_fund_pays_a_lender_no_issuer_approved() {
    for (code, rules, feeds) in funds() {
        a_repo_on(code, rules, feeds);
    }
}

/// The page draws `funds.json`. After a new copy of the ledger, WRITE_FUNDS=1 writes it again.
#[test]
fn every_kind_of_fund_on_stellar_redeems_and_never_traps_the_lp() {
    let rows = funds().map(|(code, rules, feeds)| the_whole_life_of(code, rules, feeds));
    let (ledger, time) = records("ledger").next().unwrap();
    let map = format!(
        "{{ \"ledger\": {ledger}, \"time\": {time}, \"funds\": [\n{}\n] }}\n",
        rows.join(",\n")
    );
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/funds.json");
    if std::env::var("WRITE_FUNDS").is_ok() {
        std::fs::write(file, &map).unwrap();
    }
    assert_eq!(std::fs::read_to_string(file).unwrap(), map);
}
