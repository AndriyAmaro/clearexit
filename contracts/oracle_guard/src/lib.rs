#![no_std]

use soroban_sdk::{
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype, Address,
    Env, Symbol, Vec,
};

pub const TARGET_DECIMALS: u32 = 7;
pub const BPS_DENOMINATOR: i128 = 10_000;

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

/// Client interface for any SEP-40 compatible price feed (Reflector, Pyth/RedStone adapter, or PriceFeedContract).
#[contractclient(name = "Sep40FeedClient")]
#[allow(dead_code)]
pub trait Sep40Feed {
    fn decimals(env: Env) -> u32;
    fn lastprice(env: Env, asset: Asset) -> Option<PriceData>;
}

/// Validated multi-oracle median price snapshot.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SafePrice {
    pub median_price: i128,
    pub min_price: i128,
    pub max_price: i128,
    pub spread_bps: u32,
    pub fresh_feeds: u32,
    pub total_feeds: u32,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GuardConfig {
    pub admin: Address,
    pub pending_admin: Option<Address>,
    pub asset: Asset,
    pub feeds: Vec<Address>,
    pub quorum: u32,
    pub max_age_sec: u64,
    pub max_deviation_bps: u32,
    pub circuit_breaker_tripped: bool,
    pub trip_reason: u32,
    pub last_tripped_at: u64,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    PendingAdmin,
    Asset,
    Feeds,
    Quorum,
    MaxAgeSec,
    MaxDeviationBps,
    BreakerTripped,
    TripReason,
    LastTrippedAt,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum OracleError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    Unauthorized = 3,
    InvalidConfig = 4,
    CircuitBreakerActive = 5,
    StaleOrInsufficientFeeds = 6,
    OracleDeviationExceeded = 7,
    MathOverflow = 8,
    NoPendingAdmin = 9,
}

pub const REASON_NONE: u32 = 0;
pub const REASON_STALE_OR_INSUFFICIENT: u32 = 1;
pub const REASON_DEVIATION_EXCEEDED: u32 = 2;
pub const REASON_MANUAL_TRIP: u32 = 3;

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircuitBreakerTripped {
    pub reason: u32,
    pub fresh_feeds: u32,
    pub spread_bps: u32,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircuitBreakerReset {
    pub median_price: i128,
    pub spread_bps: u32,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminProposed {
    pub current_admin: Address,
    pub pending_admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminTransferred {
    pub previous_admin: Address,
    pub new_admin: Address,
}

#[contract]
pub struct OracleGuardContract;

impl OracleGuardContract {
    fn normalize_price(price: i128, feed_decimals: u32) -> Result<i128, OracleError> {
        if price <= 0 || feed_decimals > 18 {
            return Err(OracleError::InvalidConfig);
        }
        if feed_decimals == TARGET_DECIMALS {
            return Ok(price);
        }
        if feed_decimals > TARGET_DECIMALS {
            let diff = feed_decimals - TARGET_DECIMALS;
            let factor = 10_i128.checked_pow(diff).ok_or(OracleError::MathOverflow)?;
            price.checked_div(factor).ok_or(OracleError::MathOverflow)
        } else {
            let diff = TARGET_DECIMALS - feed_decimals;
            let factor = 10_i128.checked_pow(diff).ok_or(OracleError::MathOverflow)?;
            price.checked_mul(factor).ok_or(OracleError::MathOverflow)
        }
    }

    fn evaluate_feeds(env: &Env) -> Result<SafePrice, (OracleError, u32, u32)> {
        let asset: Asset = env.storage().instance().get(&DataKey::Asset).ok_or((
            OracleError::NotInitialized,
            0,
            0,
        ))?;
        let feeds: Vec<Address> = env.storage().instance().get(&DataKey::Feeds).ok_or((
            OracleError::NotInitialized,
            0,
            0,
        ))?;
        let quorum: u32 = env.storage().instance().get(&DataKey::Quorum).ok_or((
            OracleError::NotInitialized,
            0,
            0,
        ))?;
        let max_age_sec: u64 = env.storage().instance().get(&DataKey::MaxAgeSec).ok_or((
            OracleError::NotInitialized,
            0,
            0,
        ))?;
        let max_deviation_bps: u32 = env
            .storage()
            .instance()
            .get(&DataKey::MaxDeviationBps)
            .ok_or((OracleError::NotInitialized, 0, 0))?;

        let now = env.ledger().timestamp();
        let total_feeds = feeds.len();
        let mut valid_prices: Vec<i128> = Vec::new(env);
        let mut latest_ts: u64 = 0;

        for feed_addr in feeds.iter() {
            // A feed that traps (archived, upgraded, broken) is one feed missing, not an outage:
            // the quorum decides whether the others are enough.
            let client = Sep40FeedClient::new(env, &feed_addr);
            if let Ok(Ok(Some(pd))) = client.try_lastprice(&asset) {
                if pd.price <= 0 {
                    continue;
                }
                if now < pd.timestamp || now - pd.timestamp > max_age_sec {
                    continue;
                }
                let Ok(Ok(decimals)) = client.try_decimals() else {
                    continue;
                };
                if let Ok(norm) = Self::normalize_price(pd.price, decimals) {
                    if norm > 0 {
                        valid_prices.push_back(norm);
                        if pd.timestamp > latest_ts {
                            latest_ts = pd.timestamp;
                        }
                    }
                }
            }
        }

        let fresh_feeds = valid_prices.len();
        if fresh_feeds < quorum {
            return Err((OracleError::StaleOrInsufficientFeeds, fresh_feeds, 0));
        }

        // Insertion sort small Vec<i128> in-place.
        for i in 1..fresh_feeds {
            let key = valid_prices.get(i).unwrap();
            let mut j = i;
            while j > 0 {
                let prev = valid_prices.get(j - 1).unwrap();
                if prev > key {
                    valid_prices.set(j, prev);
                    j -= 1;
                } else {
                    break;
                }
            }
            valid_prices.set(j, key);
        }

        let min_price = valid_prices.get(0).unwrap();
        let max_price = valid_prices.get(fresh_feeds - 1).unwrap();
        let median_price = if fresh_feeds % 2 == 1 {
            valid_prices.get(fresh_feeds / 2).unwrap()
        } else {
            let lo = valid_prices.get(fresh_feeds / 2 - 1).unwrap();
            let hi = valid_prices.get(fresh_feeds / 2).unwrap();
            lo.checked_add(hi)
                .ok_or((OracleError::MathOverflow, fresh_feeds, 0))?
                .checked_div(2)
                .ok_or((OracleError::MathOverflow, fresh_feeds, 0))?
        };

        if median_price <= 0 {
            return Err((OracleError::StaleOrInsufficientFeeds, fresh_feeds, 0));
        }

        let diff =
            max_price
                .checked_sub(min_price)
                .ok_or((OracleError::MathOverflow, fresh_feeds, 0))?;
        let spread_i128 = diff
            .checked_mul(BPS_DENOMINATOR)
            .ok_or((OracleError::MathOverflow, fresh_feeds, 0))?
            .checked_div(median_price)
            .ok_or((OracleError::MathOverflow, fresh_feeds, 0))?;
        let spread_bps: u32 = if spread_i128 > u32::MAX as i128 {
            u32::MAX
        } else {
            spread_i128 as u32
        };

        if spread_bps > max_deviation_bps {
            return Err((
                OracleError::OracleDeviationExceeded,
                fresh_feeds,
                spread_bps,
            ));
        }

        Ok(SafePrice {
            median_price,
            min_price,
            max_price,
            spread_bps,
            fresh_feeds,
            total_feeds,
            timestamp: latest_ts,
        })
    }
}

#[contractimpl]
impl OracleGuardContract {
    /// Initialize the multi-oracle guard with independent SEP-40 feed addresses.
    pub fn initialize(
        env: Env,
        admin: Address,
        asset: Asset,
        feeds: Vec<Address>,
        quorum: u32,
        max_age_sec: u64,
        max_deviation_bps: u32,
    ) -> Result<(), OracleError> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(OracleError::AlreadyInitialized);
        }
        if feeds.is_empty() || quorum == 0 || quorum > feeds.len() || max_age_sec == 0 {
            return Err(OracleError::InvalidConfig);
        }
        for (i, feed) in feeds.iter().enumerate() {
            if feeds.first_index_of(&feed) != Some(i as u32) {
                return Err(OracleError::InvalidConfig); // one provider must not vote twice
            }
        }
        if max_deviation_bps == 0 || max_deviation_bps > 5_000 {
            return Err(OracleError::InvalidConfig);
        }
        admin.require_auth();

        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Asset, &asset);
        env.storage().instance().set(&DataKey::Feeds, &feeds);
        env.storage().instance().set(&DataKey::Quorum, &quorum);
        env.storage()
            .instance()
            .set(&DataKey::MaxAgeSec, &max_age_sec);
        env.storage()
            .instance()
            .set(&DataKey::MaxDeviationBps, &max_deviation_bps);
        env.storage()
            .instance()
            .set(&DataKey::BreakerTripped, &false);
        env.storage()
            .instance()
            .set(&DataKey::TripReason, &REASON_NONE);
        env.storage().instance().set(&DataKey::LastTrippedAt, &0u64);
        Ok(())
    }

    /// Read-only query returning the validated median price, or an error if feeds are stale,
    /// deviated beyond max_deviation_bps, or the circuit breaker is active.
    pub fn get_safe_price(env: Env) -> Result<SafePrice, OracleError> {
        let tripped: bool = env
            .storage()
            .instance()
            .get(&DataKey::BreakerTripped)
            .ok_or(OracleError::NotInitialized)?;
        if tripped {
            return Err(OracleError::CircuitBreakerActive);
        }
        Self::evaluate_feeds(&env).map_err(|(e, _, _)| e)
    }

    /// Called by ClearExit Vault during redemptions. Enforces breaker + freshness + deviation.
    pub fn check_and_get_price(env: Env) -> Result<SafePrice, OracleError> {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        Self::get_safe_price(env)
    }

    /// Permissionless circuit-breaker latch: evaluates all feeds and, if stale/insufficient or
    /// deviated beyond max_deviation_bps, persists circuit_breaker_tripped = true and emits
    /// CircuitBreakerTripped. Returns true if tripped, false if feeds are healthy.
    pub fn evaluate_and_trip(env: Env) -> Result<bool, OracleError> {
        let already: bool = env
            .storage()
            .instance()
            .get(&DataKey::BreakerTripped)
            .ok_or(OracleError::NotInitialized)?;
        if already {
            return Ok(true);
        }

        match Self::evaluate_feeds(&env) {
            Ok(_) => Ok(false),
            Err((err, fresh_feeds, spread_bps)) => {
                let reason = match err {
                    OracleError::StaleOrInsufficientFeeds => REASON_STALE_OR_INSUFFICIENT,
                    OracleError::OracleDeviationExceeded => REASON_DEVIATION_EXCEEDED,
                    _ => REASON_STALE_OR_INSUFFICIENT,
                };
                let now = env.ledger().timestamp();
                env.storage()
                    .instance()
                    .set(&DataKey::BreakerTripped, &true);
                env.storage().instance().set(&DataKey::TripReason, &reason);
                env.storage().instance().set(&DataKey::LastTrippedAt, &now);

                CircuitBreakerTripped {
                    reason,
                    fresh_feeds,
                    spread_bps,
                    timestamp: now,
                }
                .publish(&env);

                Ok(true)
            }
        }
    }

    /// Emergency manual trip by admin.
    pub fn manual_trip(env: Env) -> Result<(), OracleError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(OracleError::NotInitialized)?;
        admin.require_auth();

        let now = env.ledger().timestamp();
        env.storage()
            .instance()
            .set(&DataKey::BreakerTripped, &true);
        env.storage()
            .instance()
            .set(&DataKey::TripReason, &REASON_MANUAL_TRIP);
        env.storage().instance().set(&DataKey::LastTrippedAt, &now);

        CircuitBreakerTripped {
            reason: REASON_MANUAL_TRIP,
            fresh_feeds: 0,
            spread_bps: 0,
            timestamp: now,
        }
        .publish(&env);

        Ok(())
    }

    /// Reset circuit breaker (admin only). Refuses to reset unless all feeds are currently healthy.
    pub fn reset_circuit_breaker(env: Env) -> Result<SafePrice, OracleError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(OracleError::NotInitialized)?;
        admin.require_auth();

        let safe = Self::evaluate_feeds(&env).map_err(|(e, _, _)| e)?;
        env.storage()
            .instance()
            .set(&DataKey::BreakerTripped, &false);
        env.storage()
            .instance()
            .set(&DataKey::TripReason, &REASON_NONE);

        CircuitBreakerReset {
            median_price: safe.median_price,
            spread_bps: safe.spread_bps,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(safe)
    }

    /// Step 1 of 2-step admin transfer.
    pub fn propose_admin(env: Env, new_admin: Address) -> Result<(), OracleError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(OracleError::NotInitialized)?;
        admin.require_auth();

        env.storage()
            .instance()
            .set(&DataKey::PendingAdmin, &new_admin);
        AdminProposed {
            current_admin: admin,
            pending_admin: new_admin,
        }
        .publish(&env);
        Ok(())
    }

    /// Step 2 of 2-step admin transfer.
    pub fn accept_admin(env: Env) -> Result<(), OracleError> {
        let current_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(OracleError::NotInitialized)?;
        let pending: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .ok_or(OracleError::NoPendingAdmin)?;
        pending.require_auth();

        env.storage().instance().set(&DataKey::Admin, &pending);
        env.storage().instance().remove(&DataKey::PendingAdmin);
        AdminTransferred {
            previous_admin: current_admin,
            new_admin: pending,
        }
        .publish(&env);
        Ok(())
    }

    /// Read full guard configuration and circuit breaker status.
    pub fn get_config(env: Env) -> Result<GuardConfig, OracleError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(OracleError::NotInitialized)?;
        let pending_admin: Option<Address> = env.storage().instance().get(&DataKey::PendingAdmin);
        let asset: Asset = env
            .storage()
            .instance()
            .get(&DataKey::Asset)
            .ok_or(OracleError::NotInitialized)?;
        let feeds: Vec<Address> = env
            .storage()
            .instance()
            .get(&DataKey::Feeds)
            .ok_or(OracleError::NotInitialized)?;
        let quorum: u32 = env
            .storage()
            .instance()
            .get(&DataKey::Quorum)
            .ok_or(OracleError::NotInitialized)?;
        let max_age_sec: u64 = env
            .storage()
            .instance()
            .get(&DataKey::MaxAgeSec)
            .ok_or(OracleError::NotInitialized)?;
        let max_deviation_bps: u32 = env
            .storage()
            .instance()
            .get(&DataKey::MaxDeviationBps)
            .ok_or(OracleError::NotInitialized)?;
        let circuit_breaker_tripped: bool = env
            .storage()
            .instance()
            .get(&DataKey::BreakerTripped)
            .unwrap_or(false);
        let trip_reason: u32 = env
            .storage()
            .instance()
            .get(&DataKey::TripReason)
            .unwrap_or(REASON_NONE);
        let last_tripped_at: u64 = env
            .storage()
            .instance()
            .get(&DataKey::LastTrippedAt)
            .unwrap_or(0);

        Ok(GuardConfig {
            admin,
            pending_admin,
            asset,
            feeds,
            quorum,
            max_age_sec,
            max_deviation_bps,
            circuit_breaker_tripped,
            trip_reason,
            last_tripped_at,
        })
    }
}
