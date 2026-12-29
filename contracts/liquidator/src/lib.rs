#![allow(clippy::too_many_arguments)]
#![no_std]
//! Liquidates a Blend loan backed by a tokenized fund, and is out of the fund before the
//! transaction ends. The liquidator lends the cash for that one transaction and gets it back with
//! the profit. It never holds the fund, so the issuer approves this contract once instead of
//! approving every liquidator. Nothing stays here between calls, and nobody administers it.

use soroban_sdk::{
    auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation},
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype,
    token::TokenClient,
    vec, Address, Env, IntoVal, Map, Symbol, Val, Vec,
};

/// Blend's request numbers.
const WITHDRAW_COLLATERAL: u32 = 3;
const REPAY: u32 = 5;
const FILL_LIQUIDATION: u32 = 6;
/// Asks Blend for all of the collateral: it caps a withdrawal at what the position holds. Blend
/// multiplies the amount by 10^12 first, and a fund with 18 decimals needs all the room there is.
const EVERYTHING: i128 = i128::MAX / 1_000_000_000_000;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Request {
    pub request_type: u32,
    pub address: Address,
    pub amount: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Positions {
    pub liabilities: Map<u32, i128>,
    pub collateral: Map<u32, i128>,
    pub supply: Map<u32, i128>,
}

#[contractclient(name = "PoolClient")]
#[allow(dead_code)]
pub trait PoolInterface {
    fn submit_with_allowance(
        env: Env,
        from: Address,
        spender: Address,
        to: Address,
        requests: Vec<Request>,
    ) -> Positions;
}

#[contractclient(name = "VaultClient")]
#[allow(dead_code)]
pub trait VaultInterface {
    fn get_state(env: Env) -> Map<Symbol, Val>;
    fn redeem(env: Env, from: Address, rwa_amount: i128, min_usdc_out: i128) -> i128;
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum LiquidatorError {
    InvalidAmount = 1,
    /// The auction pays with something the vault does not buy, or the cash did not cover the debt.
    PositionLeftOpen = 2,
    ProfitTooSmall = 3,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Liquidated {
    #[topic]
    pub pool: Address,
    #[topic]
    pub borrower: Address,
    #[topic]
    pub liquidator: Address,
    pub debt_repaid: i128,
    pub rwa_sold: i128,
    pub usdc_back: i128,
    pub profit: i128,
}

#[contract]
pub struct LiquidatorContract;

#[contractimpl]
impl LiquidatorContract {
    /// Fills `percent` of the liquidation auction of `borrower` in `pool` with up to `cash` USDC,
    /// sells the collateral to `vault`, and returns all the cash and the profit to `liquidator`.
    /// Everything is undone if the profit is below `min_profit`.
    pub fn liquidate(
        env: Env,
        liquidator: Address,
        pool: Address,
        borrower: Address,
        percent: u32,
        vault: Address,
        cash: i128,
        min_profit: i128,
    ) -> Result<i128, LiquidatorError> {
        liquidator.require_auth();
        if cash <= 0 || min_profit < 0 {
            return Err(LiquidatorError::InvalidAmount);
        }
        let this = env.current_contract_address();
        let vault_client = VaultClient::new(&env, &vault);
        let state = vault_client.get_state();
        let token = |name| -> Address {
            let key = Symbol::new(&env, name);
            state.get_unchecked(key).into_val(&env)
        };
        let (usdc_id, rwa_id) = (token("usdc_token"), token("rwa_token"));
        let usdc = TokenClient::new(&env, &usdc_id);
        let rwa = TokenClient::new(&env, &rwa_id);

        usdc.transfer(&liquidator, &this, &cash);
        let now = env.ledger().sequence();
        usdc.approve(&this, &pool, &cash, &now);
        let request = |request_type, address: &Address, amount| Request {
            request_type,
            address: address.clone(),
            amount,
        };
        let left = PoolClient::new(&env, &pool).submit_with_allowance(
            &this,
            &this,
            &this,
            &vec![
                &env,
                request(FILL_LIQUIDATION, &borrower, percent as i128),
                request(REPAY, &usdc_id, cash),
                request(WITHDRAW_COLLATERAL, &rwa_id, EVERYTHING),
            ],
        );
        if !left.liabilities.is_empty() || !left.collateral.is_empty() {
            return Err(LiquidatorError::PositionLeftOpen);
        }
        usdc.approve(&this, &pool, &0, &now);
        let debt_repaid = cash - usdc.balance(&this);

        let rwa_sold = rwa.balance(&this);
        env.authorize_as_current_contract(vec![
            &env,
            InvokerContractAuthEntry::Contract(SubContractInvocation {
                context: ContractContext {
                    contract: rwa_id,
                    fn_name: Symbol::new(&env, "transfer"),
                    args: (this.clone(), vault, rwa_sold).into_val(&env),
                },
                sub_invocations: Vec::new(&env),
            }),
        ]);
        vault_client.redeem(&this, &rwa_sold, &0);

        // The minimum above is zero because this is the only number that matters.
        let usdc_back = usdc.balance(&this);
        let profit = usdc_back - cash;
        if profit < min_profit {
            return Err(LiquidatorError::ProfitTooSmall);
        }
        usdc.transfer(&this, &liquidator, &usdc_back);

        Liquidated {
            pool,
            borrower,
            liquidator,
            debt_repaid,
            rwa_sold,
            usdc_back,
            profit,
        }
        .publish(&env);
        Ok(profit)
    }
}

#[cfg(test)]
mod test;
