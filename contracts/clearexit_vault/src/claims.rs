//! LP exits when the RWA cannot be delivered, and pricing while the fund is closed.

use super::test::{deploy_vault, Harness, Lcg, ONE, PRICE_100};
use super::*;
use clearexit_oracle_guard::OracleError;
use clearexit_price_feed::Asset as FeedAsset;
use soroban_sdk::{testutils::Address as _, Address, Env};

const DAY: u64 = 86_400;

/// Two LPs with 10,000 tUSDC each and 50 tTBILL redeemed into the pool: 15,007.5 tUSDC left,
/// and 7.5 in the desks' pot.
fn two_lps(env: &Env) -> (Harness<'_>, Address, Address) {
    let h = Harness::setup(env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    let (lp1, lp2, holder) = (
        Address::generate(env),
        Address::generate(env),
        Address::generate(env),
    );
    for lp in [&lp1, &lp2] {
        h.mint_usdc(lp, 10_000 * ONE);
        h.vault().deposit_usdc(lp, &(10_000 * ONE));
    }
    h.allowlist_and_mint_rwa(&holder, 50 * ONE);
    h.vault().redeem(&holder, &(50 * ONE), &0);
    (h, lp1, lp2)
}

#[test]
fn a_claim_sells_for_usdc_at_the_guarded_price_minus_the_pool_fee() {
    let env = Env::default();
    let (h, _, lp2) = two_lps(&env);
    let usdc = h.vault().withdraw_usdc(&lp2, &(10_000 * ONE));
    assert_eq!(usdc, 75_037_500_000);
    assert_eq!(h.vault().claim_of(&lp2), 25 * ONE);

    let sold = h.vault().redeem_claim(&lp2, &0);
    assert_eq!(sold, 24_925_000_000); // 25 x $100 - 0.30%
    assert_eq!(h.vault().claim_of(&lp2), 0);
    assert_eq!(
        h.vault().try_redeem_claim(&lp2, &0),
        Err(Ok(VaultError::NoClaim))
    );
    let st = h.vault().get_state();
    assert_eq!((st.booked_rwa, st.escrow_rwa), (50 * ONE, 0));
    assert!(h.vault().check_invariants().all_hold);
}

#[test]
fn a_claim_can_be_delivered_to_an_allowlisted_custodian() {
    let env = Env::default();
    let (h, _, lp2) = two_lps(&env);
    h.vault().withdraw_usdc(&lp2, &(10_000 * ONE));

    let custodian = Address::generate(&env);
    assert!(h.vault().try_claim_rwa(&lp2, &custodian).is_err());
    assert_eq!(h.vault().claim_of(&lp2), 25 * ONE); // a refused delivery costs nothing

    h.rwa().set_allowlisted(&custodian, &true);
    assert_eq!(h.vault().claim_rwa(&lp2, &custodian), 25 * ONE);
    assert_eq!(h.rwa().balance(&custodian), 25 * ONE);
}

#[test]
fn claims_are_collectable_while_quarantined_but_sold_only_when_redemptions_are_open() {
    let env = Env::default();
    let (h, lp1, _) = two_lps(&env);
    h.rwa().set_allowlisted(&lp1, &true);
    h.rwa().set_frozen(&h.vault_addr, &true);
    h.vault().withdraw_pro_rata(&lp1, &(10_000 * ONE));
    h.rwa().set_frozen(&h.vault_addr, &false);

    h.rwa().clawback(&h.vault_addr, &(10 * ONE));
    assert!(h.vault().reconcile_clawback().quarantined_now);
    assert_eq!(
        h.vault().try_redeem_claim(&lp1, &0),
        Err(Ok(VaultError::VaultQuarantined))
    );
    assert_eq!(h.vault().claim_rwa(&lp1, &lp1), 20 * ONE);
}

#[test]
fn a_clawback_takes_the_same_fraction_from_the_pool_and_from_claims() {
    let env = Env::default();
    let (h, _, lp2) = two_lps(&env);
    h.vault().withdraw_usdc(&lp2, &(10_000 * ONE));
    h.rwa().clawback(&h.vault_addr, &(10 * ONE)); // 20% of 25 pooled + 25 escrowed

    assert_eq!(h.vault().claim_of(&lp2), 20 * ONE); // the view already knows
    let summary = h.vault().get_clawback_summary();
    assert_eq!(summary.unreconciled_rwa_shortfall, 10 * ONE);
    assert!(!h.vault().check_invariants().rwa_solvent);
    assert!(!h.vault().preview_redeem(&ONE).executable);

    h.vault().reconcile_clawback();
    let st = h.vault().get_state();
    assert_eq!((st.booked_rwa, st.escrow_rwa), (20 * ONE, 20 * ONE));
    assert_eq!(h.vault().claim_of(&lp2), 20 * ONE);
}

#[test]
fn a_claim_wiped_by_the_issuer_does_not_dilute_later_claims() {
    let env = Env::default();
    let (h, lp1, lp2) = two_lps(&env);
    h.vault().withdraw_usdc(&lp2, &(10_000 * ONE));
    h.rwa().clawback(&h.vault_addr, &(50 * ONE));
    h.vault().clear_quarantine();
    assert_eq!(h.vault().claim_of(&lp2), 0);

    let holder = Address::generate(&env);
    h.allowlist_and_mint_rwa(&holder, 10 * ONE);
    h.vault().redeem(&holder, &(10 * ONE), &0);
    h.vault().withdraw_usdc(&lp1, &(10_000 * ONE));
    assert_eq!(h.vault().claim_of(&lp1), 10 * ONE);
    assert_eq!(
        h.vault().try_claim_rwa(&lp2, &lp2),
        Err(Ok(VaultError::NoClaim))
    );
    assert!(h.vault().check_invariants().all_hold);
}

#[test]
fn selling_a_claim_respects_slippage_and_the_reserve_floor() {
    let env = Env::default();
    let (h, _, lp2) = two_lps(&env);
    h.vault().withdraw_usdc(&lp2, &(10_000 * ONE));
    assert_eq!(
        h.vault().try_redeem_claim(&lp2, &(2_500 * ONE)),
        Err(Ok(VaultError::SlippageExceeded))
    );
    h.vault().propose_params(&30, &500, &5_000);
    h.advance(3_601);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    h.vault().execute_params();
    assert_eq!(
        h.vault().try_redeem_claim(&lp2, &0),
        Ok(Ok(24_925_000_000)) // 7,503.75 - 5,001.875 floor leaves 2,501.875
    );
    // 5,007.5 left against a floor of half of 10,007.5: 3.75 can still leave, not a cent more.
    assert_eq!(h.vault().preview_redeem(&ONE).available_usdc, 37_500_000);
    assert!(!h.vault().preview_redeem(&ONE).executable);
}

// --- Pricing while the fund is closed ---

pub fn attest_all(h: &Harness, nav7: i128, yield_bps: u32, valid_until: u64) {
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());
    for (feed, scale) in [(h.feed1(), 1), (h.feed2(), 10), (h.feed3(), 10_000_000)] {
        feed.attest_nav(
            &h.updater,
            &asset,
            &(nav7 * scale),
            &yield_bps,
            &valid_until,
        );
    }
}

#[test]
fn a_friday_nav_prices_a_sunday_exit_and_stops_when_the_attestation_ends() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let (lp, holder) = (Address::generate(&env), Address::generate(&env));
    h.mint_usdc(&lp, 100_000 * ONE);
    h.vault().deposit_usdc(&lp, &(100_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 100 * ONE);

    // A plain Friday price is 48 hours stale on Sunday: no exit when it is needed most.
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    h.advance(2 * DAY);
    assert!(h.vault().try_redeem(&holder, &(10 * ONE), &0).is_err());

    // The same NAV as an attestation: 4.38% a year, good for four days.
    attest_all(&h, PRICE_100, 438, env.ledger().timestamp() + 4 * DAY);
    h.advance(2 * DAY);
    let price = h.guard().get_safe_price();
    assert_eq!(price.median_price, 1_000_240_000); // $100 x 4.38% x 2/365
    assert_eq!(price.fresh_feeds, 3);
    assert!(h.vault().try_redeem(&holder, &(10 * ONE), &0).is_ok());

    // After it ends the price stops moving and ages out like any other.
    h.advance(2 * DAY + 301);
    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::StaleOrInsufficientFeeds))
    );
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());
    assert_eq!(h.feed1().lastprice(&asset).unwrap().price, 1_000_480_000);
}

// --- Fuzz: issuer hostility and LP exits, mixed ---

#[test]
fn invariant_4_every_unit_has_an_owner_under_freezes_clawbacks_and_claims() {
    for seed in 0..12u64 {
        let env = Env::default();
        let h = Harness::setup(&env);
        h.set_all_prices(PRICE_100, env.ledger().timestamp());
        let mut rng = Lcg(0xE5C0_0000 + seed);
        let lps = [
            Address::generate(&env),
            Address::generate(&env),
            Address::generate(&env),
        ];
        let holder = Address::generate(&env);
        for lp in &lps {
            h.mint_usdc(lp, 20_000 * ONE);
        }
        h.rwa().set_allowlisted(&lps[0], &true); // only one LP may hold the RWA
        h.allowlist_and_mint_rwa(&holder, 1_000 * ONE);
        let mut rwa_left = 1_000 * ONE;

        for step in 0..60 {
            let lp = &lps[(rng.next() % 3) as usize];
            match rng.next() % 8 {
                0 | 1 => {
                    let amt = rng.range(ONE, 4_000 * ONE);
                    let _ = h.vault().try_deposit_usdc(lp, &amt);
                }
                2 | 3 => {
                    let amt = rng.range(1, 40 * ONE);
                    let _ = h.vault().try_redeem(&holder, &amt, &0);
                }
                4 => {
                    let held = h.vault().shares_of(lp);
                    if held > 0 {
                        h.vault().withdraw_pro_rata(lp, &rng.range(1, held));
                    }
                }
                5 => {
                    let _ = h.vault().try_redeem_claim(lp, &0);
                    let _ = h.vault().try_claim_rwa(lp, &lps[0]);
                }
                6 => {
                    let frozen = rng.next().is_multiple_of(2);
                    h.rwa().set_frozen(&h.vault_addr, &frozen);
                }
                _ => {
                    let held = h.rwa().balance(&h.vault_addr);
                    if held > 0 {
                        let cut = rng.range(1, held);
                        h.rwa().clawback(&h.vault_addr, &cut);
                        rwa_left -= cut;
                        h.vault().clear_quarantine();
                    }
                }
            }
            let owed: i128 = lps.iter().map(|lp| h.vault().claim_of(lp)).sum();
            let st = h.vault().get_state();
            assert!(
                owed <= st.escrow_rwa,
                "seed {seed} step {step}: overpromised"
            );
            assert!(st.escrow_rwa - owed <= 3, "seed {seed} step {step}: lost");
            assert!(
                h.vault().check_invariants().all_hold,
                "seed {seed} step {step}"
            );
        }

        // Everybody leaves, with the vault frozen: no exit may fail and nothing may be left over.
        h.rwa().set_frozen(&h.vault_addr, &true);
        for lp in &lps {
            let held = h.vault().shares_of(lp);
            if held > 0 {
                h.vault().withdraw_pro_rata(lp, &held);
            }
        }
        h.rwa().set_frozen(&h.vault_addr, &false);
        for lp in &lps {
            if h.vault().claim_of(lp) > 0 {
                h.vault().claim_rwa(lp, &lps[0]);
            }
        }
        let usdc: i128 = lps.iter().map(|lp| h.usdc().balance(lp)).sum();
        assert_eq!(usdc + h.usdc().balance(&holder), 60_000 * ONE);
        assert_eq!(h.usdc().balance(&h.vault_addr), 0);
        let dust = h.rwa().balance(&h.vault_addr);
        assert!(dust <= 3, "seed {seed}: {dust} left in the vault");
        assert_eq!(
            h.rwa().balance(&lps[0]) + h.rwa().balance(&holder) + dust,
            rwa_left
        );
    }
}

#[test]
fn an_lp_idle_past_its_storage_ttl_still_owns_its_shares() {
    use soroban_sdk::testutils::Ledger as _;
    let env = Env::default();
    let h = Harness::setup(&env);
    let lp = Address::generate(&env);
    h.mint_usdc(&lp, 10_000 * ONE);
    let shares = h.vault().deposit_usdc(&lp, &(10_000 * ONE));
    env.ledger().with_mut(|li| {
        li.sequence_number += 31 * 17_280;
        li.timestamp += 31 * 86_400;
    });
    assert_eq!(h.vault().withdraw_usdc(&lp, &shares), 10_000 * ONE);
}

/// Aquarius's pool for USDY on 30 December 2026, by its reserves, and a vault with the same cash.
#[test]
fn the_same_cash_buys_seventeen_times_more_of_a_fund_here_than_in_a_pool() {
    let env = Env::default();
    let mut h = Harness::setup(&env);
    let tokens = (&h.rwa_addr, &h.usdc_addr, &h.guard_addr);
    h.vault_addr = deploy_vault(&env, &h.admin, tokens, (25, 500, 1_000)); // as on Testnet
    h.rwa().set_allowlisted(&h.vault_addr, &true);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    let (lp, holder) = (Address::generate(&env), Address::generate(&env));
    let cash = 1_024_229 * ONE;
    h.mint_usdc(&lp, cash);
    h.vault().deposit_usdc(&lp, &cash);
    h.allowlist_and_mint_rwa(&holder, 20_000 * ONE);

    // Dollars of the fund a pool takes before the seller has lost 5%, its fee of 0.1% included.
    // Its reserves are worth the same on both sides: x in brings cash * x / (cash + x) out.
    let pool_pays = |sold: i128| cash * (sold * 999 / 1_000) / (cash + sold * 999 / 1_000);
    let mut in_pool = 0;
    while pool_pays(in_pool + ONE) * 100 >= (in_pool + ONE) * 95 {
        in_pool += ONE;
    }
    assert_eq!(in_pool / ONE, 52_881);

    // The vault stops at its reserve of cash, and the seller has lost the fee and nothing else.
    let shares = h.vault().preview_redeem(&ONE).available_usdc * ONE / PRICE_100;
    let paid = h.vault().redeem(&holder, &shares, &0);
    let in_vault = shares * PRICE_100 / ONE;
    assert_eq!(paid * 10_000 / in_vault, 9_975); // 0.25%
    assert_eq!(in_vault / ONE, 921_806);
    assert_eq!(in_vault / in_pool, 17);
}
