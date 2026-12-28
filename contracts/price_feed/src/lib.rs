#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, Address, Env, Symbol, Vec,
};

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

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Updater,
    Decimals,
    BaseAsset,
    Assets,
    LatestPrice(Asset),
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
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriceUpdated {
    pub asset: Asset,
    pub price: i128,
    pub timestamp: u64,
}

#[contract]
pub struct PriceFeedContract;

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
        if caller != admin && caller != updater {
            return Err(FeedError::Unauthorized);
        }
        if price <= 0 {
            return Err(FeedError::InvalidPrice);
        }

        let record = PriceData { price, timestamp };
        env.storage()
            .persistent()
            .set(&DataKey::LatestPrice(asset.clone()), &record);

        let mut assets: Vec<Asset> = env
            .storage()
            .instance()
            .get(&DataKey::Assets)
            .unwrap_or_else(|| Vec::new(&env));
        if !assets.contains(&asset) {
            assets.push_back(asset.clone());
            env.storage().instance().set(&DataKey::Assets, &assets);
        }

        PriceUpdated {
            asset,
            price,
            timestamp,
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

    /// Returns the latest price record for an asset (SEP-40 lastprice).
    pub fn lastprice(env: Env, asset: Asset) -> Option<PriceData> {
        env.storage().persistent().get(&DataKey::LatestPrice(asset))
    }

    /// Returns the feed admin address.
    pub fn admin(env: Env) -> Result<Address, FeedError> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(FeedError::NotInitialized)
    }
}
