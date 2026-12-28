//! The contracts deployed on Testnet, byte for byte, running on Stellar mainnet's ledger.
//!
//! The assets are Circle's USDC, Etherfuse's USTRY and Franklin Templeton's BENJI, with the flags
//! their issuers set. The prices come from RedStone and Reflector, two operators who have nothing
//! to do with us or with each other. `mainnet.txt` holds the entries; `node tools/fork_mainnet.mjs`
//! copies them again from the ledger of the moment.
//!
//! It is a copy: nothing here was sent to mainnet, and none of these companies takes part. In the
//! copy the tests sign for the issuers, which is how they mint, claw back and freeze.

use clearexit_oracle_guard::{Asset, OracleError, OracleGuardContractClient};
use clearexit_price_feed::{Asset as FeedAsset, PriceFeedContractClient};
use clearexit_vault::{ClearExitVaultContractClient, VaultError};
use soroban_sdk::{
    testutils::{
        Address as _, HostError, Ledger as _, LedgerInfo, SnapshotSource, SnapshotSourceInput,
    },
    token::{StellarAssetClient, TokenClient},
    xdr::{LedgerEntry, LedgerKey, Limits, ReadXdr},
    Address, Bytes, Env, String, Vec,
};
use std::{collections::BTreeMap, rc::Rc};

const LEDGER: &str = include_str!("mainnet.txt");
const DEPLOYMENT: &str = include_str!("../../../deployment/testnet.json");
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

/// The bytes Testnet runs, refused unless their hash is the one in deployment/testnet.json.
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
