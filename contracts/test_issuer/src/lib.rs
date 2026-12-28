#![no_std]
//! The issuer's side of the demo, and nothing else is simulated here: the assets are classic
//! Stellar assets, and freezing or clawing back is done by the network's own Stellar Asset
//! Contract. This contract is their administrator. It adds what a judge without a wallet needs:
//! a faucet that anyone can call, in place of an issuer's onboarding.

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, token::StellarAssetClient, Address, Env,
    Vec,
};

const DAY_LEDGERS: u32 = 17_280; // 5-second ledgers
const TTL_EXTEND_TO: u32 = 30 * DAY_LEDGERS;
const TTL_THRESHOLD: u32 = TTL_EXTEND_TO - DAY_LEDGERS;

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    FaucetCap,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum IssuerError {
    InvalidAmount = 1,
}

#[contract]
pub struct TestIssuerContract;

#[contractimpl]
impl TestIssuerContract {
    pub fn __constructor(env: Env, admin: Address, faucet_cap: i128) {
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&DataKey::FaucetCap, &faucet_cap);
    }

    /// Opens the trustline, authorizes the account and mints, for each (asset, amount). An amount
    /// of zero only opens the account to the asset. The caller must be the receiver.
    pub fn faucet(env: Env, to: Address, grants: Vec<(Address, i128)>) -> Result<(), IssuerError> {
        to.require_auth();
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        let cap: i128 = env.storage().instance().get(&DataKey::FaucetCap).unwrap();
        for (asset, amount) in grants.iter() {
            if !(0..=cap).contains(&amount) {
                return Err(IssuerError::InvalidAmount);
            }
            let asset = StellarAssetClient::new(&env, &asset);
            asset.trust(&to);
            asset.set_authorized(&to, &true);
            if amount > 0 {
                asset.mint(&to, &amount);
            }
        }
        Ok(())
    }

    /// Takes tokens back from any holder, a contract included.
    pub fn clawback(env: Env, asset: Address, from: Address, amount: i128) {
        Self::admin(&env).require_auth();
        StellarAssetClient::new(&env, &asset).clawback(&from, &amount);
    }

    /// Approves a holder, or freezes one.
    pub fn set_authorized(env: Env, asset: Address, holder: Address, authorized: bool) {
        Self::admin(&env).require_auth();
        StellarAssetClient::new(&env, &asset).set_authorized(&holder, &authorized);
    }

    fn admin(env: &Env) -> Address {
        env.storage().instance().get(&DataKey::Admin).unwrap()
    }
}

#[cfg(test)]
mod test;
