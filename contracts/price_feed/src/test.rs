use super::*;
use soroban_sdk::testutils::{Address as _, Ledger};

const PRICE_100: i128 = 1_000_000_000; // $100.00 (7 decimals)
const DAY: u64 = 86_400;

struct Harness<'a> {
    admin: Address,
    updater: Address,
    rwa_addr: Address,
    feed: PriceFeedContractClient<'a>,
}

impl<'a> Harness<'a> {
    fn setup(env: &'a Env) -> Self {
        env.mock_all_auths();
        env.ledger().set_timestamp(1_760_000_000);
        let (admin, updater) = (Address::generate(env), Address::generate(env));
        let feed = deploy(env, &admin, &updater, 7);
        let rwa_addr = Address::generate(env);
        let h = Self {
            admin,
            updater,
            rwa_addr,
            feed,
        };
        let asset = Asset::Stellar(h.rwa_addr.clone());
        h.feed
            .set_price(&h.updater, &asset, &PRICE_100, &env.ledger().timestamp());
        h
    }
}

fn deploy<'a>(
    env: &'a Env,
    admin: &Address,
    updater: &Address,
    decimals: u32,
) -> PriceFeedContractClient<'a> {
    let base = Asset::Other(Symbol::new(env, "USD"));
    let id = env.register(
        PriceFeedContract,
        (admin.clone(), updater.clone(), decimals, base),
    );
    PriceFeedContractClient::new(env, &id)
}

#[test]
fn sep40_interface_and_auth() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let asset = Asset::Stellar(h.rwa_addr.clone());

    assert_eq!(h.feed.decimals(), 7);
    assert_eq!(h.feed.assets().len(), 1);
    assert_eq!(h.feed.base(), Asset::Other(Symbol::new(&env, "USD")));

    let pd = h.feed.lastprice(&asset).unwrap();
    assert_eq!(pd.price, 1_000_000_000);

    // Unauthorized caller cannot update price
    let rando = Address::generate(&env);
    let res = h
        .feed
        .try_set_price(&rando, &asset, &1_000_000_000, &env.ledger().timestamp());
    assert_eq!(res, Err(Ok(FeedError::Unauthorized)));

    // Non-positive price rejected
    let res = h
        .feed
        .try_set_price(&h.updater, &asset, &0, &env.ledger().timestamp());
    assert_eq!(res, Err(Ok(FeedError::InvalidPrice)));
}

#[test]
fn set_updater_and_admin_view() {
    let env = Env::default();
    let h = Harness::setup(&env);
    assert_eq!(h.feed.admin(), h.admin);

    let new_updater = Address::generate(&env);
    h.feed.set_updater(&new_updater);

    let asset = Asset::Stellar(h.rwa_addr.clone());
    // Old updater now rejected
    assert_eq!(
        h.feed
            .try_set_price(&h.updater, &asset, &PRICE_100, &env.ledger().timestamp()),
        Err(Ok(FeedError::Unauthorized))
    );
    // New updater succeeds
    h.feed.set_price(
        &new_updater,
        &asset,
        &(PRICE_100 + 500),
        &env.ledger().timestamp(),
    );
    assert_eq!(h.feed.lastprice(&asset).unwrap().price, PRICE_100 + 500);
}

#[test]
fn negative_price_and_unknown_asset_returns_none() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let unknown = Asset::Other(Symbol::new(&env, "GOLD"));
    assert_eq!(h.feed.lastprice(&unknown), None);
    assert_eq!(
        h.feed
            .try_set_price(&h.admin, &unknown, &-100, &env.ledger().timestamp()),
        Err(Ok(FeedError::InvalidPrice))
    );
}

#[test]
#[should_panic(expected = "Error(Contract, #5)")]
fn more_than_18_decimals_is_refused() {
    let env = Env::default();
    let who = Address::generate(&env);
    deploy(&env, &who, &who, 19);
}

#[test]
fn an_attested_nav_accrues_by_the_second_and_stops_at_its_end() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let asset = Asset::Stellar(h.rwa_addr.clone());
    let start = env.ledger().timestamp();
    h.feed
        .attest_nav(&h.updater, &asset, &PRICE_100, &365, &(start + 2 * DAY));
    for (elapsed, price, stamped) in [
        (0, PRICE_100, 0),
        (DAY, PRICE_100 + 100_000, DAY), // 3.65% a year is 0.01% a day
        (2 * DAY, PRICE_100 + 200_000, 2 * DAY),
        (9 * DAY, PRICE_100 + 200_000, 2 * DAY), // over: the price ages like any other
    ] {
        env.ledger().set_timestamp(start + elapsed);
        let got = h.feed.lastprice(&asset).unwrap();
        assert_eq!((got.price, got.timestamp), (price, start + stamped));
    }
}

#[test]
fn nav_attestations_are_bounded_and_authorized() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let asset = Asset::Stellar(h.rwa_addr.clone());
    let now = env.ledger().timestamp();
    let feed = &h.feed;
    for (yield_bps, valid_until) in [
        (2_001, now + DAY),
        (400, now),
        (400, now + MAX_ATTESTATION_SECS + 1),
    ] {
        assert_eq!(
            feed.try_attest_nav(&h.updater, &asset, &PRICE_100, &yield_bps, &valid_until),
            Err(Ok(FeedError::InvalidAttestation))
        );
    }
    assert_eq!(
        feed.try_attest_nav(&h.updater, &asset, &0, &400, &(now + DAY)),
        Err(Ok(FeedError::InvalidPrice))
    );
    let stranger = Address::generate(&env);
    assert_eq!(
        feed.try_attest_nav(&stranger, &asset, &PRICE_100, &400, &(now + DAY)),
        Err(Ok(FeedError::Unauthorized))
    );

    feed.attest_nav(
        &h.updater,
        &asset,
        &PRICE_100,
        &2_000,
        &(now + MAX_ATTESTATION_SECS),
    );
    assert_eq!(feed.attestation(&asset).unwrap().yield_bps, 2_000);
    feed.set_price(&h.updater, &asset, &(PRICE_100 * 2), &now);
    assert_eq!(feed.attestation(&asset), None);
    assert_eq!(feed.lastprice(&asset).unwrap().price, PRICE_100 * 2);
}

#[test]
fn eighteen_decimals_fit_and_publishing_pays_for_30_days_of_storage() {
    use soroban_sdk::testutils::storage::{Instance as _, Persistent as _};
    let env = Env::default();
    let h = Harness::setup(&env);
    assert_eq!(deploy(&env, &h.admin, &h.updater, 18).decimals(), 18);

    let asset = Asset::Stellar(h.rwa_addr.clone());
    let publish = || {
        h.feed
            .set_price(&h.updater, &asset, &PRICE_100, &env.ledger().timestamp())
    };
    let ttls = || {
        env.as_contract(&h.feed.address, || {
            let price = DataKey::LatestPrice(asset.clone());
            (
                env.storage().instance().get_ttl(),
                env.storage().persistent().get_ttl(&price),
            )
        })
    };
    publish();
    assert_eq!(ttls(), (30 * 17_280, 30 * 17_280));
    env.ledger().with_mut(|li| li.sequence_number += 2 * 17_280);
    publish();
    assert_eq!(ttls(), (30 * 17_280, 30 * 17_280));
}
