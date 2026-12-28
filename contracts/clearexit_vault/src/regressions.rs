//! One test per defect found in the pre-submission review of 2026-12-28.
//! Every test here failed on the first deployed version of the contracts.

use super::test::{Harness, ONE, PRICE_100};
use super::*;
use clearexit_oracle_guard::{
    Asset as GuardAsset, OracleError, OracleGuardContract, OracleGuardContractClient,
};
use soroban_sdk::{
    testutils::{Address as _, AuthorizedFunction},
    Address, Env, IntoVal, Vec,
};

/// A feed whose every call traps, like an archived, upgraded or broken provider.
mod broken_feed {
    use soroban_sdk::{contract, contractimpl, Address, Env};

    #[contract]
    pub struct BrokenFeed;

    #[contractimpl]
    impl BrokenFeed {
        pub fn lastprice(_env: Env, _asset: Address) -> i128 {
            panic!("provider down")
        }
    }
}

fn guard_with(env: &Env, h: &Harness, feeds: Vec<Address>) -> OracleGuardContractClient<'static> {
    let guard = OracleGuardContractClient::new(env, &env.register(OracleGuardContract, ()));
    guard.initialize(
        &h.admin,
        &GuardAsset::Stellar(h.rwa_addr.clone()),
        &feeds,
        &2,
        &300,
        &100,
    );
    guard
}

#[test]
fn one_trapping_feed_does_not_break_a_two_of_three_quorum() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let broken = env.register(broken_feed::BrokenFeed, ());
    let feeds = Vec::from_array(&env, [h.feed1_addr.clone(), broken, h.feed3_addr.clone()]);
    let price = guard_with(&env, &h, feeds).get_safe_price();
    assert_eq!((price.fresh_feeds, price.total_feeds), (2, 3));
}

#[test]
fn the_same_feed_cannot_be_counted_twice_towards_the_quorum() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let guard = OracleGuardContractClient::new(&env, &env.register(OracleGuardContract, ()));
    let feeds = Vec::from_array(&env, [h.feed1_addr.clone(), h.feed1_addr.clone()]);
    assert_eq!(
        guard.try_initialize(
            &h.admin,
            &GuardAsset::Stellar(h.rwa_addr.clone()),
            &feeds,
            &2,
            &300,
            &100
        ),
        Err(Ok(OracleError::InvalidConfig))
    );
}

#[test]
fn a_quote_is_executable_only_if_the_redemption_goes_through() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 10_000 * ONE);
    h.vault().deposit_usdc(&lp, &(10_000 * ONE));
    h.vault().propose_params(&30, &500, &2_000); // 20% reserve floor
    h.advance(3_601);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    h.vault().execute_params();
    h.allowlist_and_mint_rwa(&holder, 90 * ONE);

    let quote = h.vault().preview_redeem(&(90 * ONE));
    let settled = h.vault().try_redeem(&holder, &(90 * ONE), &0).is_ok();
    assert_eq!(quote.executable, settled);
}

#[test]
fn an_lp_the_issuer_never_allowlisted_leaves_with_its_whole_share() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    let (lp1, lp2, holder) = (
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
    );
    for lp in [&lp1, &lp2] {
        h.mint_usdc(lp, 10_000 * ONE);
        h.vault().deposit_usdc(lp, &(10_000 * ONE));
    }
    h.allowlist_and_mint_rwa(&holder, 50 * ONE);
    h.vault().redeem(&holder, &(50 * ONE), &0);

    // lp2 owns half of the 50 tTBILL. Leaving must not hand that half to lp1.
    h.vault().withdraw_usdc(&lp2, &(10_000 * ONE));
    assert_eq!(h.vault().get_state().booked_rwa, 25 * ONE);
}

#[test]
fn the_next_depositor_cannot_take_what_the_last_lp_left_behind() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    let (lp, thief, holder) = (
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
    );
    h.mint_usdc(&lp, 10_000 * ONE);
    let shares = h.vault().deposit_usdc(&lp, &(10_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 50 * ONE);
    h.vault().redeem(&holder, &(50 * ONE), &0);
    h.vault().withdraw_usdc(&lp, &shares);

    // $0.001 in, and on the first version 50 tTBILL ($5,000) out.
    h.mint_usdc(&thief, MIN_DEPOSIT_USDC);
    h.rwa().set_allowlisted(&thief, &true);
    let s = h.vault().deposit_usdc(&thief, &MIN_DEPOSIT_USDC);
    assert_eq!(h.vault().withdraw_pro_rata(&thief, &s).1, 0);
}

#[test]
fn an_issuer_freeze_of_the_vault_does_not_block_the_in_kind_exit() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    let (lp, holder) = (Address::generate(&env), Address::generate(&env));
    h.mint_usdc(&lp, 10_000 * ONE);
    let shares = h.vault().deposit_usdc(&lp, &(10_000 * ONE));
    h.rwa().set_allowlisted(&lp, &true);
    h.allowlist_and_mint_rwa(&holder, 50 * ONE);
    h.vault().redeem(&holder, &(50 * ONE), &0);

    h.rwa().set_frozen(&h.vault_addr, &true);
    let (usdc_out, rwa_out) = h.vault().withdraw_pro_rata(&lp, &shares);
    assert_eq!((usdc_out, rwa_out), (5_015 * ONE, 0));
}

#[test]
fn quarantine_measures_a_clawback_against_what_the_vault_still_holds() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    let (lp, holder, desk) = (
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
    );
    h.mint_usdc(&lp, 50_000 * ONE);
    h.vault().deposit_usdc(&lp, &(50_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 100 * ONE);
    h.vault().redeem(&holder, &(100 * ONE), &0);
    h.rwa().set_allowlisted(&desk, &true);
    h.mint_usdc(&desk, 50_000 * ONE);
    h.vault().settle_rwa(&desk, &(95 * ONE), &(50_000 * ONE)); // 5 tTBILL left

    // 80% of what is left, but only 4% of the old peak of 100.
    h.rwa().clawback(&h.vault_addr, &(4 * ONE));
    assert!(h.vault().reconcile_clawback().quarantined_now);
}

#[test]
fn a_fully_wiped_pool_refuses_new_money_instead_of_diluting_it() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.vault().propose_params(&30, &5_000, &0);
    let (old, new) = (Address::generate(&env), Address::generate(&env));
    h.mint_usdc(&old, 1_000 * ONE);
    h.vault().deposit_usdc(&old, &(1_000 * ONE));
    h.usdc().clawback(&h.vault_addr, &(1_000 * ONE));
    h.vault().clear_quarantine();

    h.mint_usdc(&new, 1_000 * ONE);
    assert!(h.vault().try_deposit_usdc(&new, &(1_000 * ONE)).is_err());
    assert_eq!(h.usdc().balance(&new), 1_000 * ONE);
}

#[test]
fn a_price_tick_between_signing_and_execution_does_not_void_a_settlement() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    let (lp, holder, desk) = (
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
    );
    h.mint_usdc(&lp, 50_000 * ONE);
    h.vault().deposit_usdc(&lp, &(50_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 10 * ONE);
    h.vault().redeem(&holder, &(10 * ONE), &0);

    let limit = 1_050 * ONE;
    h.mint_usdc(&desk, limit);
    h.rwa().set_allowlisted(&desk, &true);
    h.vault().settle_rwa(&desk, &(10 * ONE), &limit);

    // The desk signs for its limit, a number it chose, never for the price of the moment.
    let auths = env.auths();
    let (signer, invocation) = auths.first().unwrap();
    assert_eq!(signer, &desk);
    let signed: soroban_sdk::Vec<soroban_sdk::Val> =
        (desk.clone(), h.vault_addr.clone(), limit).into_val(&env);
    match &invocation.sub_invocations[0].function {
        AuthorizedFunction::Contract((token, _, args)) => {
            assert_eq!(token, &h.usdc_addr);
            assert_eq!(args, &signed);
        }
        other => panic!("unexpected authorization {other:?}"),
    }
    assert_eq!(h.usdc().balance(&desk), 50 * ONE);
}

#[test]
fn a_stale_oracle_makes_the_quote_unexecutable_not_unanswerable() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let holder = Address::generate(&env);
    h.allowlist_and_mint_rwa(&holder, 10 * ONE);
    h.advance(2 * 86_400);
    let quote = h.vault().preview_redeem(&(10 * ONE));
    assert!(!quote.executable && quote.oracle_price == 0);
    assert_eq!(
        h.vault().try_redeem(&holder, &(10 * ONE), &0),
        Err(Ok(VaultError::OracleUnavailable))
    );
}
