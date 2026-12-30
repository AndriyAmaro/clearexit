//! What a thief can take with other people's keys. The admin's and the feeds' keys are the ones an
//! operator keeps online, so these tests hand them over and count what is missing afterwards.

use super::test::{deploy_vault, Harness, Lcg, ONE, PRICE_100};
use clearexit_oracle_guard::{Asset as GuardAsset, OracleGuardContract};
use clearexit_price_feed::Asset as FeedAsset;
use soroban_sdk::{testutils::Address as _, vec, Address, Env};

const DAY: u64 = 86_400;
const CASH: i128 = 1_000_000 * ONE;
const SHARES: i128 = 20_000 * ONE;

struct Heist<'a> {
    h: Harness<'a>,
    lp: Address,
    thief: Address,
}

impl<'a> Heist<'a> {
    /// The settings of Testnet and a pool of a million dollars. The issuer lets the thief hold the
    /// fund, which is the worst case, and the thief has two million dollars of its own.
    fn setup(env: &'a Env) -> Self {
        let mut h = Harness::setup(env);
        h.set_all_prices(PRICE_100, env.ledger().timestamp());
        let feeds = vec![
            env,
            h.feed1_addr.clone(),
            h.feed2_addr.clone(),
            h.feed3_addr.clone(),
        ];
        let asset = GuardAsset::Stellar(h.rwa_addr.clone());
        h.guard_addr = env.register(
            OracleGuardContract,
            (
                h.admin.clone(),
                asset,
                feeds,
                2_u32,
                3_600_u64,
                200_u32,
                50_u32,
            ),
        );
        let tokens = (&h.rwa_addr, &h.usdc_addr, &h.guard_addr);
        h.vault_addr = deploy_vault(env, &h.admin, tokens, (25, 500, 1_000));
        h.rwa().set_allowlisted(&h.vault_addr, &true);

        let (lp, thief) = (Address::generate(env), Address::generate(env));
        h.mint_usdc(&lp, CASH);
        h.vault().deposit_usdc(&lp, &CASH);
        h.allowlist_and_mint_rwa(&thief, SHARES);
        h.mint_usdc(&thief, 2 * CASH);
        Self { h, lp, thief }
    }

    /// Two of the three feeds say what the thief wants. The third stays honest.
    fn two_feeds_say(&self, price: i128) {
        let (h, now) = (&self.h, self.h.env.ledger().timestamp());
        let asset = FeedAsset::Stellar(h.rwa_addr.clone());
        h.feed1().set_price(&h.updater, &asset, &price, &now);
        h.feed2().set_price(&h.updater, &asset, &(price * 10), &now);
        h.feed3()
            .set_price(&h.updater, &asset, &(PRICE_100 * 10_000_000), &now);
    }

    /// Sells to the vault all it has the cash to buy.
    fn sell_all_it_buys(&self) {
        let h = &self.h;
        let left = h.vault().preview_redeem(&ONE);
        let most = left.available_usdc * ONE / left.oracle_price;
        let shares = most.min(h.rwa().balance(&self.thief));
        if shares > 0 {
            let _ = h.vault().try_redeem(&self.thief, &shares, &0);
        }
    }

    fn buy_all_it_holds(&self) {
        let h = &self.h;
        let shares = h.vault().get_state().booked_rwa;
        if shares > 0 {
            let cash = h.usdc().balance(&self.thief);
            let _ = h.vault().try_settle_rwa(&self.thief, &shares, &cash);
        }
    }

    /// What the thief is ahead, with the fund at its real price of $100.
    fn loot(&self) -> i128 {
        let h = &self.h;
        h.usdc().balance(&self.thief) - 2 * CASH
            + (h.rwa().balance(&self.thief) - SHARES) * PRICE_100 / ONE
    }

    /// The honest LP leaves with its part of both assets.
    fn lp_leaves_with(&self) -> i128 {
        let h = &self.h;
        h.rwa().set_allowlisted(&self.lp, &true);
        let shares = h.vault().shares_of(&self.lp);
        h.vault().withdraw_pro_rata(&self.lp, &shares);
        h.usdc().balance(&self.lp) + h.rwa().balance(&self.lp) * PRICE_100 / ONE
    }
}

/// The daily limit alone does not stop this: it bounds how far the price goes, not how often it
/// goes there and back. The first version of the vault lost $111,764 of its million to 50 laps.
#[test]
fn a_thief_with_two_feed_keys_goes_up_and_down_all_day_and_loses_money() {
    let env = Env::default();
    let heist = Heist::setup(&env);
    for _ in 0..50 {
        heist.two_feeds_say(PRICE_100 * 1_005 / 1_000);
        heist.sell_all_it_buys();
        heist.two_feeds_say(PRICE_100 * 995 / 1_000);
        heist.buy_all_it_holds();
        heist.h.advance(5);
    }
    assert!(heist.loot() < 0, "ahead by {}", heist.loot());
    assert!(heist.lp_leaves_with() > CASH);
}

/// The same with a deposit when the shares look cheap, and out again at no price at all.
#[test]
fn a_thief_cannot_deposit_low_and_leave_whole() {
    let env = Env::default();
    let heist = Heist::setup(&env);
    let h = &heist.h;
    heist.sell_all_it_buys(); // the pool holds shares now, so a deposit needs a price
    let before = heist.loot();
    for _ in 0..20 {
        heist.two_feeds_say(PRICE_100 * 995 / 1_000);
        let shares = h.vault().deposit_usdc(&heist.thief, &(CASH / 10));
        h.vault().withdraw_pro_rata(&heist.thief, &shares);
        h.advance(5);
    }
    assert!(heist.loot() <= before);
    assert!(heist.lp_leaves_with() >= CASH);
}

/// Any order of lies, sales, purchases, deposits and exits, for most of a day.
#[test]
fn invariant_5_no_sequence_of_lies_within_a_day_pays() {
    for seed in 0..10u64 {
        let env = Env::default();
        let heist = Heist::setup(&env);
        let h = &heist.h;
        let mut rng = Lcg(0x57EA_1000 + seed);
        for _ in 0..60 {
            heist.two_feeds_say(rng.range(PRICE_100 * 995 / 1_000, PRICE_100 * 1_005 / 1_000));
            match rng.next() % 6 {
                0 => heist.sell_all_it_buys(),
                1 => heist.buy_all_it_holds(),
                2 => {
                    let amount = rng.range(1, 4_000 * ONE);
                    let _ = h.vault().try_redeem(&heist.thief, &amount, &0);
                }
                3 => {
                    let amount = rng.range(1, 4_000 * ONE);
                    let cash = h.usdc().balance(&heist.thief);
                    let _ = h.vault().try_settle_rwa(&heist.thief, &amount, &cash);
                }
                4 => {
                    let amount = rng.range(ONE, CASH / 4);
                    let _ = h.vault().try_deposit_usdc(&heist.thief, &amount);
                }
                _ => {
                    let held = h.vault().shares_of(&heist.thief);
                    if held > 0 {
                        h.vault()
                            .withdraw_pro_rata(&heist.thief, &rng.range(1, held));
                    }
                }
            }
            h.advance(rng.next() % 1_200);
        }
        let held = h.vault().shares_of(&heist.thief);
        if held > 0 {
            h.vault().withdraw_pro_rata(&heist.thief, &held);
        }
        let lp = heist.lp_leaves_with();
        assert!(lp >= CASH - 100, "seed {seed}: the LP lost {}", CASH - lp);
    }
}

/// What is left: the price itself, one step a day, in public, with every LP free to go. These are
/// the dollars a million loses if nobody notices, and nobody leaves, for a day and for a week.
#[test]
fn every_key_stolen_for_a_day_costs_the_lps_a_third_of_a_percent() {
    let taken_after = |days: u64| {
        let env = Env::default();
        let heist = Heist::setup(&env);
        let mut price = PRICE_100;
        for _ in 0..days {
            heist.h.advance(DAY);
            price = price * 1_005 / 1_000;
            heist.h.set_all_prices(price, env.ledger().timestamp());
            heist.h.guard().check_and_get_price();
        }
        heist.sell_all_it_buys();
        CASH - heist.lp_leaves_with()
    };
    assert_eq!(
        (taken_after(1) / ONE, taken_after(7) / ONE),
        (3_352, 29_754)
    );
}
