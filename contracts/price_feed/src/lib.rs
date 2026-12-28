#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, Address, Env, Symbol, Vec,
};

pub const BPS_DENOMINATOR: i128 = 10_000;
pub const YEAR_SECS: i128 = 365 * 86_400;
pub const MAX_YIELD_BPS: u32 = 2_000; // 20% a year: a T-bill fund never needs more
pub const MAX_ATTESTATION_SECS: u64 = 45 * 86_400;

const DAY_LEDGERS: u32 = 17_280; // 5-second ledgers
const TTL_EXTEND_TO: u32 = 30 * DAY_LEDGERS;
const TTL_THRESHOLD: u32 = TTL_EXTEND_TO - DAY_LEDGERS;

/// SEP-40 compatible Asset enum.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Asset {
    Stellar(Address),
    Other(Symbol),
}

/// SEP-40 compatible PriceData record.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriceData {
    pub price: i128,
    pub timestamp: u64,
}

/// What a Treasury fund can honestly say on a Friday about the price on Sunday: the NAV it
/// struck, the yield its bills accrue, and the moment after which nobody should rely on it.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NavAttestation {
    pub nav: i128,
    pub yield_bps: u32,
    pub as_of: u64,
    pub valid_until: u64,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Updater,
    Decimals,
    BaseAsset,
    Assets,
    LatestPrice(Asset),
    Nav(Asset),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum FeedError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    Unauthorized = 3,
    InvalidPrice = 4,
    InvalidDecimals = 5,
    InvalidAttestation = 6,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriceUpdated {
    pub asset: Asset,
    pub price: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NavAttested {
    pub asset: Asset,
    pub nav: i128,
    pub yield_bps: u32,
    pub as_of: u64,
    pub valid_until: u64,
}

#[contract]
pub struct PriceFeedContract;

impl PriceFeedContract {
    fn authorize(env: &Env, caller: &Address) -> Result<(), FeedError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(FeedError::NotInitialized)?;
        let updater: Address = env
            .storage()
            .instance()
            .get(&DataKey::Updater)
            .ok_or(FeedError::NotInitialized)?;
        caller.require_auth();
        if *caller != admin && *caller != updater {
            return Err(FeedError::Unauthorized);
        }
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        Ok(())
    }

    fn list_asset(env: &Env, asset: &Asset) {
        let mut assets = Self::assets(env.clone());
        if !assets.contains(asset) {
            assets.push_back(asset.clone());
            env.storage().instance().set(&DataKey::Assets, &assets);
        }
    }
}

#[contractimpl]
impl PriceFeedContract {
    /// Initialize a SEP-40 compatible price feed contract.
    pub fn initialize(
        env: Env,
        admin: Address,
        updater: Address,
        decimals: u32,
        base_asset: Asset,
    ) -> Result<(), FeedError> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(FeedError::AlreadyInitialized);
        }
        if decimals > 18 {
            return Err(FeedError::InvalidDecimals);
        }
        admin.require_auth();

        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Updater, &updater);
        env.storage().instance().set(&DataKey::Decimals, &decimals);
        env.storage()
            .instance()
            .set(&DataKey::BaseAsset, &base_asset);
        let assets: Vec<Asset> = Vec::new(&env);
        env.storage().instance().set(&DataKey::Assets, &assets);
        Ok(())
    }

    /// Update the latest price for an asset. Authorized for admin or designated updater.
    pub fn set_price(
        env: Env,
        caller: Address,
        asset: Asset,
        price: i128,
        timestamp: u64,
    ) -> Result<(), FeedError> {
        Self::authorize(&env, &caller)?;
        if price <= 0 {
            return Err(FeedError::InvalidPrice);
        }

        let key = DataKey::LatestPrice(asset.clone());
        let storage = env.storage().persistent();
        storage.set(&key, &PriceData { price, timestamp });
        storage.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        storage.remove(&DataKey::Nav(asset.clone())); // a spot price replaces an attestation
        Self::list_asset(&env, &asset);

        PriceUpdated {
            asset,
            price,
            timestamp,
        }
        .publish(&env);

        Ok(())
    }

    /// Attest a NAV that keeps accruing its yield until valid_until. Funds strike NAV on business
    /// days only, so a plain "last price" is stale exactly when a weekend exit needs it.
    pub fn attest_nav(
        env: Env,
        caller: Address,
        asset: Asset,
        nav: i128,
        yield_bps: u32,
        valid_until: u64,
    ) -> Result<(), FeedError> {
        Self::authorize(&env, &caller)?;
        let as_of = env.ledger().timestamp();
        if nav <= 0 {
            return Err(FeedError::InvalidPrice);
        }
        if yield_bps > MAX_YIELD_BPS
            || valid_until <= as_of
            || valid_until - as_of > MAX_ATTESTATION_SECS
        {
            return Err(FeedError::InvalidAttestation);
        }

        let key = DataKey::Nav(asset.clone());
        let attestation = NavAttestation {
            nav,
            yield_bps,
            as_of,
            valid_until,
        };
        env.storage().persistent().set(&key, &attestation);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        Self::list_asset(&env, &asset);

        NavAttested {
            asset,
            nav,
            yield_bps,
            as_of,
            valid_until,
        }
        .publish(&env);
        Ok(())
    }

    /// Update the authorized price updater address (admin only).
    pub fn set_updater(env: Env, new_updater: Address) -> Result<(), FeedError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(FeedError::NotInitialized)?;
        admin.require_auth();
        env.storage()
            .instance()
            .set(&DataKey::Updater, &new_updater);
        Ok(())
    }

    // --- SEP-40 Read Interface ---

    /// Returns the base asset the prices are denominated in.
    pub fn base(env: Env) -> Result<Asset, FeedError> {
        env.storage()
            .instance()
            .get(&DataKey::BaseAsset)
            .ok_or(FeedError::NotInitialized)
    }

    /// Returns all assets supported by this feed.
    pub fn assets(env: Env) -> Vec<Asset> {
        env.storage()
            .instance()
            .get(&DataKey::Assets)
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Returns the number of decimals used for prices on this feed.
    pub fn decimals(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::Decimals)
            .unwrap_or(7)
    }

    /// Returns the latest price record for an asset (SEP-40 lastprice). Under an attestation the
    /// NAV accrues to the current second; after valid_until it stops, keeps that timestamp, and
    /// goes stale for every consumer that checks freshness.
    pub fn lastprice(env: Env, asset: Asset) -> Option<PriceData> {
        let Some(a) = Self::attestation(env.clone(), asset.clone()) else {
            return env.storage().persistent().get(&DataKey::LatestPrice(asset));
        };
        let timestamp = env.ledger().timestamp().min(a.valid_until);
        let elapsed = timestamp.saturating_sub(a.as_of) as i128;
        let accrued = a
            .nav
            .checked_mul(a.yield_bps as i128)?
            .checked_mul(elapsed)?
            / (BPS_DENOMINATOR * YEAR_SECS);
        Some(PriceData {
            price: a.nav.checked_add(accrued)?,
            timestamp,
        })
    }

    /// The attestation behind lastprice, if the asset is priced by one.
    pub fn attestation(env: Env, asset: Asset) -> Option<NavAttestation> {
        env.storage().persistent().get(&DataKey::Nav(asset))
    }

    /// Returns the feed admin address.
    pub fn admin(env: Env) -> Result<Address, FeedError> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(FeedError::NotInitialized)
    }
}
