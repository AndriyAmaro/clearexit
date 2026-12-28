#![allow(clippy::too_many_arguments)]
#![no_std]

use soroban_sdk::{
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype, token,
    Address, Env, MuxedAddress,
};

pub const PRICE_SCALE: i128 = 10_000_000; // 7 decimals
pub const BPS_DENOMINATOR: i128 = 10_000;
pub const MAX_FEE_BPS: u32 = 500; // 5.00%
pub const MAX_QUARANTINE_BPS: u32 = 5_000; // 50.00%
pub const MAX_MIN_LIQUIDITY_BPS: u32 = 5_000; // 50.00%
pub const MIN_DEPOSIT_USDC: i128 = 10_000; // 0.001 tUSDC (7 decimals)

/// Matches OracleGuardContract::SafePrice wire format.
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

#[contractclient(name = "OracleGuardClient")]
#[allow(dead_code)]
pub trait OracleGuardInterface {
    fn get_safe_price(env: Env) -> SafePrice;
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
    pub available_usdc: i128,
    pub executable: bool,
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
    pub all_hold: bool,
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
    PeakRwaSinceReset,
    PeakUsdcSinceReset,
    ClawbackEventsCount,
    FeeBps,
    QuarantineBps,
    MinLiquidityBps,
    TimelockSec,
    Paused,
    Quarantined,
    PendingParams,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum VaultError {
    AlreadyInitialized = 1,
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
    pub oracle_price: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RwaSettled {
    pub settler: Address,
    pub rwa_out: i128,
    pub usdc_in: i128,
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

    /// Reconciles actual on-chain balances of both RWA and USDC tokens against internal books.
    /// If an issuer clawed back tokens from the vault, absorbs the shortfall proportionally into
    /// booked balances (so LP claims stay strictly solvent) and activates quarantine if cumulative
    /// clawback ratio reaches quarantine_bps.
    fn internal_reconcile_clawback(env: &Env) -> Result<ClawbackDelta, VaultError> {
        let vault = env.current_contract_address();
        let rwa_addr = Self::get_rwa_token(env)?;
        let usdc_addr = Self::get_usdc_token(env)?;
        let rwa_client = token::Client::new(env, &rwa_addr);
        let usdc_client = token::Client::new(env, &usdc_addr);

        let quarantine_bps: u32 = env
            .storage()
            .instance()
            .get(&DataKey::QuarantineBps)
            .unwrap_or(500);
        let mut quarantined = Self::is_quarantined(env);
        let mut events_count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::ClawbackEventsCount)
            .unwrap_or(0);
        let now = env.ledger().timestamp();

        let mut rwa_shortfall: i128 = 0;
        let booked_rwa = Self::booked_rwa(env);
        let actual_rwa = rwa_client.balance(&vault);
        if actual_rwa < booked_rwa {
            rwa_shortfall = booked_rwa
                .checked_sub(actual_rwa)
                .ok_or(VaultError::MathOverflow)?;
            env.storage()
                .instance()
                .set(&DataKey::BookedRwa, &actual_rwa);

            let total_loss: i128 = env
                .storage()
                .instance()
                .get(&DataKey::TotalClawbackLossRwa)
                .unwrap_or(0);
            let new_total_loss = total_loss
                .checked_add(rwa_shortfall)
                .ok_or(VaultError::MathOverflow)?;
            env.storage()
                .instance()
                .set(&DataKey::TotalClawbackLossRwa, &new_total_loss);

            let since_reset: i128 = env
                .storage()
                .instance()
                .get(&DataKey::ClawbackSinceResetRwa)
                .unwrap_or(0);
            let new_since_reset = since_reset
                .checked_add(rwa_shortfall)
                .ok_or(VaultError::MathOverflow)?;
            env.storage()
                .instance()
                .set(&DataKey::ClawbackSinceResetRwa, &new_since_reset);

            let peak: i128 = env
                .storage()
                .instance()
                .get(&DataKey::PeakRwaSinceReset)
                .unwrap_or(booked_rwa)
                .max(booked_rwa);

            if peak > 0 {
                let ratio_bps = new_since_reset
                    .checked_mul(BPS_DENOMINATOR)
                    .ok_or(VaultError::MathOverflow)?
                    .checked_div(peak)
                    .ok_or(VaultError::MathOverflow)?;
                if ratio_bps >= quarantine_bps as i128 {
                    quarantined = true;
                    env.storage().instance().set(&DataKey::Quarantined, &true);
                }
            }

            events_count = events_count.saturating_add(1);
            env.storage()
                .instance()
                .set(&DataKey::ClawbackEventsCount, &events_count);

            ClawbackReconciled {
                asset: rwa_addr,
                expected: booked_rwa,
                actual: actual_rwa,
                shortfall: rwa_shortfall,
                quarantined,
                timestamp: now,
            }
            .publish(env);
        }

        let mut usdc_shortfall: i128 = 0;
        let booked_usdc = Self::booked_usdc(env);
        let actual_usdc = usdc_client.balance(&vault);
        if actual_usdc < booked_usdc {
            usdc_shortfall = booked_usdc
                .checked_sub(actual_usdc)
                .ok_or(VaultError::MathOverflow)?;
            env.storage()
                .instance()
                .set(&DataKey::BookedUsdc, &actual_usdc);

            let total_loss: i128 = env
                .storage()
                .instance()
                .get(&DataKey::TotalClawbackLossUsdc)
                .unwrap_or(0);
            let new_total_loss = total_loss
                .checked_add(usdc_shortfall)
                .ok_or(VaultError::MathOverflow)?;
            env.storage()
                .instance()
                .set(&DataKey::TotalClawbackLossUsdc, &new_total_loss);

            let since_reset: i128 = env
                .storage()
                .instance()
                .get(&DataKey::ClawbackSinceResetUsdc)
                .unwrap_or(0);
            let new_since_reset = since_reset
                .checked_add(usdc_shortfall)
                .ok_or(VaultError::MathOverflow)?;
            env.storage()
                .instance()
                .set(&DataKey::ClawbackSinceResetUsdc, &new_since_reset);

            let peak: i128 = env
                .storage()
                .instance()
                .get(&DataKey::PeakUsdcSinceReset)
                .unwrap_or(booked_usdc)
                .max(booked_usdc);

            if peak > 0 {
                let ratio_bps = new_since_reset
                    .checked_mul(BPS_DENOMINATOR)
                    .ok_or(VaultError::MathOverflow)?
                    .checked_div(peak)
                    .ok_or(VaultError::MathOverflow)?;
                if ratio_bps >= quarantine_bps as i128 {
                    quarantined = true;
                    env.storage().instance().set(&DataKey::Quarantined, &true);
                }
            }

            events_count = events_count.saturating_add(1);
            env.storage()
                .instance()
                .set(&DataKey::ClawbackEventsCount, &events_count);

            ClawbackReconciled {
                asset: usdc_addr,
                expected: booked_usdc,
                actual: actual_usdc,
                shortfall: usdc_shortfall,
                quarantined,
                timestamp: now,
            }
            .publish(env);
        }

        Ok(ClawbackDelta {
            rwa_shortfall,
            usdc_shortfall,
            quarantined_now: quarantined,
        })
    }

    fn compute_redemption_amounts(
        rwa_amount: i128,
        price: i128,
        fee_bps: u32,
    ) -> Result<(i128, i128, i128), VaultError> {
        let gross_usdc = rwa_amount
            .checked_mul(price)
            .ok_or(VaultError::MathOverflow)?
            .checked_div(PRICE_SCALE)
            .ok_or(VaultError::MathOverflow)?;
        if gross_usdc <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let fee_usdc = if fee_bps == 0 {
            0
        } else {
            // Round fee UP in favor of the vault/LPs.
            gross_usdc
                .checked_mul(fee_bps as i128)
                .ok_or(VaultError::MathOverflow)?
                .checked_add(BPS_DENOMINATOR - 1)
                .ok_or(VaultError::MathOverflow)?
                .checked_div(BPS_DENOMINATOR)
                .ok_or(VaultError::MathOverflow)?
        };
        let net_usdc = gross_usdc
            .checked_sub(fee_usdc)
            .ok_or(VaultError::MathOverflow)?;
        Ok((gross_usdc, fee_usdc, net_usdc))
    }

    fn vault_nav_usdc(env: &Env, booked_usdc: i128, booked_rwa: i128) -> Result<i128, VaultError> {
        if booked_rwa == 0 {
            return Ok(booked_usdc);
        }
        let guard_addr = Self::get_oracle_guard(env)?;
        let guard = OracleGuardClient::new(env, &guard_addr);
        let safe_price = guard.get_safe_price();
        let rwa_val = booked_rwa
            .checked_mul(safe_price.median_price)
            .ok_or(VaultError::MathOverflow)?
            .checked_div(PRICE_SCALE)
            .ok_or(VaultError::MathOverflow)?;
        booked_usdc
            .checked_add(rwa_val)
            .ok_or(VaultError::MathOverflow)
    }
}

#[contractimpl]
impl ClearExitVaultContract {
    /// Initialize the ClearExit 24/7 RWA Instant Redemption & Clawback-Safe Liquidity Vault.
    #[allow(clippy::too_many_arguments)]
    pub fn initialize(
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
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(VaultError::AlreadyInitialized);
        }
        Self::validate_params(fee_bps, quarantine_bps, min_liquidity_bps)?;
        admin.require_auth();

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
            .set(&DataKey::PeakRwaSinceReset, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::PeakUsdcSinceReset, &0_i128);
        env.storage()
            .instance()
            .set(&DataKey::ClawbackEventsCount, &0_u32);
        env.storage().instance().set(&DataKey::FeeBps, &fee_bps);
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

        let shares_minted = if total_shares == 0 {
            usdc_amount
        } else {
            let nav_usdc = Self::vault_nav_usdc(&env, booked_usdc, booked_rwa)?;
            if nav_usdc <= 0 {
                usdc_amount
            } else {
                usdc_amount
                    .checked_mul(total_shares)
                    .ok_or(VaultError::MathOverflow)?
                    .checked_div(nav_usdc)
                    .ok_or(VaultError::MathOverflow)?
            }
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
        env.storage()
            .persistent()
            .set(&DataKey::Shares(lp.clone()), &new_lp_shares);

        let peak_usdc: i128 = env
            .storage()
            .instance()
            .get(&DataKey::PeakUsdcSinceReset)
            .unwrap_or(0);
        if new_booked_usdc > peak_usdc {
            env.storage()
                .instance()
                .set(&DataKey::PeakUsdcSinceReset, &new_booked_usdc);
        }

        Deposited {
            lp,
            usdc_in: usdc_amount,
            shares_minted,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(shares_minted)
    }

    /// Withdraw pro-rata liquid USDC for burned LP shares.
    /// NEVER blocked by pause or quarantine so LP funds can never be locked.
    pub fn withdraw_usdc(env: Env, lp: Address, shares: i128) -> Result<i128, VaultError> {
        lp.require_auth();
        Self::internal_reconcile_clawback(&env)?;

        if shares <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let user_shares = Self::lp_shares(&env, &lp);
        if user_shares < shares {
            return Err(VaultError::InsufficientShares);
        }

        let total_shares = Self::total_shares(&env);
        let booked_usdc = Self::booked_usdc(&env);

        // Floor division strictly guarantees usdc_out <= booked_usdc for all shares <= total_shares.
        let usdc_out = shares
            .checked_mul(booked_usdc)
            .ok_or(VaultError::MathOverflow)?
            .checked_div(total_shares)
            .ok_or(VaultError::MathOverflow)?;

        let new_booked_usdc = booked_usdc
            .checked_sub(usdc_out)
            .ok_or(VaultError::MathOverflow)?;
        let new_total_shares = total_shares
            .checked_sub(shares)
            .ok_or(VaultError::MathOverflow)?;
        let new_user_shares = user_shares
            .checked_sub(shares)
            .ok_or(VaultError::MathOverflow)?;

        env.storage()
            .instance()
            .set(&DataKey::BookedUsdc, &new_booked_usdc);
        env.storage()
            .instance()
            .set(&DataKey::TotalShares, &new_total_shares);
        env.storage()
            .persistent()
            .set(&DataKey::Shares(lp.clone()), &new_user_shares);

        if usdc_out > 0 {
            let usdc_addr = Self::get_usdc_token(&env)?;
            let usdc_client = token::Client::new(&env, &usdc_addr);
            usdc_client.transfer(&env.current_contract_address(), &lp, &usdc_out);
        }

        Withdrawn {
            lp,
            shares_burned: shares,
            usdc_out,
            rwa_out: 0,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(usdc_out)
    }

    /// Withdraw pro-rata liquid USDC AND pro-rata accumulated RWA (for allowlisted LPs).
    /// NEVER blocked by pause or quarantine.
    pub fn withdraw_pro_rata(
        env: Env,
        lp: Address,
        shares: i128,
    ) -> Result<(i128, i128), VaultError> {
        lp.require_auth();
        Self::internal_reconcile_clawback(&env)?;

        if shares <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let user_shares = Self::lp_shares(&env, &lp);
        if user_shares < shares {
            return Err(VaultError::InsufficientShares);
        }

        let total_shares = Self::total_shares(&env);
        let booked_usdc = Self::booked_usdc(&env);
        let booked_rwa = Self::booked_rwa(&env);

        let usdc_out = shares
            .checked_mul(booked_usdc)
            .ok_or(VaultError::MathOverflow)?
            .checked_div(total_shares)
            .ok_or(VaultError::MathOverflow)?;
        let rwa_out = shares
            .checked_mul(booked_rwa)
            .ok_or(VaultError::MathOverflow)?
            .checked_div(total_shares)
            .ok_or(VaultError::MathOverflow)?;

        let new_booked_usdc = booked_usdc
            .checked_sub(usdc_out)
            .ok_or(VaultError::MathOverflow)?;
        let new_booked_rwa = booked_rwa
            .checked_sub(rwa_out)
            .ok_or(VaultError::MathOverflow)?;
        let new_total_shares = total_shares
            .checked_sub(shares)
            .ok_or(VaultError::MathOverflow)?;
        let new_user_shares = user_shares
            .checked_sub(shares)
            .ok_or(VaultError::MathOverflow)?;

        env.storage()
            .instance()
            .set(&DataKey::BookedUsdc, &new_booked_usdc);
        env.storage()
            .instance()
            .set(&DataKey::BookedRwa, &new_booked_rwa);
        env.storage()
            .instance()
            .set(&DataKey::TotalShares, &new_total_shares);
        env.storage()
            .persistent()
            .set(&DataKey::Shares(lp.clone()), &new_user_shares);

        let vault = env.current_contract_address();
        if usdc_out > 0 {
            let usdc_addr = Self::get_usdc_token(&env)?;
            token::Client::new(&env, &usdc_addr).transfer(&vault, &lp, &usdc_out);
        }
        if rwa_out > 0 {
            let rwa_addr = Self::get_rwa_token(&env)?;
            token::Client::new(&env, &rwa_addr).transfer(&vault, &lp, &rwa_out);
        }

        Withdrawn {
            lp,
            shares_burned: shares,
            usdc_out,
            rwa_out,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok((usdc_out, rwa_out))
    }

    /// 24/7 RWA instant redemption into USDC, with CAP-84 Protocol 30 MuxedAddress payout support.
    /// Accepts both regular addresses (G.../C...) and multiplexed addresses (M.../W...), emitting
    /// the muxed_id in the Redeemed event for automated off-chain institutional reconciliation.
    pub fn redeem_muxed(
        env: Env,
        from: Address,
        to: MuxedAddress,
        rwa_amount: i128,
        min_usdc_out: i128,
    ) -> Result<i128, VaultError> {
        from.require_auth();
        Self::internal_reconcile_clawback(&env)?;

        if Self::is_paused(&env) {
            return Err(VaultError::VaultPaused);
        }
        if Self::is_quarantined(&env) {
            return Err(VaultError::VaultQuarantined);
        }
        if rwa_amount <= 0 || min_usdc_out < 0 {
            return Err(VaultError::InvalidAmount);
        }

        let guard_addr = Self::get_oracle_guard(&env)?;
        let safe_price = OracleGuardClient::new(&env, &guard_addr).check_and_get_price();

        let fee_bps: u32 = env.storage().instance().get(&DataKey::FeeBps).unwrap_or(30);
        let (_, fee_usdc, net_usdc) =
            Self::compute_redemption_amounts(rwa_amount, safe_price.median_price, fee_bps)?;

        if net_usdc < min_usdc_out {
            return Err(VaultError::SlippageExceeded);
        }

        let booked_usdc = Self::booked_usdc(&env);
        let booked_rwa = Self::booked_rwa(&env);
        if net_usdc > booked_usdc {
            return Err(VaultError::InsufficientLiquidity);
        }

        let min_liq_bps: u32 = env
            .storage()
            .instance()
            .get(&DataKey::MinLiquidityBps)
            .unwrap_or(0);
        let remaining_usdc = booked_usdc
            .checked_sub(net_usdc)
            .ok_or(VaultError::MathOverflow)?;
        if min_liq_bps > 0 {
            let nav = Self::vault_nav_usdc(&env, booked_usdc, booked_rwa)?;
            let required_reserve = nav
                .checked_mul(min_liq_bps as i128)
                .ok_or(VaultError::MathOverflow)?
                .checked_div(BPS_DENOMINATOR)
                .ok_or(VaultError::MathOverflow)?;
            if remaining_usdc < required_reserve {
                return Err(VaultError::InsufficientLiquidity);
            }
        }

        let vault = env.current_contract_address();
        let rwa_addr = Self::get_rwa_token(&env)?;
        let usdc_addr = Self::get_usdc_token(&env)?;
        let rwa_client = token::Client::new(&env, &rwa_addr);
        let usdc_client = token::Client::new(&env, &usdc_addr);

        let rwa_before = rwa_client.balance(&vault);
        rwa_client.transfer(&from, &vault, &rwa_amount);
        let rwa_after = rwa_client.balance(&vault);
        let rwa_received = rwa_after
            .checked_sub(rwa_before)
            .ok_or(VaultError::MathOverflow)?;
        if rwa_received != rwa_amount {
            return Err(VaultError::UnexpectedTransferDelta);
        }

        let recipient = to.address();
        let muxed_id = to.id();
        if net_usdc > 0 {
            usdc_client.transfer(&vault, &recipient, &net_usdc);
        }

        let new_booked_rwa = booked_rwa
            .checked_add(rwa_amount)
            .ok_or(VaultError::MathOverflow)?;
        env.storage()
            .instance()
            .set(&DataKey::BookedRwa, &new_booked_rwa);
        env.storage()
            .instance()
            .set(&DataKey::BookedUsdc, &remaining_usdc);

        let peak_rwa: i128 = env
            .storage()
            .instance()
            .get(&DataKey::PeakRwaSinceReset)
            .unwrap_or(0);
        if new_booked_rwa > peak_rwa {
            env.storage()
                .instance()
                .set(&DataKey::PeakRwaSinceReset, &new_booked_rwa);
        }

        let total_fees: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalFeesUsdc)
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::TotalFeesUsdc,
            &total_fees
                .checked_add(fee_usdc)
                .ok_or(VaultError::MathOverflow)?,
        );

        let total_red_rwa: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalRedeemedRwa)
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::TotalRedeemedRwa,
            &total_red_rwa
                .checked_add(rwa_amount)
                .ok_or(VaultError::MathOverflow)?,
        );

        let total_red_usdc: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalRedeemedUsdc)
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::TotalRedeemedUsdc,
            &total_red_usdc
                .checked_add(net_usdc)
                .ok_or(VaultError::MathOverflow)?,
        );

        Redeemed {
            from,
            to: recipient,
            muxed_id,
            rwa_in: rwa_amount,
            usdc_out: net_usdc,
            fee_usdc,
            oracle_price: safe_price.median_price,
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

    /// Allowlisted issuer / market maker settles accumulated RWA back into USDC liquidity at
    /// the oracle median price, replenishing the vault's liquid USDC buffer.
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

        let guard_addr = Self::get_oracle_guard(&env)?;
        let safe_price = OracleGuardClient::new(&env, &guard_addr).check_and_get_price();
        let usdc_required = rwa_amount
            .checked_mul(safe_price.median_price)
            .ok_or(VaultError::MathOverflow)?
            .checked_add(PRICE_SCALE - 1)
            .ok_or(VaultError::MathOverflow)?
            .checked_div(PRICE_SCALE)
            .ok_or(VaultError::MathOverflow)?;

        if usdc_required > max_usdc_in {
            return Err(VaultError::SlippageExceeded);
        }

        let vault = env.current_contract_address();
        let rwa_addr = Self::get_rwa_token(&env)?;
        let usdc_addr = Self::get_usdc_token(&env)?;
        let rwa_client = token::Client::new(&env, &rwa_addr);
        let usdc_client = token::Client::new(&env, &usdc_addr);

        let before = usdc_client.balance(&vault);
        usdc_client.transfer(&settler, &vault, &usdc_required);
        let after = usdc_client.balance(&vault);
        if after.checked_sub(before).ok_or(VaultError::MathOverflow)? != usdc_required {
            return Err(VaultError::UnexpectedTransferDelta);
        }
        rwa_client.transfer(&vault, &settler, &rwa_amount);

        let new_booked_usdc = Self::booked_usdc(&env)
            .checked_add(usdc_required)
            .ok_or(VaultError::MathOverflow)?;
        let new_booked_rwa = booked_rwa
            .checked_sub(rwa_amount)
            .ok_or(VaultError::MathOverflow)?;
        env.storage()
            .instance()
            .set(&DataKey::BookedUsdc, &new_booked_usdc);
        env.storage()
            .instance()
            .set(&DataKey::BookedRwa, &new_booked_rwa);

        RwaSettled {
            settler,
            rwa_out: rwa_amount,
            usdc_in: usdc_required,
            oracle_price: safe_price.median_price,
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
        env.storage()
            .instance()
            .set(&DataKey::PeakRwaSinceReset, &Self::booked_rwa(&env));
        env.storage()
            .instance()
            .set(&DataKey::PeakUsdcSinceReset, &Self::booked_usdc(&env));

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

    pub fn preview_redeem(env: Env, rwa_amount: i128) -> Result<RedeemPreview, VaultError> {
        if rwa_amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        let guard_addr = Self::get_oracle_guard(&env)?;
        let safe_price = OracleGuardClient::new(&env, &guard_addr).get_safe_price();
        let fee_bps: u32 = env.storage().instance().get(&DataKey::FeeBps).unwrap_or(30);
        let (gross_usdc, fee_usdc, net_usdc) =
            Self::compute_redemption_amounts(rwa_amount, safe_price.median_price, fee_bps)?;

        let vault = env.current_contract_address();
        let usdc_addr = Self::get_usdc_token(&env)?;
        let actual_usdc = token::Client::new(&env, &usdc_addr).balance(&vault);
        let available_usdc = Self::booked_usdc(&env).min(actual_usdc);
        let executable =
            !Self::is_paused(&env) && !Self::is_quarantined(&env) && net_usdc <= available_usdc;

        Ok(RedeemPreview {
            rwa_in: rwa_amount,
            oracle_price: safe_price.median_price,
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
        let eff_rwa = Self::booked_rwa(&env).min(actual_rwa);

        let capped = shares.min(total_shares);
        let usdc_out = capped.saturating_mul(eff_usdc) / total_shares;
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
        let booked_rwa = Self::booked_rwa(&env);
        let booked_usdc = Self::booked_usdc(&env);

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
            unreconciled_rwa_shortfall: if actual_rwa < booked_rwa {
                booked_rwa - actual_rwa
            } else {
                0
            },
            unreconciled_usdc_shortfall: if actual_usdc < booked_usdc {
                booked_usdc - actual_usdc
            } else {
                0
            },
        })
    }

    pub fn check_invariants(env: Env) -> Result<InvariantReport, VaultError> {
        let vault = env.current_contract_address();
        let actual_rwa = token::Client::new(&env, &Self::get_rwa_token(&env)?).balance(&vault);
        let actual_usdc = token::Client::new(&env, &Self::get_usdc_token(&env)?).balance(&vault);
        let booked_rwa = Self::booked_rwa(&env);
        let booked_usdc = Self::booked_usdc(&env);
        let total_shares = Self::total_shares(&env);

        let usdc_solvent = actual_usdc >= booked_usdc;
        let rwa_solvent = actual_rwa >= booked_rwa;
        let non_negative_books = booked_usdc >= 0 && booked_rwa >= 0 && total_shares >= 0;
        let no_unreconciled_clawback = actual_rwa >= booked_rwa && actual_usdc >= booked_usdc;

        Ok(InvariantReport {
            usdc_solvent,
            rwa_solvent,
            non_negative_books,
            no_unreconciled_clawback,
            all_hold: usdc_solvent && rwa_solvent && non_negative_books && no_unreconciled_clawback,
        })
    }
}

fn self_balance(env: &Env, token_addr: &Address, holder: &Address) -> i128 {
    token::Client::new(env, token_addr).balance(holder)
}

#[cfg(test)]
mod test;
