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

/// `rate` is `start` doubled `doublings` times, by floating point: another way to the same number.
fn assert_doubled(rate: i128, start: i128, doublings: f64) {
    let expected = start as f64 * doublings.exp2();
    assert!(
        (rate as f64 - expected).abs() < 2.0,
        "{rate}, not {expected}"
    );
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
    for (imbalance, doublings) in [
        (10_000, 1.0),
        (5_000, 0.5),
        (1, 0.0001),
        (0, 0.0),
        (-5_000, -0.5),
        (-10_000, -1.0),
    ] {
        set_learned(&h, FEE, imbalance);
        assert_eq!(rate(&h), FEE);
        h.advance(DAY);
        assert_doubled(rate(&h), FEE, doublings);
    }
    set_learned(&h, FEE / 2, 10_000);
    h.advance(5 * DAY / 2);
    assert_doubled(rate(&h), FEE / 2, 2.5);
}

#[test]
fn many_small_trades_move_the_fee_no_faster_than_one() {
    let env = Env::default();
    let (h, ..) = market(&env);
    for (imbalance, doublings) in [(10_000, 1.0), (-10_000, -1.0)] {
        set_learned(&h, FEE, imbalance);
        for _ in 0..24 * 12 {
            h.advance(300);
            let now = rate(&h);
            set_learned(&h, now, imbalance); // what a trade that keeps the mix writes
        }
        let expected = FEE as f64 * f64::exp2(doublings);
        let error = (rate(&h) as f64 - expected).abs() / expected;
        assert!(error < 1e-6, "off by {error}");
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
    assert_doubled(climbed, FEE, 0.598);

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
        h.vault().settle_rwa(&desk, &(40 * ONE), &quote.usdc_in),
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
fn going_in_circles_at_one_moment_costs_money_in_both_directions() {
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

/// A holder that redeems, waits and restocks is a desk like any other: it can win the pot if no desk
/// comes first. It cannot win anything else.
#[test]
fn waiting_to_restock_can_win_the_pot_and_never_the_lps_money() {
    let env = Env::default();
    let (h, _, holder, waiter) = market(&env);
    h.vault().redeem(&holder, &(60 * ONE), &0);
    let pot_of_others = h.vault().get_state().desk_pot;
    h.rwa().mint(&waiter, &(30 * ONE));
    let wallet = h.usdc().balance(&waiter);
    h.vault().redeem(&waiter, &(30 * ONE), &0);
    wait(&h, 5 * DAY);
    let pool = h.vault().get_state();
    h.vault().settle_rwa(&waiter, &(30 * ONE), &(3_000 * ONE));

    let gain = h.usdc().balance(&waiter) - wallet;
    assert!(
        gain > 0 && gain <= pot_of_others,
        "{gain} of {pot_of_others}"
    );
    let after = h.vault().get_state();
    assert_eq!(after.booked_usdc, pool.booked_usdc + 3_000 * ONE);
    assert!(after.booked_usdc + after.booked_rwa * PRICE_100 / ONE > 10_000 * ONE);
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
/// vault lets them. One desk brings cash back, only for a reward of 0.20% or more. On day 15 the
/// market moves, and it wants 0.50%.
#[derive(Default)]
struct Month {
    /// How much of the pool is cash after each step.
    cash_percent: std::vec::Vec<i128>,
    refused: u32,
    /// Average fee of the redemptions that were served, in ppm.
    paid_ppm: u32,
}

/// `fixed` is a fee that stays where it was put, in basis points.
fn a_month(fixed: Option<i128>) -> Month {
    let env = Env::default();
    let (h, _, holder, desk) = market(&env);
    attest_all(&h, PRICE_100, 0, env.ledger().timestamp() + 40 * DAY);
    let mut month = Month::default();
    for step in 0..30 * 6 {
        let ask_ppm = if step < 15 * 6 { 2_000 } else { 5_000 };
        h.advance(4 * HOUR);
        if let Some(bps) = fixed {
            set_learned(&h, bps * RATE_PER_BPS, 0);
        }
        let now = h.vault().get_liquidity();
        if h.vault().try_redeem(&holder, &(4 * ONE), &0).is_ok() {
            month.paid_ppm += now.fee_ppm;
        } else {
            month.refused += 1;
        }
        if now.desk_reward_ppm >= ask_ppm {
            // As much as the pot pays for at that reward.
            let st = h.vault().get_state();
            let affordable = st.desk_pot * 1_000_000 / ask_ppm as i128 * ONE / PRICE_100;
            let amount = affordable.min(st.booked_rwa);
            if amount > ONE {
                h.vault().settle_rwa(&desk, &amount, &(1_000_000 * ONE));
            }
        }
        let st = h.vault().get_state();
        let pool = st.booked_usdc + st.booked_rwa * PRICE_100 / ONE;
        month.cash_percent.push(st.booked_usdc * 100 / pool);
        assert!(h.vault().check_invariants().all_hold, "step {step}");
    }
    month.paid_ppm /= 180 - month.refused;
    month
}

#[test]
fn a_fixed_fee_is_a_guess_and_the_learned_one_follows_the_market() {
    // Too low, exactly right for the first half, high enough for both; and nobody's guess.
    let months = [Some(30), Some(40), Some(100), None].map(a_month);
    // The page draws this file, so the chart is what the contract does.
    let rows: std::vec::Vec<_> = ["fixed_30", "fixed_40", "fixed_100", "learned"]
        .iter()
        .zip(&months)
        .map(|(name, m)| {
            std::format!(
                "  \"{name}\": {{ \"refused\": {}, \"paid_ppm\": {}, \"cash_percent\": {:?} }}",
                m.refused,
                m.paid_ppm,
                m.cash_percent
            )
        })
        .collect();
    let drawn = std::format!("{{\n{}\n}}\n", rows.join(",\n"));
    assert_eq!(include_str!("month.json"), drawn);
}
