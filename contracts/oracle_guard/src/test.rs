use super::*;
use clearexit_price_feed::{Asset as FeedAsset, PriceFeedContract, PriceFeedContractClient};
use soroban_sdk::testutils::{Address as _, Ledger};
use std::panic::{catch_unwind, AssertUnwindSafe};

extern crate std;

const PRICE_100: i128 = 1_000_000_000; // $100.00 (7 decimals)
const DAY: u64 = 86_400;

/// Three feeds in 7, 8 and 14 decimals at $100.00, $100.10 and $100.20; quorum 2, 5 minutes,
/// 1% between feeds, 1% a day.
struct Harness<'a> {
    env: &'a Env,
    admin: Address,
    updater: Address,
    rwa_addr: Address,
    feeds: Vec<Address>,
    guard_addr: Address,
}

impl<'a> Harness<'a> {
    fn setup(env: &'a Env) -> Self {
        env.mock_all_auths();
        env.ledger().set_timestamp(1_760_000_000);
        let (admin, updater) = (Address::generate(env), Address::generate(env));
        let rwa_addr = Address::generate(env);
        let now = env.ledger().timestamp();
        let mut feeds = Vec::new(env);
        for (decimals, price) in [
            (7_u32, 1_000_000_000_i128),
            (8, 10_010_000_000),
            (14, 10_020_000_000_000_000),
        ] {
            let usd = FeedAsset::Other(Symbol::new(env, "USD"));
            let args = (admin.clone(), updater.clone(), decimals, usd);
            let feed = env.register(PriceFeedContract, args);
            let asset = FeedAsset::Stellar(rwa_addr.clone());
            PriceFeedContractClient::new(env, &feed).set_price(&updater, &asset, &price, &now);
            feeds.push_back(feed);
        }
        let guard_addr = deploy(env, &admin, &rwa_addr, &feeds, (2, 300, 100, 100));
        Self {
            env,
            admin,
            updater,
            rwa_addr,
            feeds,
            guard_addr,
        }
    }

    fn guard(&self) -> OracleGuardContractClient<'a> {
        OracleGuardContractClient::new(self.env, &self.guard_addr)
    }

    fn feed(&self, i: u32) -> PriceFeedContractClient<'a> {
        PriceFeedContractClient::new(self.env, &self.feeds.get(i).unwrap())
    }

    fn set_all_prices(&self, p7: i128, ts: u64) {
        let asset = FeedAsset::Stellar(self.rwa_addr.clone());
        for (i, scale) in [(0, 1), (1, 10), (2, 10_000_000)] {
            self.feed(i)
                .set_price(&self.updater, &asset, &(p7 * scale), &ts);
        }
    }

    /// Every feed at `p7`, `secs` later.
    fn later(&self, secs: u64, p7: i128) {
        let now = self.env.ledger().timestamp() + secs;
        self.env.ledger().set_timestamp(now);
        self.set_all_prices(p7, now);
    }
}

/// limits: quorum, max age, max deviation, max daily move.
fn deploy(
    env: &Env,
    admin: &Address,
    asset: &Address,
    feeds: &Vec<Address>,
    (quorum, age, deviation, daily): (u32, u64, u32, u32),
) -> Address {
    let asset = Asset::Stellar(asset.clone());
    env.register(
        OracleGuardContract,
        (
            admin.clone(),
            asset,
            feeds.clone(),
            quorum,
            age,
            deviation,
            daily,
        ),
    )
}

#[test]
fn mixed_decimal_median_3_of_3() {
    let env = Env::default();
    let h = Harness::setup(&env);

    // Feeds: $100.00 (7 dec), $100.10 (8 dec), $100.20 (14 dec)
    let safe = h.guard().get_safe_price();
    assert_eq!(safe.median_price, 1_001_000_000); // $100.10
    assert_eq!(safe.min_price, 1_000_000_000);
    assert_eq!(safe.max_price, 1_002_000_000);
    assert_eq!(safe.fresh_feeds, 3);
    assert_eq!(safe.total_feeds, 3);
    assert!(safe.spread_bps <= 20); // ~0.20%
}

#[test]
fn two_of_3_quorum_when_one_feed_stale() {
    let env = Env::default();
    let h = Harness::setup(&env);

    // Advance time by 350s (past 300s max_age_sec) and refresh only feed1 and feed2
    let new_ts = env.ledger().timestamp() + 350;
    env.ledger().with_mut(|li| li.timestamp = new_ts);
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());
    h.feed(0)
        .set_price(&h.updater, &asset, &1_000_000_000, &new_ts);
    h.feed(1)
        .set_price(&h.updater, &asset, &10_020_000_000, &new_ts); // $100.20

    let safe = h.guard().get_safe_price();
    assert_eq!(safe.fresh_feeds, 2);
    assert_eq!(safe.median_price, 1_001_000_000); // average of 100.00 and 100.20
}

#[test]
fn rejects_stale_below_quorum_and_trips_breaker() {
    let env = Env::default();
    let h = Harness::setup(&env);

    // Advance time by 400s -> all 3 feeds stale
    env.ledger().with_mut(|li| li.timestamp += 400);
    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::StaleOrInsufficientFeeds))
    );

    // Permissionless keeper latches the circuit breaker
    assert!(h.guard().evaluate_and_trip());
    let cfg = h.guard().get_config();
    assert!(cfg.circuit_breaker_tripped);
    assert_eq!(cfg.trip_reason, REASON_STALE_OR_INSUFFICIENT);

    // Even after refreshing feeds, breaker stays latched until admin resets
    let now = env.ledger().timestamp();
    h.set_all_prices(PRICE_100, now);
    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::CircuitBreakerActive))
    );

    // Admin resets circuit breaker now that feeds are healthy
    let safe = h.guard().reset_circuit_breaker();
    assert_eq!(safe.median_price, PRICE_100);
    assert!(!h.guard().get_config().circuit_breaker_tripped);
}

#[test]
fn rejects_15pct_manipulation_and_blocks_reset_while_attacked() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let now = env.ledger().timestamp();
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());

    // Attack feed3 with +15% manipulated price ($115.00 in 14 decimals)
    h.feed(2)
        .set_price(&h.updater, &asset, &11_500_000_000_000_000, &now);

    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::OracleDeviationExceeded))
    );

    // Latch circuit breaker
    assert!(h.guard().evaluate_and_trip());
    assert_eq!(
        h.guard().get_config().trip_reason,
        REASON_DEVIATION_EXCEEDED
    );

    // Admin CANNOT reset breaker while feed3 is still attacked
    assert_eq!(
        h.guard().try_reset_circuit_breaker(),
        Err(Ok(OracleError::OracleDeviationExceeded))
    );

    // Restore feed3 to $100.15 -> admin reset succeeds
    h.feed(2)
        .set_price(&h.updater, &asset, &10_015_000_000_000_000, &now);
    let safe = h.guard().reset_circuit_breaker();
    assert_eq!(safe.median_price, 1_001_000_000);
}

#[test]
fn manual_trip_and_two_step_admin_transfer() {
    let env = Env::default();
    let h = Harness::setup(&env);

    h.guard().manual_trip();
    assert!(h.guard().get_config().circuit_breaker_tripped);
    assert_eq!(h.guard().get_config().trip_reason, REASON_MANUAL_TRIP);

    let new_admin = Address::generate(&env);
    h.guard().propose_admin(&new_admin);
    assert_eq!(
        h.guard().get_config().pending_admin,
        Some(new_admin.clone())
    );
    h.guard().accept_admin();
    assert_eq!(h.guard().get_config().admin, new_admin);
    assert_eq!(h.guard().get_config().pending_admin, None);
}

#[test]
fn future_timestamp_feed_ignored() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let now = env.ledger().timestamp();
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());

    // Feed3 reports a future timestamp -> ignored as invalid, quorum 2 of 3 still passes via feed1 & feed2
    h.feed(2)
        .set_price(&h.updater, &asset, &15_000_000_000_000_000, &(now + 60));
    let safe = h.guard().get_safe_price();
    assert_eq!(safe.fresh_feeds, 2);
    assert_eq!(safe.median_price, 1_000_500_000);
}

#[test]
fn evaluate_and_trip_returns_false_when_healthy() {
    let env = Env::default();
    let h = Harness::setup(&env);
    assert!(!h.guard().evaluate_and_trip());
    assert!(!h.guard().get_config().circuit_breaker_tripped);
}

#[test]
fn exact_deviation_boundary_passes_and_1bps_over_fails() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let now = env.ledger().timestamp();
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());

    // Feeds: $100.00, $100.50, $101.00 -> median = $100.50, spread = 1.00 / 100.50 = 99 bps <= 100 bps (passes!)
    h.feed(0)
        .set_price(&h.updater, &asset, &1_000_000_000, &now);
    h.feed(1)
        .set_price(&h.updater, &asset, &10_050_000_000, &now);
    h.feed(2)
        .set_price(&h.updater, &asset, &10_100_000_000_000_000, &now);
    let safe = h.guard().get_safe_price();
    assert!(safe.spread_bps <= 100);

    // Push feed3 to $101.10 -> spread = 1.10 / 100.50 = 109 bps > 100 bps (fails!)
    h.feed(2)
        .set_price(&h.updater, &asset, &10_110_000_000_000_000, &now);
    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::OracleDeviationExceeded))
    );
}

#[test]
fn bad_limits_and_unhealthy_feeds_cannot_be_deployed() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let refused = |feeds: &Vec<Address>, limits| {
        catch_unwind(AssertUnwindSafe(|| {
            deploy(&env, &h.admin, &h.rwa_addr, feeds, limits)
        }))
        .is_err()
    };
    assert!(!refused(&h.feeds, (2, 300, 100, 100)));
    assert!(!refused(&h.feeds, (3, 1, 5_000, 5_000)));
    for limits in [
        (0, 300, 100, 100),
        (4, 300, 100, 100),
        (2, 0, 100, 100),
        (2, 300, 0, 100),
        (2, 300, 5_001, 100),
        (2, 300, 100, 0),
        (2, 300, 100, 5_001),
        (2, 300, 10, 100), // the feeds are 20 bps apart
    ] {
        assert!(refused(&h.feeds, limits), "{limits:?}");
    }
    assert!(refused(&Vec::new(&env), (1, 300, 100, 100)));
}

#[test]
fn nobody_can_accept_an_admin_role_that_was_not_offered() {
    let env = Env::default();
    let h = Harness::setup(&env);
    assert_eq!(
        h.guard().try_accept_admin(),
        Err(Ok(OracleError::NoPendingAdmin))
    );
}

#[test]
fn all_feeds_and_the_admin_together_move_the_price_one_step_a_day() {
    let env = Env::default();
    let h = Harness::setup(&env);
    assert_eq!(h.guard().get_config().anchor.price, 1_001_000_000);

    // To the last unit of 1%, and not one more.
    h.later(10, 1_011_010_000);
    assert_eq!(h.guard().check_and_get_price().median_price, 1_011_010_000);
    h.later(10, 1_011_010_001);
    assert_eq!(
        h.guard().try_check_and_get_price(),
        Err(Ok(OracleError::PriceMovedTooFast))
    );
    h.later(10, 990_989_999);
    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::PriceMovedTooFast))
    );

    // The breaker latches with its own reason, and the admin cannot reset around the limit.
    assert!(h.guard().evaluate_and_trip());
    assert_eq!(
        h.guard().get_config().trip_reason,
        REASON_PRICE_MOVED_TOO_FAST
    );
    assert_eq!(
        h.guard().try_reset_circuit_breaker(),
        Err(Ok(OracleError::PriceMovedTooFast))
    );
    h.later(10, 1_001_000_000);
    h.guard().reset_circuit_breaker();

    // Using the price does not move the anchor before a day is over; after it, one more step.
    h.later(DAY - 100, 1_011_010_000);
    h.guard().check_and_get_price();
    assert_eq!(h.guard().get_config().anchor.price, 1_001_000_000);
    h.later(100, 1_011_010_000);
    h.guard().check_and_get_price();
    let anchor = h.guard().get_config().anchor;
    assert_eq!(anchor.price, 1_011_010_000);
    assert_eq!(anchor.timestamp, env.ledger().timestamp());
    h.later(10, 1_022_000_000);
    assert!(h.guard().try_get_safe_price().is_err());
}

#[test]
fn two_steps_are_the_most_that_fits_in_24_hours_of_use() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.later(DAY - 1, 1_011_010_000); // the first step, a second before the anchor may roll
    h.guard().check_and_get_price();
    h.later(1, 1_011_010_000);
    h.guard().check_and_get_price(); // the anchor rolls
    h.later(1, 1_021_120_100); // the second step, 1% of the new anchor
    h.guard().check_and_get_price();
    for wait in [1, DAY - 3] {
        h.later(wait, 1_021_120_101); // one unit more waits for the next day
        assert!(h.guard().try_check_and_get_price().is_err());
    }
}

/// The vault holds every trade against the price the day started with, so it must be told which.
#[test]
fn a_price_comes_with_the_one_the_day_started_with() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.later(DAY - 1, 1_005_000_000);
    let safe = h.guard().check_and_get_price();
    assert_eq!(
        (safe.median_price, safe.anchor_price),
        (1_005_000_000, 1_001_000_000)
    );
    h.later(1, 1_006_000_000); // a new day: the price is its own anchor, before and after it is used
    for safe in [h.guard().get_safe_price(), h.guard().check_and_get_price()] {
        assert_eq!(
            (safe.median_price, safe.anchor_price),
            (1_006_000_000, 1_006_000_000)
        );
    }
}

#[test]
fn a_real_move_during_a_quiet_week_is_accepted_once_enough_days_pass() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.later(2 * DAY, 1_031_000_000); // 3% in two days
    assert!(h.guard().try_get_safe_price().is_err());
    h.later(DAY, 1_031_000_000);
    assert_eq!(h.guard().get_safe_price().median_price, 1_031_000_000);
}

/// A provider that answers whatever the test tells it to.
mod raw_feed {
    use super::{Asset, PriceData};
    use soroban_sdk::{contract, contractimpl, symbol_short, Env};

    #[contract]
    pub struct RawFeed;

    #[contractimpl]
    impl RawFeed {
        pub fn __constructor(env: Env, price: i128, decimals: u32, timestamp: u64) {
            let data = (PriceData { price, timestamp }, decimals);
            env.storage().instance().set(&symbol_short!("data"), &data);
        }
        pub fn lastprice(env: Env, _asset: Asset) -> Option<PriceData> {
            Some(Self::data(&env).0)
        }
        pub fn decimals(env: Env) -> u32 {
            Self::data(&env).1
        }
        fn data(env: &Env) -> (PriceData, u32) {
            env.storage()
                .instance()
                .get(&symbol_short!("data"))
                .unwrap()
        }
    }
}

const NOW: u64 = 1_760_000_000;

/// A quorum-1 guard over raw (price, decimals, age) answers, or None if it refuses to deploy.
fn guard_over(env: &Env, answers: &[(i128, u32, i64)]) -> Option<SafePrice> {
    env.ledger().set_timestamp(NOW);
    let mut feeds = Vec::new(env);
    for (price, decimals, age) in answers {
        let timestamp = (NOW as i64 - age) as u64;
        feeds.push_back(env.register(raw_feed::RawFeed, (*price, *decimals, timestamp)));
    }
    let who = Address::generate(env);
    catch_unwind(AssertUnwindSafe(|| {
        let guard = deploy(env, &who, &who, &feeds, (1, 300, 100, 100));
        OracleGuardContractClient::new(env, &guard).get_safe_price()
    }))
    .ok()
}

#[test]
fn the_median_does_not_depend_on_the_order_of_the_feeds() {
    let env = Env::default();
    let (a, b, c, d, e) = (10_000, 10_010, 10_030, 10_050, 10_060);
    for order in [
        [a, b, c],
        [a, c, b],
        [b, a, c],
        [b, c, a],
        [c, a, b],
        [c, b, a],
    ] {
        let p = guard_over(&env, &order.map(|x| (x, 7, 0))).unwrap();
        assert_eq!((p.min_price, p.median_price, p.max_price), (a, b, c));
    }
    let even = guard_over(&env, &[d, a, c, b].map(|x| (x, 7, 0))).unwrap();
    assert_eq!((even.median_price, even.max_price), (10_020, d));
    let odd = guard_over(&env, &[e, d, c, b, a].map(|x| (x, 7, 0))).unwrap();
    assert_eq!((odd.median_price, odd.fresh_feeds), (c, 5));
}

#[test]
fn every_scale_from_0_to_18_decimals_reads_the_same() {
    let env = Env::default();
    for decimals in [0, 2, 6, 7, 8, 14, 18] {
        let five = 5 * 10_i128.pow(decimals);
        let p = guard_over(&env, &[(five, decimals, 0)]).unwrap();
        assert_eq!(p.median_price, 50_000_000, "{decimals} decimals");
    }
}

#[test]
fn answers_that_make_no_sense_are_left_out() {
    let env = Env::default();
    let good = (10_000, 7, 0);
    for nonsense in [
        (0, 7, 0),
        (-10_000, 7, 0),
        (10_000, 19, 0),
        (1, 14, 0),       // rounds to zero
        (10_000, 7, 301), // stale by a second
        (10_000, 7, -1),  // from the future
    ] {
        assert!(guard_over(&env, &[nonsense]).is_none(), "{nonsense:?}");
        let p = guard_over(&env, &[nonsense, good]).unwrap();
        assert_eq!((p.fresh_feeds, p.total_feeds), (1, 2), "{nonsense:?}");
    }
    // On the edge it still counts, and the newest answer dates the price.
    let p = guard_over(&env, &[(10_000, 7, 300), (10_000, 7, 20), (10_000, 7, 90)]).unwrap();
    assert_eq!((p.fresh_feeds, p.timestamp), (3, NOW - 20));
}

#[test]
fn the_spread_limit_is_exact_and_cannot_overflow() {
    let env = Env::default();
    let spread = |max| guard_over(&env, &[(9_950, 7, 0), (10_000, 7, 0), (max, 7, 0)]);
    assert_eq!(spread(10_050).unwrap().spread_bps, 100);
    assert!(spread(10_051).is_none());
    // 2^32 bps would be zero if it were cut to 32 bits.
    let huge = 10_000 + (1_i128 << 32);
    assert!(guard_over(&env, &[(10_000, 7, 0), (10_000, 7, 0), (huge, 7, 0)]).is_none());
}

#[test]
fn using_the_price_pays_for_30_days_of_storage() {
    use soroban_sdk::testutils::storage::Instance as _;
    let env = Env::default();
    let h = Harness::setup(&env);
    let ttl = || env.as_contract(&h.guard_addr, || env.storage().instance().get_ttl());
    h.guard().check_and_get_price();
    assert_eq!(ttl(), 30 * 17_280);
    env.ledger().with_mut(|li| li.sequence_number += 2 * 17_280);
    h.guard().check_and_get_price();
    assert_eq!(ttl(), 30 * 17_280);
}

#[test]
fn a_price_that_is_not_positive_or_has_an_absurd_scale_is_refused() {
    let normalize = OracleGuardContract::normalize_price;
    for (price, decimals) in [(0, 7), (-1, 7), (0, 8), (1, 19)] {
        assert_eq!(
            normalize(price, decimals),
            Err(OracleError::InvalidConfig),
            "{price} with {decimals} decimals"
        );
    }
    assert_eq!(normalize(1, 7), Ok(1));
}
