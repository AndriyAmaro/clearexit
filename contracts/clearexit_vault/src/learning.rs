//! The fee nobody sets: how it moves, who pays the desks, and what it is for.

use super::claims::attest_all;
use super::test::{Harness, ONE, PRICE_100};
use super::*;

extern crate std;

use soroban_sdk::{testutils::Address as _, Address, Env};

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;
const FEE: i128 = 30 * RATE_PER_BPS; // the harness deploys with 0.30%

/// An LP with 10,000 tUSDC in the pool, and a holder and a desk with plenty of both tokens.
fn market(env: &Env) -> (Harness<'_>, Address, Address, Address) {
    let h = Harness::setup(env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    let (lp, holder, desk) = (
        Address::generate(env),
        Address::generate(env),
        Address::generate(env),
    );
    h.mint_usdc(&lp, 10_000 * ONE);
    h.vault().deposit_usdc(&lp, &(10_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 1_000_000 * ONE);
    h.rwa().set_allowlisted(&desk, &true);
    h.mint_usdc(&desk, 100_000_000 * ONE);
    (h, lp, holder, desk)
}

fn wait(h: &Harness, secs: u64) {
    h.advance(secs);
    h.set_all_prices(PRICE_100, h.env.ledger().timestamp());
}

fn set_learned(h: &Harness, rate: i128, imbalance_bps: i128) {
    let since = h.env.ledger().timestamp();
    h.env.as_contract(&h.vault_addr, || {
        h.env.storage().instance().set(
            &DataKey::LearnedRate,
            &LearnedRate {
                rate,
                imbalance_bps,
                since,
            },
        )
    });
}

fn rate(h: &Harness) -> i128 {
    h.env.as_contract(&h.vault_addr, || {
        ClearExitVaultContract::current_rate(h.env).unwrap()
    })
}

#[test]
fn the_fee_doubles_in_a_day_without_cash_and_halves_in_a_day_without_rwa() {
    let env = Env::default();
    let (h, ..) = market(&env);
    for (imbalance, after_a_day) in [
        (10_000, 2 * FEE),
        (5_000, FEE * 3 / 2),
        (0, FEE),
        (-5_000, FEE * 2 / 3),
        (-10_000, FEE / 2),
    ] {
        set_learned(&h, FEE, imbalance);
        assert_eq!(rate(&h), FEE);
        h.advance(DAY);
        assert_eq!(rate(&h), after_a_day, "imbalance {imbalance}");
    }
}

#[test]
fn the_fee_never_leaves_its_band_however_long_nobody_comes() {
    let env = Env::default();
    let (h, ..) = market(&env);
    for (imbalance, end, ppm) in [(10_000, 4 * FEE, 12_000), (-10_000, FEE / 2, 1_500)] {
        set_learned(&h, FEE, imbalance);
        for _ in 0..3 {
            h.advance(400 * DAY);
            assert_eq!(rate(&h), end);
        }
        let l = h.vault().get_liquidity();
        assert_eq!((l.fee_min_ppm, l.fee_max_ppm), (1_500, 12_000));
        assert_eq!((l.fee_ppm, l.desk_reward_ppm), (ppm, ppm / 2));
    }
    // Four times 2% would be 8%: the vault's absolute limit of 5% comes first.
    h.vault().propose_params(&200, &500, &0);
    h.advance(HOUR);
    h.vault().execute_params();
    assert_eq!(h.vault().get_liquidity().fee_max_ppm, 50_000);
}

#[test]
fn every_trade_keeps_what_was_learned_and_measures_the_new_mix() {
    let env = Env::default();
    let (h, lp, holder, desk) = market(&env);
    assert_eq!(h.vault().get_liquidity().imbalance_bps, -10_000); // cash only

    h.vault().redeem(&holder, &(80 * ONE), &0);
    // 8,000 of RWA against 2,012 of cash
    assert_eq!(h.vault().get_liquidity().imbalance_bps, 5_980);
    wait(&h, DAY);
    let climbed = rate(&h);
    assert_eq!(climbed, FEE * 15_980 / 10_000);

    // A withdrawal takes both sides alike: nothing to learn, and no price needed.
    let before = h.vault().get_liquidity();
    h.vault().withdraw_usdc(&lp, &(1_000 * ONE));
    assert_eq!(h.vault().get_liquidity(), before);

    h.mint_usdc(&lp, 7_200 * ONE);
    h.vault().deposit_usdc(&lp, &(7_200 * ONE));
    let after = h.vault().get_liquidity();
    assert!((-1_200..0).contains(&after.imbalance_bps), "{after:?}");
    assert_eq!(
        rate(&h),
        climbed,
        "a deposit moves the direction, not the fee"
    );

    h.vault().settle_rwa(&desk, &(72 * ONE), &(10_000 * ONE));
    assert_eq!(h.vault().get_liquidity().imbalance_bps, -10_000);
    assert_eq!(rate(&h), climbed);
}

#[test]
fn a_desk_is_paid_by_earlier_fees_and_the_lps_get_the_full_price() {
    let env = Env::default();
    let (h, _, holder, desk) = market(&env);
    h.vault().redeem(&holder, &(80 * ONE), &0); // fee 24: 12 to the LPs, 12 to the pot
    let before = h.vault().get_state();
    assert_eq!(
        (before.booked_usdc, before.desk_pot),
        (2_012 * ONE, 12 * ONE)
    );

    let quote = h.vault().preview_settle(&(40 * ONE));
    assert_eq!((quote.usdc_in, quote.reward), (3_994 * ONE, 6 * ONE));
    assert_eq!((quote.rwa_out, quote.oracle_price), (40 * ONE, PRICE_100));
    let wallet = h.usdc().balance(&desk);
    assert_eq!(
        h.vault().settle_rwa(&desk, &(40 * ONE), &(4_000 * ONE)),
        quote.usdc_in
    );
    assert_eq!(h.usdc().balance(&desk), wallet - quote.usdc_in);

    let after = h.vault().get_state();
    assert_eq!(after.booked_usdc, before.booked_usdc + 4_000 * ONE);
    assert_eq!((after.booked_rwa, after.desk_pot), (40 * ONE, 6 * ONE));
    assert!(h.vault().check_invariants().all_hold);

    // The rate may climb past what the pot can pay. Then the pot decides.
    set_learned(&h, 4 * FEE, 10_000);
    assert_eq!(h.vault().preview_settle(&(40 * ONE)).reward, 6 * ONE);
    h.vault().settle_rwa(&desk, &(20 * ONE), &(4_000 * ONE));
    assert_eq!(h.vault().get_state().desk_pot, 0);
    assert_eq!(h.vault().preview_settle(&(20 * ONE)).usdc_in, 2_000 * ONE);
    assert_eq!(
        h.vault().try_preview_settle(&0),
        Err(Ok(VaultError::InvalidAmount))
    );
}

#[test]
fn going_in_circles_costs_money_in_both_directions() {
    let env = Env::default();
    let (h, _, holder, desk) = market(&env);
    h.vault().redeem(&holder, &(90 * ONE), &0); // someone else filled the pot
    for learned in [FEE / 2, FEE, 4 * FEE] {
        set_learned(&h, learned, 10_000);
        let wallet = h.usdc().balance(&desk);
        h.vault().settle_rwa(&desk, &(50 * ONE), &(5_000 * ONE));
        h.vault().redeem(&desk, &(50 * ONE), &0);
        assert_eq!(h.rwa().balance(&desk), 0);
        assert!(h.usdc().balance(&desk) < wallet);

        let wallet = h.usdc().balance(&holder);
        h.mint_usdc(&holder, 10_000 * ONE);
        h.vault().redeem(&holder, &(5 * ONE), &0);
        h.vault().settle_rwa(&holder, &(5 * ONE), &(10_000 * ONE));
        assert!(h.usdc().balance(&holder) - 10_000 * ONE < wallet);
    }
}

#[test]
fn the_pot_goes_to_the_last_lp_and_only_to_the_last() {
    let env = Env::default();
    let (h, lp, holder, _) = market(&env);
    h.vault().redeem(&holder, &(80 * ONE), &0); // 2,012 in the pool, 12 in the pot
    let half = h.vault().preview_withdraw(&(5_000 * ONE)).usdc_out;
    assert_eq!(half, 1_006 * ONE);
    assert_eq!(h.vault().withdraw_usdc(&lp, &(5_000 * ONE)), half);
    assert_eq!(
        h.vault().preview_withdraw(&(5_000 * ONE)).usdc_out,
        1_018 * ONE
    );
    assert_eq!(h.vault().withdraw_usdc(&lp, &(5_000 * ONE)), 1_018 * ONE);
    assert_eq!(h.usdc().balance(&h.vault_addr), 0);
    assert!(h.vault().check_invariants().all_hold);
}

#[test]
fn a_dollar_clawback_empties_the_pot_before_it_touches_the_lps() {
    let env = Env::default();
    let (h, _, holder, _) = market(&env);
    h.vault().redeem(&holder, &(80 * ONE), &0); // 2,012 in the pool, 12 in the pot
    h.usdc().clawback(&h.vault_addr, &(5 * ONE));
    assert!(!h.vault().check_invariants().usdc_solvent);
    assert_eq!(
        h.vault().preview_withdraw(&(10_000 * ONE)).usdc_out,
        2_019 * ONE
    );
    assert_eq!(h.vault().reconcile_clawback().usdc_shortfall, 5 * ONE);
    let st = h.vault().get_state();
    assert_eq!((st.booked_usdc, st.desk_pot), (2_012 * ONE, 7 * ONE));

    h.usdc().clawback(&h.vault_addr, &(10 * ONE));
    assert_eq!(
        h.vault().preview_withdraw(&(10_000 * ONE)).usdc_out,
        2_009 * ONE
    );
    h.vault().reconcile_clawback();
    let st = h.vault().get_state();
    assert_eq!((st.booked_usdc, st.desk_pot), (2_009 * ONE, 0));
    assert_eq!(st.total_clawback_loss_usdc, 15 * ONE);
}

#[test]
fn new_parameters_start_the_learning_over() {
    let env = Env::default();
    let (h, ..) = market(&env);
    h.vault().propose_params(&50, &500, &0);
    set_learned(&h, 4 * FEE, 10_000);
    h.advance(DAY);
    h.vault().execute_params();
    let l = h.vault().get_liquidity();
    assert_eq!(
        (l.fee_ppm, l.fee_min_ppm, l.fee_max_ppm),
        (5_000, 2_500, 20_000)
    );
    assert_eq!(
        (l.imbalance_bps, l.since),
        (10_000, env.ledger().timestamp())
    );
}

/// Thirty days, in steps of four hours. Holders redeem 400 each time out of a pool of 10,000 if the
/// vault lets them. One desk brings cash back, only for a reward of `ask` or more. After each step
/// it notes how much of the pool is cash.
struct Month {
    cash_percent: std::vec::Vec<i128>,
    /// The steps in which a redemption was refused.
    refused: std::vec::Vec<u32>,
    last_week_fee_ppm: u32,
}

fn a_month(ask_ppm: u32, learning: bool) -> Month {
    let env = Env::default();
    let (h, _, holder, desk) = market(&env);
    attest_all(&h, PRICE_100, 0, env.ledger().timestamp() + 40 * DAY);
    let mut month = Month {
        cash_percent: std::vec![],
        refused: std::vec![],
        last_week_fee_ppm: 0,
    };
    for step in 0..30 * 6 {
        h.advance(4 * HOUR);
        if !learning {
            set_learned(&h, FEE, 0); // the same vault with a fee that stays where it was put
        }
        if h.vault().try_redeem(&holder, &(4 * ONE), &0).is_err() {
            month.refused.push(step);
        }
        let now = h.vault().get_liquidity();
        if step >= 23 * 6 {
            month.last_week_fee_ppm += now.fee_ppm / (7 * 6);
        }
        if now.desk_reward_ppm >= ask_ppm {
            // As much as the pot pays for at that reward.
            let affordable = now.desk_pot * 1_000_000 / ask_ppm as i128 * ONE / PRICE_100;
            let amount = affordable.min(h.vault().get_state().booked_rwa);
            if amount > ONE {
                h.vault().settle_rwa(&desk, &amount, &(1_000_000 * ONE));
            }
        }
        let st = h.vault().get_state();
        let pool = st.booked_usdc + st.booked_rwa * PRICE_100 / ONE;
        month.cash_percent.push(st.booked_usdc * 100 / pool);
        assert!(h.vault().check_invariants().all_hold, "step {step}");
    }
    month
}

#[test]
fn a_fixed_fee_leaves_the_vault_dry_and_a_learned_one_finds_what_the_desk_wants() {
    // The desk wants 0.20%. The vault starts by offering 0.15%, and nobody tells it.
    let fixed = a_month(2_000, false);
    let learned = a_month(2_000, true);
    // The page draws this file, so the chart is what the contract does.
    let drawn = std::format!(
        "{{\n  \"fixed\": {{ \"refused\": {}, \"cash_percent\": {:?} }},\n  \"learned\": {{ \"refused\": {}, \"cash_percent\": {:?} }}\n}}\n",
        fixed.refused.len(),
        fixed.cash_percent,
        learned.refused.len(),
        learned.cash_percent
    );
    assert_eq!(include_str!("month.json"), drawn);
    assert_eq!((fixed.refused.len(), learned.refused.len()), (155, 1));
    let fee = learned.last_week_fee_ppm;
    assert!((3_900..4_100).contains(&fee), "{fee} ppm, not about 4,000");

    // A desk that wants much more. The vault runs dry once, learns, and stays open.
    let learned = a_month(5_000, true);
    assert_eq!(learned.refused, (25..36).collect::<std::vec::Vec<_>>());
    let fee = learned.last_week_fee_ppm;
    assert!(
        (9_800..10_200).contains(&fee),
        "{fee} ppm, not about 10,000"
    );
}
