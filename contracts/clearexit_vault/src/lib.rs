#![allow(clippy::too_many_arguments)]
#![no_std]

use soroban_sdk::{
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype, token,
    Address, Env, MuxedAddress, I256,
};

/// Cash and prices have the 7 decimals of every classic Stellar asset. The RWA has whatever its
/// issuer chose, up to 18, and a price is always for one whole share of it.
pub const CASH_DECIMALS: u32 = 7;
pub const MAX_RWA_DECIMALS: u32 = 18;
pub const BPS_DENOMINATOR: i128 = 10_000;
pub const MAX_FEE_BPS: u32 = 500; // 5.00%
pub const MAX_QUARANTINE_BPS: u32 = 5_000; // 50.00%
pub const MAX_MIN_LIQUIDITY_BPS: u32 = 5_000; // 50.00%
pub const MIN_DEPOSIT_USDC: i128 = 10_000; // 0.001 tUSDC (7 decimals)

/// The fee rate is kept with 12 decimals, so that small steps are not rounded away.
pub const RATE_ONE: i128 = 1_000_000_000_000; // 100%
const RATE_PER_BPS: i128 = RATE_ONE / BPS_DENOMINATOR;
const RATE_PER_PPM: i128 = RATE_ONE / 1_000_000;
/// The rate moves between a half and four times fee_bps, and never above MAX_FEE_BPS.
pub const RATE_FLOOR_DIVISOR: i128 = 2;
pub const RATE_CAP_MULTIPLE: i128 = 4;
/// One part in two of every fee waits for whoever brings cash back.
pub const DESK_DIVISOR: i128 = 2;
const DAY_SECS: i128 = 86_400;
/// From the lowest rate to the highest is three doublings, so more of them change nothing.
const MAX_DOUBLINGS: i128 = 3 * RATE_ONE;
const LN_2: i128 = 693_147_180_560; // over RATE_ONE

const DAY_LEDGERS: u32 = 17_280; // 5-second ledgers
const TTL_EXTEND_TO: u32 = 30 * DAY_LEDGERS;
const TTL_THRESHOLD: u32 = TTL_EXTEND_TO - DAY_LEDGERS;

/// Matches OracleGuardContract::SafePrice wire format.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SafePrice {
    pub median_price: i128,
    pub anchor_price: i128,
    pub min_price: i128,
    pub max_price: i128,
    pub spread_bps: u32,
    pub fresh_feeds: u32,
    pub total_feeds: u32,
    pub timestamp: u64,
}

#[contractclient(name = "OracleGuardClient")]
#[allow(dead_code)]
pub trait OracleGuardInterface {
    fn check_and_get_price(env: Env) -> SafePrice;
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingParams {
    pub fee_bps: u32,
    pub quarantine_bps: u32,
    pub min_liquidity_bps: u32,
    pub execute_after: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClawbackDelta {
    pub rwa_shortfall: i128,
    pub usdc_shortfall: i128,
    pub quarantined_now: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClawbackSummary {
    pub total_clawback_loss_rwa: i128,
    pub total_clawback_loss_usdc: i128,
    pub clawback_events_count: u32,
    pub quarantined: bool,
    pub quarantine_bps: u32,
    pub unreconciled_rwa_shortfall: i128,
    pub unreconciled_usdc_shortfall: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RedeemPreview {
    pub rwa_in: i128,
    pub oracle_price: i128,
    pub gross_usdc: i128,
    pub fee_usdc: i128,
    pub net_usdc: i128,
    /// USDC that can leave right now without breaching the reserve floor.
    pub available_usdc: i128,
    pub executable: bool,
}

/// The fee the vault has learned, from the last time its mix of cash and RWA changed.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LearnedRate {
    /// RATE_ONE is 100%.
    pub rate: i128,
    /// 10,000: the pool is all RWA. 0: half and half. -10,000: all cash.
    pub imbalance_bps: i128,
    pub since: u64,
}

/// What liquidity costs right now. Rates in parts per million: 2,500 is 0.25%.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Liquidity {
    pub fee_ppm: u32,
    pub fee_min_ppm: u32,
    pub fee_max_ppm: u32,
    /// Above zero the fee is climbing, below zero it is falling.
    pub imbalance_bps: i32,
    pub since: u64,
    /// What a desk earns on the cash it brings, while desk_pot lasts.
    pub desk_reward_ppm: u32,
    pub desk_pot: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlePreview {
    pub rwa_out: i128,
    pub oracle_price: i128,
    /// Already without the reward.
    pub usdc_in: i128,
    pub reward: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WithdrawPreview {
    pub shares: i128,
    pub usdc_out: i128,
    pub rwa_out: i128,
    pub total_shares: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultState {
    pub admin: Address,
    pub pending_admin: Option<Address>,
    pub rwa_token: Address,
    pub usdc_token: Address,
    pub oracle_guard: Address,
    pub booked_usdc: i128,
    pub booked_rwa: i128,
    pub escrow_rwa: i128,
    pub desk_pot: i128,
    pub actual_usdc: i128,
    pub actual_rwa: i128,
    pub total_shares: i128,
    pub total_fees_usdc: i128,
    pub total_redeemed_rwa: i128,
    pub total_redeemed_usdc: i128,
    pub total_clawback_loss_rwa: i128,
    pub total_clawback_loss_usdc: i128,
    pub clawback_events_count: u32,
    pub fee_bps: u32,
    pub quarantine_bps: u32,
    pub min_liquidity_bps: u32,
    pub timelock_sec: u64,
    pub paused: bool,
    pub quarantined: bool,
    pub has_pending_params: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InvariantReport {
    pub usdc_solvent: bool,
    pub rwa_solvent: bool,
    pub non_negative_books: bool,
    pub no_unreconciled_clawback: bool,
    pub no_orphaned_value: bool,
    pub all_hold: bool,
}

/// An exited LP's stake in the escrowed RWA the token would not deliver to it.
/// Held in shares so that a later clawback is spread over everyone still exposed to it.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RwaClaim {
    pub shares: i128,
    /// A claim from before a total wipe of the escrow is worth nothing afterwards.
    pub epoch: u32,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    PendingAdmin,
    RwaToken,
    UsdcToken,
    OracleGuard,
    BookedUsdc,
    BookedRwa,
    TotalShares,
    Shares(Address),
    TotalFeesUsdc,
    TotalRedeemedRwa,
    TotalRedeemedUsdc,
    TotalClawbackLossRwa,
    TotalClawbackLossUsdc,
    ClawbackSinceResetRwa,
    ClawbackSinceResetUsdc,
    ClawbackEventsCount,
    EscrowRwa,
    TotalClaimShares,
    ClaimEpoch,
    Claim(Address),
    FeeBps,
    QuarantineBps,
    MinLiquidityBps,
    TimelockSec,
    Paused,
    Quarantined,
    PendingParams,
    LearnedRate,
    DeskPot,
    RwaUnit,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum VaultError {
    NotInitialized = 2,
    Unauthorized = 3,
    InvalidConfig = 4,
    InvalidAmount = 5,
    VaultPaused = 6,
    VaultQuarantined = 7,
    InsufficientLiquidity = 8,
    SlippageExceeded = 9,
    InsufficientShares = 10,
    InsufficientRwaBalance = 11,
    TimelockNotElapsed = 12,
    NoPendingParams = 13,
    NoPendingAdmin = 14,
    MathOverflow = 15,
    UnexpectedTransferDelta = 16,
    MinDepositNotMet = 17,
    NoClaim = 18,
    PoolWiped = 19,
    /// The oracle guard has no safe price to give right now.
    OracleUnavailable = 20,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Deposited {
    pub lp: Address,
    pub usdc_in: i128,
    pub shares_minted: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Withdrawn {
    pub lp: Address,
    pub shares_burned: i128,
    pub usdc_out: i128,
    pub rwa_out: i128,
    /// RWA owed to the LP but not delivered: collect with claim_rwa or redeem_claim.
    pub rwa_claimed: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClaimDelivered {
    pub owner: Address,
    pub to: Address,
    pub rwa_out: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Redeemed {
    pub from: Address,
    pub to: Address,
    pub muxed_id: Option<u64>,
    pub rwa_in: i128,
    pub usdc_out: i128,
    pub fee_usdc: i128,
    /// The part of the fee set aside for desks. The rest is the LPs'.
    pub to_desks: i128,
    pub oracle_price: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RwaSettled {
    pub settler: Address,
    pub rwa_out: i128,
    pub usdc_in: i128,
    /// Paid by earlier fees, not by the LPs: the pool got usdc_in + reward.
    pub reward: i128,
    pub oracle_price: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClawbackReconciled {
    pub asset: Address,
    pub expected: i128,
    pub actual: i128,
    pub shortfall: i128,
    pub quarantined: bool,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParamsProposed {
    pub fee_bps: u32,
    pub quarantine_bps: u32,
    pub min_liquidity_bps: u32,
    pub execute_after: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParamsExecuted {
    pub fee_bps: u32,
    pub quarantine_bps: u32,
    pub min_liquidity_bps: u32,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PauseUpdated {
    pub paused: bool,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuarantineCleared {
    pub timestamp: u64,
}

#[contract]
pub struct ClearExitVaultContract;

impl ClearExitVaultContract {
    fn get_admin(env: &Env) -> Result<Address, VaultError> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(VaultError::NotInitialized)
    }

    fn get_rwa_token(env: &Env) -> Result<Address, VaultError> {
        env.storage()
            .instance()
            .get(&DataKey::RwaToken)
            .ok_or(VaultError::NotInitialized)
    }

    fn get_usdc_token(env: &Env) -> Result<Address, VaultError> {
        env.storage()
            .instance()
            .get(&DataKey::UsdcToken)
            .ok_or(VaultError::NotInitialized)
    }

    fn get_oracle_guard(env: &Env) -> Result<Address, VaultError> {
        env.storage()
            .instance()
            .get(&DataKey::OracleGuard)
            .ok_or(VaultError::NotInitialized)
    }

    fn booked_usdc(env: &Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::BookedUsdc)
            .unwrap_or(0)
    }

    fn booked_rwa(env: &Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::BookedRwa)
            .unwrap_or(0)
    }

    fn total_shares(env: &Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::TotalShares)
            .unwrap_or(0)
    }

    fn lp_shares(env: &Env, lp: &Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::Shares(lp.clone()))
            .unwrap_or(0)
    }

    fn is_paused(env: &Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
    }

    fn is_quarantined(env: &Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Quarantined)
            .unwrap_or(false)
    }

    fn validate_params(
        fee_bps: u32,
        quarantine_bps: u32,
        min_liquidity_bps: u32,
    ) -> Result<(), VaultError> {
        if fee_bps > MAX_FEE_BPS
            || quarantine_bps == 0
            || quarantine_bps > MAX_QUARANTINE_BPS
            || min_liquidity_bps > MAX_MIN_LIQUIDITY_BPS
        {
            return Err(VaultError::InvalidConfig);
        }
        Ok(())
    }

    fn amount(env: &Env, key: &DataKey) -> i128 {
        env.storage().instance().get(key).unwrap_or(0)
    }

    fn add_amount(env: &Env, key: &DataKey, delta: i128) -> Result<i128, VaultError> {
        let next = Self::amount(env, key)
            .checked_add(delta)
            .ok_or(VaultError::MathOverflow)?;
        env.storage().instance().set(key, &next);
        Ok(next)
    }

    /// a * b / c, rounded down. A big pool of a token with 18 decimals needs more than 128 bits
    /// halfway, and an exit must never fail for that.
    fn mul_div(env: &Env, a: i128, b: i128, c: i128) -> Result<i128, VaultError> {
        if c == 0 {
            return Err(VaultError::MathOverflow);
        }
        if let Some(product) = a.checked_mul(b) {
            return product.checked_div(c).ok_or(VaultError::MathOverflow);
        }
        let wide = |x| I256::from_i128(env, x);
        wide(a)
            .mul(&wide(b))
            .div(&wide(c))
            .to_i128()
            .ok_or(VaultError::MathOverflow)
    }

    /// One whole share of the RWA, in the units its token counts in.
    fn rwa_unit(env: &Env) -> Result<i128, VaultError> {
        env.storage()
            .instance()
            .get(&DataKey::RwaUnit)
            .ok_or(VaultError::NotInitialized)
    }

    /// What `rwa_amount` is worth in USDC, rounded down.
    fn value_of(env: &Env, rwa_amount: i128, price: i128) -> Result<i128, VaultError> {
        Self::mul_div(env, rwa_amount, price, Self::rwa_unit(env)?)
    }

    fn set_lp_shares(env: &Env, lp: &Address, shares: i128) {
        let key = DataKey::Shares(lp.clone());
        env.storage().persistent().set(&key, &shares);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    /// What the pool and the escrow own once `actual` is all the RWA the vault still holds:
    /// (pool, escrow). A clawback takes the same fraction from both; rounding falls on the pool.
    fn split_rwa(env: &Env, actual: i128) -> Result<(i128, i128), VaultError> {
        let pool = Self::booked_rwa(env);
        let escrow = Self::amount(env, &DataKey::EscrowRwa);
        let expected = pool.checked_add(escrow).ok_or(VaultError::MathOverflow)?;
        if actual >= expected {
            return Ok((pool, escrow));
        }
        let escrow_loss = Self::mul_div(env, expected - actual, escrow, expected)?;
        let escrow_left = escrow - escrow_loss;
        Ok((actual - escrow_left, escrow_left))
    }

    // --- The learned fee ---

    fn fee_bps(env: &Env) -> i128 {
        let fee: Option<u32> = env.storage().instance().get(&DataKey::FeeBps);
        fee.unwrap_or(30) as i128
    }

    fn rate_bounds(env: &Env) -> (i128, i128) {
        let center = Self::fee_bps(env) * RATE_PER_BPS;
        let cap = MAX_FEE_BPS as i128 * RATE_PER_BPS;
        (
            center / RATE_FLOOR_DIVISOR,
            (center * RATE_CAP_MULTIPLE).min(cap),
        )
    }

    fn learned(env: &Env) -> LearnedRate {
        env.storage()
            .instance()
            .get(&DataKey::LearnedRate)
            .unwrap_or(LearnedRate {
                rate: Self::fee_bps(env) * RATE_PER_BPS,
                imbalance_bps: 0,
                since: env.ledger().timestamp(),
            })
    }

    /// 2 to the power of `doublings`; both over RATE_ONE.
    fn two_to(doublings: i128) -> i128 {
        let x = doublings % RATE_ONE * LN_2 / RATE_ONE;
        let (mut term, mut sum) = (RATE_ONE, RATE_ONE);
        for n in 1..=12 {
            term = term * x / (RATE_ONE * n);
            sum += term;
        }
        sum << (doublings / RATE_ONE)
    }

    /// The fee of this moment. While the pool holds more RWA than cash it climbs, up to double in
    /// a day; while it holds more cash it falls at the same pace. Nobody sets it: a desk that
    /// finds the reward too small waits, and the wait is what raises it. The curve is exponential
    /// so that a day is a day: a thousand small trades move the fee no faster than one.
    fn current_rate(env: &Env) -> Result<i128, VaultError> {
        let last = Self::learned(env);
        let elapsed = env.ledger().timestamp().saturating_sub(last.since) as i128;
        let doublings = Self::mul_div(
            env,
            last.imbalance_bps.abs() * elapsed,
            RATE_ONE,
            BPS_DENOMINATOR * DAY_SECS,
        )?;
        let factor = Self::two_to(doublings.min(MAX_DOUBLINGS));
        let rate = if last.imbalance_bps > 0 {
            Self::mul_div(env, last.rate, factor, RATE_ONE)?
        } else {
            Self::mul_div(env, last.rate, RATE_ONE, factor)?
        };
        let (min, max) = Self::rate_bounds(env);
        Ok(rate.clamp(min, max))
    }

    /// Called whenever a trade or a deposit changed the mix. A withdrawal takes the same part of
    /// both sides, so it changes nothing here and needs no price.
    fn learn(env: &Env, price: i128) -> Result<(), VaultError> {
        let rate = Self::current_rate(env)?;
        let cash = Self::booked_usdc(env);
        let rwa = Self::value_of(env, Self::booked_rwa(env), price)?;
        let nav = cash.checked_add(rwa).ok_or(VaultError::MathOverflow)?;
        let imbalance_bps = if nav == 0 {
            0
        } else {
            Self::mul_div(env, rwa - cash, BPS_DENOMINATOR, nav)?
        };
        env.storage().instance().set(
            &DataKey::LearnedRate,
            &LearnedRate {
                rate,
                imbalance_bps,
                since: env.ledger().timestamp(),
            },
        );
        Ok(())
    }

    /// (USDC a desk pays, reward) for RWA worth `rwa_amount` at `price`. The reward comes out of
    /// fees already collected and stops when they run out.
    fn settlement(env: &Env, rwa_amount: i128, price: i128) -> Result<(i128, i128), VaultError> {
        let unit = Self::rwa_unit(env)?;
        let cost = rwa_amount
            .checked_mul(price)
            .and_then(|x| x.checked_add(unit - 1))
            .and_then(|x| x.checked_div(unit))
            .ok_or(VaultError::MathOverflow)?;
        let reward = Self::mul_div(env, cost, Self::current_rate(env)? / DESK_DIVISOR, RATE_ONE)?
            .min(Self::amount(env, &DataKey::DeskPot));
        Ok((cost - reward, reward))
    }

    /// Reconciles the token balances against the books. If an issuer clawed tokens back, the
    /// shortfall is absorbed proportionally (so every claim on the vault stays covered) and the
    /// vault is quarantined once cumulative losses reach quarantine_bps.
    fn internal_reconcile_clawback(env: &Env) -> Result<ClawbackDelta, VaultError> {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);

        let vault = env.current_contract_address();
        let rwa_addr = Self::get_rwa_token(env)?;
        let usdc_addr = Self::get_usdc_token(env)?;

        let expected_rwa = Self::booked_rwa(env)
            .checked_add(Self::amount(env, &DataKey::EscrowRwa))
            .ok_or(VaultError::MathOverflow)?;
        let actual_rwa = self_balance(env, &rwa_addr, &vault);
        if actual_rwa < expected_rwa {
            let (pool, escrow) = Self::split_rwa(env, actual_rwa)?;
            env.storage().instance().set(&DataKey::BookedRwa, &pool);
            env.storage().instance().set(&DataKey::EscrowRwa, &escrow);
            if escrow == 0 {
                // Whatever was claimed is gone: claims opened from here on start clean.
                let epoch = Self::claim_epoch(env).saturating_add(1);
                env.storage().instance().set(&DataKey::ClaimEpoch, &epoch);
                env.storage()
                    .instance()
                    .set(&DataKey::TotalClaimShares, &0_i128);
            }
            Self::record_loss(
                env,
                rwa_addr,
                expected_rwa,
                actual_rwa,
                DataKey::TotalClawbackLossRwa,
                DataKey::ClawbackSinceResetRwa,
            )?;
        }

        let booked_usdc = Self::booked_usdc(env);
        let expected_usdc = booked_usdc
            .checked_add(Self::amount(env, &DataKey::DeskPot))
            .ok_or(VaultError::MathOverflow)?;
        let actual_usdc = self_balance(env, &usdc_addr, &vault);
        if actual_usdc < expected_usdc {
            // The desks' pot is lost before the LPs lose anything.
            let pool = booked_usdc.min(actual_usdc);
            env.storage().instance().set(&DataKey::BookedUsdc, &pool);
            env.storage()
                .instance()
                .set(&DataKey::DeskPot, &(actual_usdc - pool));
            Self::record_loss(
                env,
                usdc_addr,
                expected_usdc,
                actual_usdc,
                DataKey::TotalClawbackLossUsdc,
                DataKey::ClawbackSinceResetUsdc,
            )?;
        }

        Ok(ClawbackDelta {
            rwa_shortfall: (expected_rwa - actual_rwa).max(0),
            usdc_shortfall: (expected_usdc - actual_usdc).max(0),
            quarantined_now: Self::is_quarantined(env),
        })
    }

    fn record_loss(
        env: &Env,
        asset: Address,
        expected: i128,
        actual: i128,
        total_key: DataKey,
        since_reset_key: DataKey,
    ) -> Result<(), VaultError> {
        let shortfall = expected - actual;
        Self::add_amount(env, &total_key, shortfall)?;
        let lost_before = Self::amount(env, &since_reset_key);
        let lost = Self::add_amount(env, &since_reset_key, shortfall)?;

        // Losses are measured against what the vault would hold had nothing been clawed back
        // since the last reset. Slicing a clawback does not dilute it, and neither do outflows.
        let baseline = expected
            .checked_add(lost_before)
            .ok_or(VaultError::MathOverflow)?;
        let threshold: u32 = env
            .storage()
            .instance()
            .get(&DataKey::QuarantineBps)
            .unwrap_or(500);
        if Self::mul_div(env, lost, BPS_DENOMINATOR, baseline)? >= threshold as i128 {
            env.storage().instance().set(&DataKey::Quarantined, &true);
        }

        let events: u32 = env
            .storage()
            .instance()
            .get(&DataKey::ClawbackEventsCount)
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&DataKey::ClawbackEventsCount, &events.saturating_add(1));

        ClawbackReconciled {
            asset,
            expected,
            actual,
            shortfall,
            quarantined: Self::is_quarantined(env),
            timestamp: env.ledger().timestamp(),
        }
        .publish(env);
        Ok(())
    }

    fn claim_epoch(env: &Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::ClaimEpoch)
            .unwrap_or(0)
    }

    fn claim_shares(env: &Env, owner: &Address) -> i128 {
        let claim: Option<RwaClaim> = env
            .storage()
            .persistent()
            .get(&DataKey::Claim(owner.clone()));
        match claim {
            Some(c) if c.epoch == Self::claim_epoch(env) => c.shares,
            _ => 0,
        }
    }

    fn open_claim(env: &Env, owner: &Address, rwa_amount: i128) -> Result<(), VaultError> {
        let escrow = Self::amount(env, &DataKey::EscrowRwa);
        let shares = if escrow == 0 {
            rwa_amount
        } else {
            Self::mul_div(
                env,
                rwa_amount,
                Self::amount(env, &DataKey::TotalClaimShares),
                escrow,
            )?
        };
        let claim = RwaClaim {
            shares: Self::claim_shares(env, owner)
                .checked_add(shares)
                .ok_or(VaultError::MathOverflow)?,
            epoch: Self::claim_epoch(env),
        };
        let key = DataKey::Claim(owner.clone());
        env.storage().persistent().set(&key, &claim);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        Self::add_amount(env, &DataKey::TotalClaimShares, shares)?;
        Self::add_amount(env, &DataKey::EscrowRwa, rwa_amount)?;
        Ok(())
    }

    /// Takes the owner's whole claim out of the escrow and returns the RWA it was worth.
    fn close_claim(env: &Env, owner: &Address) -> Result<i128, VaultError> {
        let shares = Self::claim_shares(env, owner);
        if shares == 0 {
            return Err(VaultError::NoClaim);
        }
        let rwa_amount = Self::mul_div(
            env,
            shares,
            Self::amount(env, &DataKey::EscrowRwa),
            Self::amount(env, &DataKey::TotalClaimShares),
        )?;
        env.storage()
            .persistent()
            .remove(&DataKey::Claim(owner.clone()));
        Self::add_amount(env, &DataKey::TotalClaimShares, -shares)?;
        Self::add_amount(env, &DataKey::EscrowRwa, -rwa_amount)?;
        Ok(rwa_amount)
    }

    /// USDC that may leave through redemptions without breaching the reserve floor.
    fn redeemable_usdc(env: &Env, usdc: i128, rwa: i128, price: i128) -> Result<i128, VaultError> {
        let floor_bps: u32 = env
            .storage()
            .instance()
            .get(&DataKey::MinLiquidityBps)
            .unwrap_or(0);
        let nav = Self::value_of(env, rwa, price)?
            .checked_add(usdc)
            .ok_or(VaultError::MathOverflow)?;
        let floor = Self::mul_div(env, nav, floor_bps as i128, BPS_DENOMINATOR)?;
        Ok((usdc - floor).max(0))
    }

    /// Every gate and every book entry of a redemption, for tokens arriving from a holder or
    /// already in escrow. Returns (net USDC to pay, fee, part of the fee for desks, oracle price).
    fn book_redemption(
        env: &Env,
        rwa_amount: i128,
        min_usdc_out: i128,
    ) -> Result<(i128, i128, i128, i128), VaultError> {
        if Self::is_paused(env) {
            return Err(VaultError::VaultPaused);
        }
        if Self::is_quarantined(env) {
            return Err(VaultError::VaultQuarantined);
        }
        if rwa_amount <= 0 || min_usdc_out < 0 {
            return Err(VaultError::InvalidAmount);
        }

        let (price, _) = Self::oracle_prices(env)?;
        let rate = Self::current_rate(env)?;
        let (_, fee_usdc, net_usdc) =
            Self::compute_redemption_amounts(env, rwa_amount, price, rate)?;
        let to_desks = fee_usdc / DESK_DIVISOR;
        if net_usdc < min_usdc_out {
            return Err(VaultError::SlippageExceeded);
        }
        let available =
            Self::redeemable_usdc(env, Self::booked_usdc(env), Self::booked_rwa(env), price)?;
        if net_usdc + to_desks > available {
            return Err(VaultError::InsufficientLiquidity);
        }

        Self::add_amount(env, &DataKey::BookedRwa, rwa_amount)?;
        Self::add_amount(env, &DataKey::BookedUsdc, -net_usdc - to_desks)?;
        Self::add_amount(env, &DataKey::DeskPot, to_desks)?;
        Self::add_amount(env, &DataKey::TotalFeesUsdc, fee_usdc)?;
        Self::add_amount(env, &DataKey::TotalRedeemedRwa, rwa_amount)?;
        Self::add_amount(env, &DataKey::TotalRedeemedUsdc, net_usdc)?;
        Self::learn(env, price)?;
        Ok((net_usdc, fee_usdc, to_desks, price))
    }

    /// Burns LP shares for their part of both assets. USDC is always paid. The RWA part is
    /// delivered if asked for and if the token allows it; otherwise it stays owed as a claim,
    /// so an allowlist or a freeze can delay the RWA leg but never cost the LP anything.
    fn exit(
        env: &Env,
        lp: Address,
        shares: i128,
        in_kind: bool,
    ) -> Result<(i128, i128), VaultError> {
        lp.require_auth();
        Self::internal_reconcile_clawback(env)?;

        if shares <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let user_shares = Self::lp_shares(env, &lp);
        if user_shares < shares {
            return Err(VaultError::InsufficientShares);
        }

        let total_shares = Self::total_shares(env);
        let mut usdc_out = Self::mul_div(env, shares, Self::booked_usdc(env), total_shares)?;
        let rwa_share = Self::mul_div(env, shares, Self::booked_rwa(env), total_shares)?;

        Self::add_amount(env, &DataKey::BookedUsdc, -usdc_out)?;
        if shares == total_shares {
            // No pool is left for a desk to refill, so the last LP takes the pot.
            let pot = Self::amount(env, &DataKey::DeskPot);
            Self::add_amount(env, &DataKey::DeskPot, -pot)?;
            usdc_out += pot;
        }
        Self::add_amount(env, &DataKey::BookedRwa, -rwa_share)?;
        Self::add_amount(env, &DataKey::TotalShares, -shares)?;
        Self::set_lp_shares(env, &lp, user_shares - shares);

        let vault = env.current_contract_address();
        if usdc_out != 0 {
            token::Client::new(env, &Self::get_usdc_token(env)?).transfer(&vault, &lp, &usdc_out);
        }
        let deliver = || -> Result<bool, VaultError> {
            let rwa = token::Client::new(env, &Self::get_rwa_token(env)?);
            Ok(matches!(
                rwa.try_transfer(&vault, &lp, &rwa_share),
                Ok(Ok(()))
            ))
        };
        let (rwa_out, rwa_claimed) = if rwa_share == 0 {
            (0, 0)
        } else if in_kind && deliver()? {
            (rwa_share, 0)
        } else {
            Self::open_claim(env, &lp, rwa_share)?;
            (0, rwa_share)
        };

        Withdrawn {
            lp,
            shares_burned: shares,
            usdc_out,
            rwa_out,
            rwa_claimed,
            timestamp: env.ledger().timestamp(),
        }
        .publish(env);
        Ok((usdc_out, rwa_out))
    }

    fn compute_redemption_amounts(
        env: &Env,
        rwa_amount: i128,
        price: i128,
        rate: i128,
    ) -> Result<(i128, i128, i128), VaultError> {
        let gross_usdc = Self::value_of(env, rwa_amount, price)?;
        if gross_usdc <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        // Round fee UP in favor of the vault/LPs.
        let fee_usdc = gross_usdc
            .checked_mul(rate)
            .ok_or(VaultError::MathOverflow)?
            .checked_add(RATE_ONE - 1)
            .ok_or(VaultError::MathOverflow)?
            .checked_div(RATE_ONE)
            .ok_or(VaultError::MathOverflow)?;
        let net_usdc = gross_usdc
            .checked_sub(fee_usdc)
            .ok_or(VaultError::MathOverflow)?;
        Ok((gross_usdc, fee_usdc, net_usdc))
    }

    /// The guarded median. Whatever the guard's reason to refuse (stale feeds, too wide a spread,
    /// tripped breaker), the vault answers with one error of its own; the guard has the details.
    ///
    /// Returns (what the vault pays, what it charges) for a share. Within a day it buys at the lower
    /// and sells at the higher of the median and the price the day started with, so nobody who moves
    /// the feeds inside the daily limit can sell to it high, buy back low and do it again.
    fn oracle_prices(env: &Env) -> Result<(i128, i128), VaultError> {
        match OracleGuardClient::new(env, &Self::get_oracle_guard(env)?).try_check_and_get_price() {
            Ok(Ok(p)) => Ok((
                p.median_price.min(p.anchor_price),
                p.median_price.max(p.anchor_price),
            )),
            _ => Err(VaultError::OracleUnavailable),
        }
    }
}

#[contractimpl]
impl ClearExitVaultContract {
    /// Runs once, in the transaction that deploys the vault: there is no moment in which someone
    /// else could set it up first.
    pub fn __constructor(
        env: Env,
        admin: Address,
        rwa_token: Address,
        usdc_token: Address,
        oracle_guard: Address,
        fee_bps: u32,
        quarantine_bps: u32,
        min_liquidity_bps: u32,
        timelock_sec: u64,
    ) -> Result<(), VaultError> {
        Self::validate_params(fee_bps, quarantine_bps, min_liquidity_bps)?;
        let rwa_decimals = token::Client::new(&env, &rwa_token).decimals();
        let usdc_decimals = token::Client::new(&env, &usdc_token).decimals();
        if rwa_token == usdc_token
            || rwa_decimals > MAX_RWA_DECIMALS
            || usdc_decimals != CASH_DECIMALS
        {
            return Err(VaultError::InvalidConfig);
        }
        let rwa_unit = 10_i128.pow(rwa_decimals);
        env.storage().instance().set(&DataKey::RwaUnit, &rwa_unit);

        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::RwaToken, &rwa_token);
        env.storage()
            .instance()
            .set(&DataKey::UsdcToken, &usdc_token);
        env.storage()
            .instance()
            .set(&DataKey::OracleGuard, &oracle_guard);
        env.storage().instance().set(&DataKey::BookedUsdc, &0_i128);
        env.storage().instance().set(&DataKey::BookedRwa, &0_i128);
        env.storage().instance().set(&DataKey::TotalShares, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::TotalFeesUsdc, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::TotalRedeemedRwa, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::TotalRedeemedUsdc, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::TotalClawbackLossRwa, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::TotalClawbackLossUsdc, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::ClawbackSinceResetRwa, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::ClawbackSinceResetUsdc, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::ClawbackEventsCount, &0_u32);
        env.storage().instance().set(&DataKey::FeeBps, &fee_bps);
        env.storage().instance().set(&DataKey::DeskPot, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::QuarantineBps, &quarantine_bps);
        env.storage()
            .instance()
            .set(&DataKey::MinLiquidityBps, &min_liquidity_bps);
        env.storage()
            .instance()
            .set(&DataKey::TimelockSec, &timelock_sec);
        env.storage().instance().set(&DataKey::Paused, &false);
        env.storage().instance().set(&DataKey::Quarantined, &false);

        Ok(())
    }

    /// Permissionless clawback reconciliation. Also invoked automatically before every
    /// state-changing vault operation.
    pub fn reconcile_clawback(env: Env) -> Result<ClawbackDelta, VaultError> {
        Self::internal_reconcile_clawback(&env)
    }

    /// Deposit USDC liquidity into the vault and mint proportional LP shares.
    pub fn deposit_usdc(env: Env, lp: Address, usdc_amount: i128) -> Result<i128, VaultError> {
        lp.require_auth();
        Self::internal_reconcile_clawback(&env)?;

        if Self::is_paused(&env) {
            return Err(VaultError::VaultPaused);
        }
        if Self::is_quarantined(&env) {
            return Err(VaultError::VaultQuarantined);
        }
        if usdc_amount < MIN_DEPOSIT_USDC {
            return Err(VaultError::MinDepositNotMet);
        }

        let booked_usdc = Self::booked_usdc(&env);
        let booked_rwa = Self::booked_rwa(&env);
        let total_shares = Self::total_shares(&env);

        // A pool of cash alone needs no price.
        let price = if booked_rwa == 0 {
            0
        } else {
            Self::oracle_prices(&env)?.1 // a deposit buys into the shares the vault holds
        };
        let shares_minted = if total_shares == 0 {
            usdc_amount
        } else {
            let nav_usdc = Self::value_of(&env, booked_rwa, price)?
                .checked_add(booked_usdc)
                .ok_or(VaultError::MathOverflow)?;
            if nav_usdc <= 0 {
                // Old shares would take a cut of the new money for nothing.
                return Err(VaultError::PoolWiped);
            }
            Self::mul_div(&env, usdc_amount, total_shares, nav_usdc)?
        };

        if shares_minted <= 0 {
            return Err(VaultError::InvalidAmount);
        }

        let usdc_addr = Self::get_usdc_token(&env)?;
        let usdc_client = token::Client::new(&env, &usdc_addr);
        let vault = env.current_contract_address();

        let before = usdc_client.balance(&vault);
        usdc_client.transfer(&lp, &vault, &usdc_amount);
        let after = usdc_client.balance(&vault);
        let received = after.checked_sub(before).ok_or(VaultError::MathOverflow)?;
        if received != usdc_amount {
            return Err(VaultError::UnexpectedTransferDelta);
        }

        let new_booked_usdc = booked_usdc
            .checked_add(usdc_amount)
            .ok_or(VaultError::MathOverflow)?;
        let new_total_shares = total_shares
            .checked_add(shares_minted)
            .ok_or(VaultError::MathOverflow)?;
        let new_lp_shares = Self::lp_shares(&env, &lp)
            .checked_add(shares_minted)
            .ok_or(VaultError::MathOverflow)?;

        env.storage()
            .instance()
            .set(&DataKey::BookedUsdc, &new_booked_usdc);
        env.storage()
            .instance()
            .set(&DataKey::TotalShares, &new_total_shares);
        Self::set_lp_shares(&env, &lp, new_lp_shares);
        Self::learn(&env, price)?;

        Deposited {
            lp,
            usdc_in: usdc_amount,
            shares_minted,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(shares_minted)
    }

    /// Burn LP shares for liquid USDC now. The shares' part of the RWA the vault holds is kept as
    /// a claim (claim_rwa, redeem_claim): leaving in USDC never forfeits it to the other LPs.
    /// NEVER blocked by pause, quarantine or a stale oracle.
    pub fn withdraw_usdc(env: Env, lp: Address, shares: i128) -> Result<i128, VaultError> {
        Self::exit(&env, lp, shares, false).map(|(usdc_out, _)| usdc_out)
    }

    /// Burn LP shares for pro-rata USDC and RWA. If the RWA token refuses the transfer (LP not
    /// allowlisted, vault frozen by the issuer), USDC is still paid and the RWA becomes a claim.
    /// Returns (usdc_out, rwa_out actually delivered). NEVER blocked by pause or quarantine.
    pub fn withdraw_pro_rata(
        env: Env,
        lp: Address,
        shares: i128,
    ) -> Result<(i128, i128), VaultError> {
        Self::exit(&env, lp, shares, true)
    }

    /// Deliver the owner's escrowed RWA to any address the token accepts, such as the owner's
    /// allowlisted custodian. NEVER blocked by pause or quarantine.
    pub fn claim_rwa(env: Env, owner: Address, to: Address) -> Result<i128, VaultError> {
        owner.require_auth();
        Self::internal_reconcile_clawback(&env)?;
        let rwa_out = Self::close_claim(&env, &owner)?;
        token::Client::new(&env, &Self::get_rwa_token(&env)?).transfer(
            &env.current_contract_address(),
            &to,
            &rwa_out,
        );
        ClaimDelivered {
            owner,
            to,
            rwa_out,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        Ok(rwa_out)
    }

    /// Sell the owner's escrowed RWA to the pool for USDC, at the same guarded price, fee and
    /// limits as any redemption. The way out in cash for an LP that can never hold the RWA.
    pub fn redeem_claim(env: Env, owner: Address, min_usdc_out: i128) -> Result<i128, VaultError> {
        owner.require_auth();
        Self::internal_reconcile_clawback(&env)?;
        let rwa_in = Self::close_claim(&env, &owner)?;
        let (usdc_out, fee_usdc, to_desks, oracle_price) =
            Self::book_redemption(&env, rwa_in, min_usdc_out)?;
        token::Client::new(&env, &Self::get_usdc_token(&env)?).transfer(
            &env.current_contract_address(),
            &owner,
            &usdc_out,
        );
        Redeemed {
            from: owner.clone(),
            to: owner,
            muxed_id: None,
            rwa_in,
            usdc_out,
            fee_usdc,
            to_desks,
            oracle_price,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        Ok(usdc_out)
    }

    /// 24/7 RWA instant redemption into USDC, with CAP-84 Protocol 30 MuxedAddress payout support.
    /// Accepts both regular addresses (G.../C...) and multiplexed addresses (M.../W...), and
    /// the client number is in the USDC transfer itself as well as in the Redeemed event.
    pub fn redeem_muxed(
        env: Env,
        from: Address,
        to: MuxedAddress,
        rwa_amount: i128,
        min_usdc_out: i128,
    ) -> Result<i128, VaultError> {
        from.require_auth();
        Self::internal_reconcile_clawback(&env)?;
        let (net_usdc, fee_usdc, to_desks, oracle_price) =
            Self::book_redemption(&env, rwa_amount, min_usdc_out)?;

        let vault = env.current_contract_address();
        let rwa_client = token::Client::new(&env, &Self::get_rwa_token(&env)?);
        let rwa_before = rwa_client.balance(&vault);
        rwa_client.transfer(&from, &vault, &rwa_amount);
        if rwa_client.balance(&vault).checked_sub(rwa_before) != Some(rwa_amount) {
            return Err(VaultError::UnexpectedTransferDelta);
        }

        // The token gets the muxed address too, so its own transfer event carries the client number.
        token::Client::new(&env, &Self::get_usdc_token(&env)?).transfer(&vault, &to, &net_usdc);

        Redeemed {
            from,
            to: to.address(),
            muxed_id: to.id(),
            rwa_in: rwa_amount,
            usdc_out: net_usdc,
            fee_usdc,
            to_desks,
            oracle_price,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(net_usdc)
    }

    /// Standard 24/7 RWA instant redemption (pays USDC directly back to from).
    pub fn redeem(
        env: Env,
        from: Address,
        rwa_amount: i128,
        min_usdc_out: i128,
    ) -> Result<i128, VaultError> {
        let to = MuxedAddress::from(from.clone());
        Self::redeem_muxed(env, from, to, rwa_amount, min_usdc_out)
    }

    /// Anyone the issuer lets hold the RWA buys it from the vault for USDC at the oracle median
    /// price, minus a reward for bringing cash back. The reward grows for as long as nobody comes.
    /// The settler must hold `max_usdc_in`; whatever is not needed comes back in the same call.
    pub fn settle_rwa(
        env: Env,
        settler: Address,
        rwa_amount: i128,
        max_usdc_in: i128,
    ) -> Result<i128, VaultError> {
        settler.require_auth();
        Self::internal_reconcile_clawback(&env)?;

        if Self::is_paused(&env) {
            return Err(VaultError::VaultPaused);
        }
        if rwa_amount <= 0 || max_usdc_in <= 0 {
            return Err(VaultError::InvalidAmount);
        }

        let booked_rwa = Self::booked_rwa(&env);
        if rwa_amount > booked_rwa {
            return Err(VaultError::InsufficientRwaBalance);
        }

        let (_, oracle_price) = Self::oracle_prices(&env)?;
        let (usdc_required, reward) = Self::settlement(&env, rwa_amount, oracle_price)?;

        if usdc_required > max_usdc_in {
            return Err(VaultError::SlippageExceeded);
        }

        let vault = env.current_contract_address();
        let rwa_addr = Self::get_rwa_token(&env)?;
        let usdc_addr = Self::get_usdc_token(&env)?;
        let rwa_client = token::Client::new(&env, &rwa_addr);
        let usdc_client = token::Client::new(&env, &usdc_addr);

        // Pull the limit the settler signed for and return the rest. Pulling the exact cost would
        // put the price of the simulation inside the signature: any tick before the ledger
        // closes would then void the authorization.
        let before = usdc_client.balance(&vault);
        usdc_client.transfer(&settler, &vault, &max_usdc_in);
        if max_usdc_in != usdc_required {
            usdc_client.transfer(&vault, &settler, &(max_usdc_in - usdc_required));
        }
        let after = usdc_client.balance(&vault);
        if after.checked_sub(before).ok_or(VaultError::MathOverflow)? != usdc_required {
            return Err(VaultError::UnexpectedTransferDelta);
        }
        rwa_client.transfer(&vault, &settler, &rwa_amount);

        // The LPs get the full price: what the desk did not pay, the pot does.
        Self::add_amount(&env, &DataKey::BookedUsdc, usdc_required + reward)?;
        Self::add_amount(&env, &DataKey::DeskPot, -reward)?;
        Self::add_amount(&env, &DataKey::BookedRwa, -rwa_amount)?;
        Self::learn(&env, oracle_price)?;

        RwaSettled {
            settler,
            rwa_out: rwa_amount,
            usdc_in: usdc_required,
            reward,
            oracle_price,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(usdc_required)
    }

    // --- Timelocked Governance & Narrow Safety Controls ---

    pub fn propose_params(
        env: Env,
        fee_bps: u32,
        quarantine_bps: u32,
        min_liquidity_bps: u32,
    ) -> Result<(), VaultError> {
        let admin = Self::get_admin(&env)?;
        admin.require_auth();
        Self::validate_params(fee_bps, quarantine_bps, min_liquidity_bps)?;

        let timelock: u64 = env
            .storage()
            .instance()
            .get(&DataKey::TimelockSec)
            .unwrap_or(0);
        let execute_after = env.ledger().timestamp().saturating_add(timelock);

        let pending = PendingParams {
            fee_bps,
            quarantine_bps,
            min_liquidity_bps,
            execute_after,
        };
        env.storage()
            .instance()
            .set(&DataKey::PendingParams, &pending);

        ParamsProposed {
            fee_bps,
            quarantine_bps,
            min_liquidity_bps,
            execute_after,
        }
        .publish(&env);

        Ok(())
    }

    pub fn execute_params(env: Env) -> Result<(), VaultError> {
        let admin = Self::get_admin(&env)?;
        admin.require_auth();

        let pending: PendingParams = env
            .storage()
            .instance()
            .get(&DataKey::PendingParams)
            .ok_or(VaultError::NoPendingParams)?;
        let now = env.ledger().timestamp();
        if now < pending.execute_after {
            return Err(VaultError::TimelockNotElapsed);
        }

        env.storage()
            .instance()
            .set(&DataKey::FeeBps, &pending.fee_bps);
        env.storage()
            .instance()
            .set(&DataKey::QuarantineBps, &pending.quarantine_bps);
        env.storage()
            .instance()
            .set(&DataKey::MinLiquidityBps, &pending.min_liquidity_bps);
        env.storage().instance().set(
            &DataKey::LearnedRate,
            &LearnedRate {
                rate: pending.fee_bps as i128 * RATE_PER_BPS, // learning starts over from here
                since: now,
                ..Self::learned(&env)
            },
        );
        env.storage().instance().remove(&DataKey::PendingParams);

        ParamsExecuted {
            fee_bps: pending.fee_bps,
            quarantine_bps: pending.quarantine_bps,
            min_liquidity_bps: pending.min_liquidity_bps,
            timestamp: now,
        }
        .publish(&env);

        Ok(())
    }

    /// Narrow emergency pause: blocks new deposits and redemptions, never LP withdrawals.
    pub fn set_paused(env: Env, paused: bool) -> Result<(), VaultError> {
        let admin = Self::get_admin(&env)?;
        admin.require_auth();
        env.storage().instance().set(&DataKey::Paused, &paused);
        PauseUpdated {
            paused,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        Ok(())
    }

    /// Clear quarantine after governance reviews a clawback event; resets the rolling loss baseline.
    pub fn clear_quarantine(env: Env) -> Result<(), VaultError> {
        let admin = Self::get_admin(&env)?;
        admin.require_auth();
        Self::internal_reconcile_clawback(&env)?;

        env.storage().instance().set(&DataKey::Quarantined, &false);
        env.storage()
            .instance()
            .set(&DataKey::ClawbackSinceResetRwa, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::ClawbackSinceResetUsdc, &0_i128);

        QuarantineCleared {
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);
        Ok(())
    }

    pub fn propose_admin(env: Env, new_admin: Address) -> Result<(), VaultError> {
        let admin = Self::get_admin(&env)?;
        admin.require_auth();
        env.storage()
            .instance()
            .set(&DataKey::PendingAdmin, &new_admin);
        Ok(())
    }

    pub fn accept_admin(env: Env) -> Result<(), VaultError> {
        let pending: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .ok_or(VaultError::NoPendingAdmin)?;
        pending.require_auth();
        env.storage().instance().set(&DataKey::Admin, &pending);
        env.storage().instance().remove(&DataKey::PendingAdmin);
        Ok(())
    }

    // --- Read-Only Audit Views ---

    pub fn get_pending_params(env: Env) -> Option<PendingParams> {
        env.storage().instance().get(&DataKey::PendingParams)
    }

    pub fn shares_of(env: Env, lp: Address) -> i128 {
        Self::lp_shares(&env, &lp)
    }

    /// RWA the owner can collect with claim_rwa or sell with redeem_claim.
    pub fn claim_of(env: Env, owner: Address) -> Result<i128, VaultError> {
        let shares = Self::claim_shares(&env, &owner);
        if shares == 0 {
            return Ok(0);
        }
        let vault = env.current_contract_address();
        let actual = self_balance(&env, &Self::get_rwa_token(&env)?, &vault);
        let (_, escrow) = Self::split_rwa(&env, actual)?;
        Self::mul_div(
            &env,
            shares,
            escrow,
            Self::amount(&env, &DataKey::TotalClaimShares),
        )
    }

    pub fn get_state(env: Env) -> Result<VaultState, VaultError> {
        let admin = Self::get_admin(&env)?;
        let rwa_token = Self::get_rwa_token(&env)?;
        let usdc_token = Self::get_usdc_token(&env)?;
        let oracle_guard = Self::get_oracle_guard(&env)?;
        let vault = env.current_contract_address();

        let actual_rwa = token::Client::new(&env, &rwa_token).balance(&vault);
        let actual_usdc = token::Client::new(&env, &usdc_token).balance(&vault);

        Ok(VaultState {
            admin,
            pending_admin: env.storage().instance().get(&DataKey::PendingAdmin),
            rwa_token,
            usdc_token,
            oracle_guard,
            booked_usdc: Self::booked_usdc(&env),
            booked_rwa: Self::booked_rwa(&env),
            escrow_rwa: Self::amount(&env, &DataKey::EscrowRwa),
            desk_pot: Self::amount(&env, &DataKey::DeskPot),
            actual_usdc,
            actual_rwa,
            total_shares: Self::total_shares(&env),
            total_fees_usdc: env
                .storage()
                .instance()
                .get(&DataKey::TotalFeesUsdc)
                .unwrap_or(0),
            total_redeemed_rwa: env
                .storage()
                .instance()
                .get(&DataKey::TotalRedeemedRwa)
                .unwrap_or(0),
            total_redeemed_usdc: env
                .storage()
                .instance()
                .get(&DataKey::TotalRedeemedUsdc)
                .unwrap_or(0),
            total_clawback_loss_rwa: env
                .storage()
                .instance()
                .get(&DataKey::TotalClawbackLossRwa)
                .unwrap_or(0),
            total_clawback_loss_usdc: env
                .storage()
                .instance()
                .get(&DataKey::TotalClawbackLossUsdc)
                .unwrap_or(0),
            clawback_events_count: env
                .storage()
                .instance()
                .get(&DataKey::ClawbackEventsCount)
                .unwrap_or(0),
            fee_bps: env.storage().instance().get(&DataKey::FeeBps).unwrap_or(0),
            quarantine_bps: env
                .storage()
                .instance()
                .get(&DataKey::QuarantineBps)
                .unwrap_or(500),
            min_liquidity_bps: env
                .storage()
                .instance()
                .get(&DataKey::MinLiquidityBps)
                .unwrap_or(0),
            timelock_sec: env
                .storage()
                .instance()
                .get(&DataKey::TimelockSec)
                .unwrap_or(0),
            paused: Self::is_paused(&env),
            quarantined: Self::is_quarantined(&env),
            has_pending_params: env.storage().instance().has(&DataKey::PendingParams),
        })
    }

    /// The fee and the desks' reward of this moment, and where they are going.
    pub fn get_liquidity(env: Env) -> Result<Liquidity, VaultError> {
        let rate = Self::current_rate(&env)?;
        let (min, max) = Self::rate_bounds(&env);
        let last = Self::learned(&env);
        Ok(Liquidity {
            fee_ppm: (rate / RATE_PER_PPM) as u32,
            fee_min_ppm: (min / RATE_PER_PPM) as u32,
            fee_max_ppm: (max / RATE_PER_PPM) as u32,
            imbalance_bps: last.imbalance_bps as i32,
            since: last.since,
            desk_reward_ppm: (rate / DESK_DIVISOR / RATE_PER_PPM) as u32,
            desk_pot: Self::amount(&env, &DataKey::DeskPot),
        })
    }

    /// What settle_rwa would cost a desk right now. Fails when there is no safe price.
    pub fn preview_settle(env: Env, rwa_amount: i128) -> Result<SettlePreview, VaultError> {
        if rwa_amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let (_, oracle_price) = Self::oracle_prices(&env)?;
        let (usdc_in, reward) = Self::settlement(&env, rwa_amount, oracle_price)?;
        Ok(SettlePreview {
            rwa_out: rwa_amount,
            oracle_price,
            usdc_in,
            reward,
        })
    }

    pub fn preview_redeem(env: Env, rwa_amount: i128) -> Result<RedeemPreview, VaultError> {
        if rwa_amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let Ok((oracle_price, _)) = Self::oracle_prices(&env) else {
            // No safe price is an answer, not a failure: nothing can be redeemed right now.
            return Ok(RedeemPreview {
                rwa_in: rwa_amount,
                oracle_price: 0,
                gross_usdc: 0,
                fee_usdc: 0,
                net_usdc: 0,
                available_usdc: 0,
                executable: false,
            });
        };
        let rate = Self::current_rate(&env)?;
        let (gross_usdc, fee_usdc, net_usdc) =
            Self::compute_redemption_amounts(&env, rwa_amount, oracle_price, rate)?;

        let vault = env.current_contract_address();
        let booked_usdc = Self::booked_usdc(&env);
        let actual_usdc = self_balance(&env, &Self::get_usdc_token(&env)?, &vault);
        let actual_rwa = self_balance(&env, &Self::get_rwa_token(&env)?, &vault);
        let (pool_rwa, _) = Self::split_rwa(&env, actual_rwa)?;
        let available_usdc =
            Self::redeemable_usdc(&env, booked_usdc.min(actual_usdc), pool_rwa, oracle_price)?;
        // A clawback nobody has reconciled yet may quarantine the vault on the next call.
        let books_match = actual_usdc >= booked_usdc + Self::amount(&env, &DataKey::DeskPot)
            && actual_rwa >= Self::booked_rwa(&env) + Self::amount(&env, &DataKey::EscrowRwa);
        let executable = books_match
            && !Self::is_paused(&env)
            && !Self::is_quarantined(&env)
            && net_usdc + fee_usdc / DESK_DIVISOR <= available_usdc;

        Ok(RedeemPreview {
            rwa_in: rwa_amount,
            oracle_price,
            gross_usdc,
            fee_usdc,
            net_usdc,
            available_usdc,
            executable,
        })
    }

    pub fn preview_withdraw(env: Env, shares: i128) -> WithdrawPreview {
        let total_shares = Self::total_shares(&env);
        if shares <= 0 || total_shares <= 0 {
            return WithdrawPreview {
                shares,
                usdc_out: 0,
                rwa_out: 0,
                total_shares,
            };
        }
        let vault = env.current_contract_address();
        let actual_usdc = self_balance(&env, &Self::get_usdc_token(&env).unwrap(), &vault);
        let actual_rwa = self_balance(&env, &Self::get_rwa_token(&env).unwrap(), &vault);
        let eff_usdc = Self::booked_usdc(&env).min(actual_usdc);
        let eff_rwa = Self::split_rwa(&env, actual_rwa).map_or(0, |(pool, _)| pool);

        let capped = shares.min(total_shares);
        let mut usdc_out = capped.saturating_mul(eff_usdc) / total_shares;
        if capped == total_shares {
            usdc_out += Self::amount(&env, &DataKey::DeskPot).min(actual_usdc - eff_usdc);
        }
        let rwa_out = capped.saturating_mul(eff_rwa) / total_shares;

        WithdrawPreview {
            shares,
            usdc_out,
            rwa_out,
            total_shares,
        }
    }

    pub fn get_clawback_summary(env: Env) -> Result<ClawbackSummary, VaultError> {
        let vault = env.current_contract_address();
        let actual_rwa = token::Client::new(&env, &Self::get_rwa_token(&env)?).balance(&vault);
        let actual_usdc = token::Client::new(&env, &Self::get_usdc_token(&env)?).balance(&vault);
        let owed_rwa = Self::booked_rwa(&env) + Self::amount(&env, &DataKey::EscrowRwa);
        let owed_usdc = Self::booked_usdc(&env) + Self::amount(&env, &DataKey::DeskPot);

        Ok(ClawbackSummary {
            total_clawback_loss_rwa: env
                .storage()
                .instance()
                .get(&DataKey::TotalClawbackLossRwa)
                .unwrap_or(0),
            total_clawback_loss_usdc: env
                .storage()
                .instance()
                .get(&DataKey::TotalClawbackLossUsdc)
                .unwrap_or(0),
            clawback_events_count: env
                .storage()
                .instance()
                .get(&DataKey::ClawbackEventsCount)
                .unwrap_or(0),
            quarantined: Self::is_quarantined(&env),
            quarantine_bps: env
                .storage()
                .instance()
                .get(&DataKey::QuarantineBps)
                .unwrap_or(500),
            unreconciled_rwa_shortfall: (owed_rwa - actual_rwa).max(0),
            unreconciled_usdc_shortfall: (owed_usdc - actual_usdc).max(0),
        })
    }

    pub fn check_invariants(env: Env) -> Result<InvariantReport, VaultError> {
        let vault = env.current_contract_address();
        let actual_rwa = token::Client::new(&env, &Self::get_rwa_token(&env)?).balance(&vault);
        let actual_usdc = token::Client::new(&env, &Self::get_usdc_token(&env)?).balance(&vault);
        let booked_rwa = Self::booked_rwa(&env);
        let booked_usdc = Self::booked_usdc(&env);
        let escrow_rwa = Self::amount(&env, &DataKey::EscrowRwa);
        let total_shares = Self::total_shares(&env);
        let claim_shares = Self::amount(&env, &DataKey::TotalClaimShares);
        let desk_pot = Self::amount(&env, &DataKey::DeskPot);

        let usdc_solvent = actual_usdc >= booked_usdc + desk_pot;
        let rwa_solvent = actual_rwa >= booked_rwa + escrow_rwa;
        let non_negative_books = booked_usdc >= 0
            && booked_rwa >= 0
            && escrow_rwa >= 0
            && desk_pot >= 0
            && total_shares >= 0
            && claim_shares >= 0;
        let no_unreconciled_clawback = usdc_solvent && rwa_solvent;
        // Value on the books always has an owner: nothing is left for the next depositor.
        let no_orphaned_value = (total_shares > 0
            || (booked_usdc == 0 && booked_rwa == 0 && desk_pot == 0))
            && (claim_shares > 0 || escrow_rwa == 0);

        Ok(InvariantReport {
            usdc_solvent,
            rwa_solvent,
            non_negative_books,
            no_unreconciled_clawback,
            no_orphaned_value,
            all_hold: no_unreconciled_clawback && non_negative_books && no_orphaned_value,
        })
    }
}

fn self_balance(env: &Env, token_addr: &Address, holder: &Address) -> i128 {
    token::Client::new(env, token_addr).balance(holder)
}

#[cfg(test)]
mod claims;
#[cfg(test)]
mod decimals;
#[cfg(test)]
mod learning;
#[cfg(test)]
mod regressions;
#[cfg(test)]
mod stolen_keys;
#[cfg(test)]
mod test;
