#![allow(clippy::too_many_arguments)]
#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, Address, Env, String,
};

const DAY_LEDGERS: u32 = 17_280; // 5-second ledgers
const TTL_EXTEND_TO: u32 = 30 * DAY_LEDGERS;
const TTL_THRESHOLD: u32 = TTL_EXTEND_TO - DAY_LEDGERS;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AllowanceKey {
    pub from: Address,
    pub spender: Address,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AllowanceValue {
    pub amount: i128,
    pub expiration_ledger: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetFlags {
    pub allowlist_required: bool,
    pub clawback_enabled: bool,
    pub faucet_cap: i128,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Decimals,
    Name,
    Symbol,
    AllowlistRequired,
    ClawbackEnabled,
    FaucetCap,
    TotalSupply,
    Balance(Address),
    Allowance(AllowanceKey),
    Allowlisted(Address),
    Frozen(Address),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum TokenError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    Unauthorized = 3,
    InvalidAmount = 4,
    InsufficientBalance = 5,
    InsufficientAllowance = 6,
    AllowanceExpired = 7,
    NotAllowlisted = 8,
    AccountFrozen = 9,
    ClawbackDisabled = 10,
    FaucetDisabled = 11,
    FaucetCapExceeded = 12,
    MathOverflow = 13,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransferEvent {
    pub from: Address,
    pub to: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MintEvent {
    pub to: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BurnEvent {
    pub from: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClawbackEvent {
    pub from: Address,
    pub amount: i128,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AllowlistUpdated {
    pub account: Address,
    pub allowed: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FreezeUpdated {
    pub account: Address,
    pub frozen: bool,
}

#[contract]
pub struct RegulatedTokenContract;

impl RegulatedTokenContract {
    fn get_admin(env: &Env) -> Result<Address, TokenError> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(TokenError::NotInitialized)
    }

    fn read_balance(env: &Env, id: &Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::Balance(id.clone()))
            .unwrap_or(0)
    }

    fn write_balance(env: &Env, id: &Address, amount: i128) {
        let key = DataKey::Balance(id.clone());
        env.storage().persistent().set(&key, &amount);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn check_not_frozen(env: &Env, account: &Address) -> Result<(), TokenError> {
        let frozen: bool = env
            .storage()
            .persistent()
            .get(&DataKey::Frozen(account.clone()))
            .unwrap_or(false);
        if frozen {
            return Err(TokenError::AccountFrozen);
        }
        Ok(())
    }

    fn check_allowlisted(env: &Env, account: &Address) -> Result<(), TokenError> {
        let required: bool = env
            .storage()
            .instance()
            .get(&DataKey::AllowlistRequired)
            .unwrap_or(false);
        if !required {
            return Ok(());
        }
        let allowed: bool = env
            .storage()
            .persistent()
            .get(&DataKey::Allowlisted(account.clone()))
            .unwrap_or(false);
        if !allowed {
            return Err(TokenError::NotAllowlisted);
        }
        Ok(())
    }

    fn internal_transfer(
        env: &Env,
        from: &Address,
        to: &Address,
        amount: i128,
    ) -> Result<(), TokenError> {
        if amount < 0 {
            return Err(TokenError::InvalidAmount);
        }
        Self::check_not_frozen(env, from)?;
        Self::check_not_frozen(env, to)?;
        Self::check_allowlisted(env, from)?;
        Self::check_allowlisted(env, to)?;

        if amount == 0 {
            return Ok(());
        }

        let from_bal = Self::read_balance(env, from);
        if from_bal < amount {
            return Err(TokenError::InsufficientBalance);
        }
        let new_from = from_bal
            .checked_sub(amount)
            .ok_or(TokenError::MathOverflow)?;
        Self::write_balance(env, from, new_from);

        let to_bal = Self::read_balance(env, to);
        let new_to = to_bal.checked_add(amount).ok_or(TokenError::MathOverflow)?;
        Self::write_balance(env, to, new_to);

        TransferEvent {
            from: from.clone(),
            to: to.clone(),
            amount,
        }
        .publish(env);

        Ok(())
    }

    fn internal_mint(env: &Env, to: &Address, amount: i128) -> Result<(), TokenError> {
        if amount <= 0 {
            return Err(TokenError::InvalidAmount);
        }
        Self::check_not_frozen(env, to)?;
        Self::check_allowlisted(env, to)?;

        let bal = Self::read_balance(env, to);
        let new_bal = bal.checked_add(amount).ok_or(TokenError::MathOverflow)?;
        Self::write_balance(env, to, new_bal);

        let supply: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalSupply)
            .unwrap_or(0);
        let new_supply = supply.checked_add(amount).ok_or(TokenError::MathOverflow)?;
        env.storage()
            .instance()
            .set(&DataKey::TotalSupply, &new_supply);

        MintEvent {
            to: to.clone(),
            amount,
        }
        .publish(env);

        Ok(())
    }

    fn internal_burn(env: &Env, from: &Address, amount: i128) -> Result<(), TokenError> {
        if amount <= 0 {
            return Err(TokenError::InvalidAmount);
        }
        Self::check_not_frozen(env, from)?;

        let bal = Self::read_balance(env, from);
        if bal < amount {
            return Err(TokenError::InsufficientBalance);
        }
        let new_bal = bal.checked_sub(amount).ok_or(TokenError::MathOverflow)?;
        Self::write_balance(env, from, new_bal);

        let supply: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalSupply)
            .unwrap_or(0);
        let new_supply = supply.checked_sub(amount).ok_or(TokenError::MathOverflow)?;
        env.storage()
            .instance()
            .set(&DataKey::TotalSupply, &new_supply);

        BurnEvent {
            from: from.clone(),
            amount,
        }
        .publish(env);

        Ok(())
    }

    fn spend_allowance(
        env: &Env,
        from: &Address,
        spender: &Address,
        amount: i128,
    ) -> Result<(), TokenError> {
        let key = DataKey::Allowance(AllowanceKey {
            from: from.clone(),
            spender: spender.clone(),
        });
        let val: AllowanceValue = env
            .storage()
            .temporary()
            .get(&key)
            .ok_or(TokenError::InsufficientAllowance)?;
        if val.expiration_ledger < env.ledger().sequence() {
            return Err(TokenError::AllowanceExpired);
        }
        if val.amount < amount {
            return Err(TokenError::InsufficientAllowance);
        }
        let updated = AllowanceValue {
            amount: val
                .amount
                .checked_sub(amount)
                .ok_or(TokenError::MathOverflow)?,
            expiration_ledger: val.expiration_ledger,
        };
        env.storage().temporary().set(&key, &updated);
        Ok(())
    }
}

#[contractimpl]
impl RegulatedTokenContract {
    /// Initialize a SEP-41 regulated asset token with Stellar AUTH_REQUIRED and AUTH_CLAWBACK_ENABLED semantics.
    pub fn initialize(
        env: Env,
        admin: Address,
        decimals: u32,
        name: String,
        symbol: String,
        allowlist_required: bool,
        clawback_enabled: bool,
        faucet_cap: i128,
    ) -> Result<(), TokenError> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(TokenError::AlreadyInitialized);
        }
        if faucet_cap < 0 {
            return Err(TokenError::InvalidAmount);
        }
        admin.require_auth();

        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Decimals, &decimals);
        env.storage().instance().set(&DataKey::Name, &name);
        env.storage().instance().set(&DataKey::Symbol, &symbol);
        env.storage()
            .instance()
            .set(&DataKey::AllowlistRequired, &allowlist_required);
        env.storage()
            .instance()
            .set(&DataKey::ClawbackEnabled, &clawback_enabled);
        env.storage()
            .instance()
            .set(&DataKey::FaucetCap, &faucet_cap);
        env.storage().instance().set(&DataKey::TotalSupply, &0_i128);

        // Admin is allowlisted by default.
        env.storage()
            .persistent()
            .set(&DataKey::Allowlisted(admin), &true);

        Ok(())
    }

    // --- Regulated Issuer Controls ---

    pub fn set_allowlisted(env: Env, account: Address, allowed: bool) -> Result<(), TokenError> {
        let admin = Self::get_admin(&env)?;
        admin.require_auth();
        env.storage()
            .persistent()
            .set(&DataKey::Allowlisted(account.clone()), &allowed);
        AllowlistUpdated { account, allowed }.publish(&env);
        Ok(())
    }

    /// Testnet stand-in for the issuer's KYC desk, so that anyone can try the regulated asset:
    /// an account allowlists itself. Off unless the faucet is on, and it cannot undo a
    /// revocation by the issuer.
    pub fn demo_onboard(env: Env, account: Address) -> Result<(), TokenError> {
        account.require_auth();
        if Self::asset_flags(env.clone()).faucet_cap == 0 {
            return Err(TokenError::FaucetDisabled);
        }
        let key = DataKey::Allowlisted(account.clone());
        if env.storage().persistent().get(&key) == Some(false) {
            return Err(TokenError::NotAllowlisted);
        }
        env.storage().persistent().set(&key, &true);
        AllowlistUpdated {
            account,
            allowed: true,
        }
        .publish(&env);
        Ok(())
    }

    pub fn is_allowlisted(env: Env, account: Address) -> bool {
        let required: bool = env
            .storage()
            .instance()
            .get(&DataKey::AllowlistRequired)
            .unwrap_or(false);
        if !required {
            return true;
        }
        env.storage()
            .persistent()
            .get(&DataKey::Allowlisted(account))
            .unwrap_or(false)
    }

    pub fn set_frozen(env: Env, account: Address, frozen: bool) -> Result<(), TokenError> {
        let admin = Self::get_admin(&env)?;
        admin.require_auth();
        env.storage()
            .persistent()
            .set(&DataKey::Frozen(account.clone()), &frozen);
        FreezeUpdated { account, frozen }.publish(&env);
        Ok(())
    }

    pub fn is_frozen(env: Env, account: Address) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::Frozen(account))
            .unwrap_or(false)
    }

    pub fn mint(env: Env, to: Address, amount: i128) -> Result<(), TokenError> {
        let admin = Self::get_admin(&env)?;
        admin.require_auth();
        Self::internal_mint(&env, &to, amount)
    }

    /// Public testnet faucet bounded by faucet_cap per call (respects allowlist and freeze flags).
    pub fn faucet(env: Env, to: Address, amount: i128) -> Result<(), TokenError> {
        let _ = Self::get_admin(&env)?;
        let cap: i128 = env
            .storage()
            .instance()
            .get(&DataKey::FaucetCap)
            .unwrap_or(0);
        if cap == 0 {
            return Err(TokenError::FaucetDisabled);
        }
        if amount <= 0 || amount > cap {
            return Err(TokenError::FaucetCapExceeded);
        }
        Self::internal_mint(&env, &to, amount)
    }

    /// Stellar AUTH_CLAWBACK_ENABLED semantics: issuer can unilaterally claw back tokens from ANY
    /// holder (including smart contract vaults and frozen accounts), burning them from circulation.
    pub fn clawback(env: Env, from: Address, amount: i128) -> Result<(), TokenError> {
        let admin = Self::get_admin(&env)?;
        admin.require_auth();

        let enabled: bool = env
            .storage()
            .instance()
            .get(&DataKey::ClawbackEnabled)
            .unwrap_or(false);
        if !enabled {
            return Err(TokenError::ClawbackDisabled);
        }
        if amount <= 0 {
            return Err(TokenError::InvalidAmount);
        }

        let bal = Self::read_balance(&env, &from);
        if bal < amount {
            return Err(TokenError::InsufficientBalance);
        }
        let new_bal = bal.checked_sub(amount).ok_or(TokenError::MathOverflow)?;
        Self::write_balance(&env, &from, new_bal);

        let supply: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalSupply)
            .unwrap_or(0);
        let new_supply = supply.checked_sub(amount).ok_or(TokenError::MathOverflow)?;
        env.storage()
            .instance()
            .set(&DataKey::TotalSupply, &new_supply);

        ClawbackEvent {
            from,
            amount,
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(())
    }

    pub fn total_supply(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::TotalSupply)
            .unwrap_or(0)
    }

    pub fn asset_flags(env: Env) -> AssetFlags {
        AssetFlags {
            allowlist_required: env
                .storage()
                .instance()
                .get(&DataKey::AllowlistRequired)
                .unwrap_or(false),
            clawback_enabled: env
                .storage()
                .instance()
                .get(&DataKey::ClawbackEnabled)
                .unwrap_or(false),
            faucet_cap: env
                .storage()
                .instance()
                .get(&DataKey::FaucetCap)
                .unwrap_or(0),
        }
    }

    // --- Standard SEP-41 Token Interface ---

    pub fn allowance(env: Env, from: Address, spender: Address) -> i128 {
        let key = DataKey::Allowance(AllowanceKey { from, spender });
        if let Some(val) = env
            .storage()
            .temporary()
            .get::<DataKey, AllowanceValue>(&key)
        {
            if val.expiration_ledger >= env.ledger().sequence() {
                return val.amount;
            }
        }
        0
    }

    pub fn approve(
        env: Env,
        from: Address,
        spender: Address,
        amount: i128,
        expiration_ledger: u32,
    ) -> Result<(), TokenError> {
        from.require_auth();
        if amount < 0 {
            return Err(TokenError::InvalidAmount);
        }
        if amount > 0 && expiration_ledger < env.ledger().sequence() {
            return Err(TokenError::AllowanceExpired);
        }
        let key = DataKey::Allowance(AllowanceKey { from, spender });
        env.storage().temporary().set(
            &key,
            &AllowanceValue {
                amount,
                expiration_ledger,
            },
        );
        if amount > 0 {
            let live_for = expiration_ledger.saturating_sub(env.ledger().sequence());
            if live_for > 0 {
                env.storage()
                    .temporary()
                    .extend_ttl(&key, live_for, live_for);
            }
        }
        Ok(())
    }

    pub fn balance(env: Env, id: Address) -> i128 {
        Self::read_balance(&env, &id)
    }

    pub fn transfer(env: Env, from: Address, to: Address, amount: i128) -> Result<(), TokenError> {
        from.require_auth();
        Self::internal_transfer(&env, &from, &to, amount)
    }

    pub fn transfer_from(
        env: Env,
        spender: Address,
        from: Address,
        to: Address,
        amount: i128,
    ) -> Result<(), TokenError> {
        spender.require_auth();
        if amount < 0 {
            return Err(TokenError::InvalidAmount);
        }
        Self::spend_allowance(&env, &from, &spender, amount)?;
        Self::internal_transfer(&env, &from, &to, amount)
    }

    pub fn burn(env: Env, from: Address, amount: i128) -> Result<(), TokenError> {
        from.require_auth();
        Self::internal_burn(&env, &from, amount)
    }

    pub fn burn_from(
        env: Env,
        spender: Address,
        from: Address,
        amount: i128,
    ) -> Result<(), TokenError> {
        spender.require_auth();
        if amount <= 0 {
            return Err(TokenError::InvalidAmount);
        }
        Self::spend_allowance(&env, &from, &spender, amount)?;
        Self::internal_burn(&env, &from, amount)
    }

    pub fn decimals(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::Decimals)
            .unwrap_or(7)
    }

    pub fn name(env: Env) -> Result<String, TokenError> {
        env.storage()
            .instance()
            .get(&DataKey::Name)
            .ok_or(TokenError::NotInitialized)
    }

    pub fn symbol(env: Env) -> Result<String, TokenError> {
        env.storage()
            .instance()
            .get(&DataKey::Symbol)
            .ok_or(TokenError::NotInitialized)
    }
}
