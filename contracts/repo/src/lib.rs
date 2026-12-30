#![no_std]
//! A repo on a tokenized fund: cash now, against shares that come back when it is repaid. The
//! lender needs no approval from the issuer, because it never touches a share. If nobody repays,
//! this contract sells the shares to a ClearExit vault, whatever day it is, and the lender gets
//! dollars.
//!
//! One contract per borrower, one deal at a time: the issuer approves an account of a client it
//! already knows, and what it freezes or claws back there reaches no other deal. Nobody
//! administers it.

use soroban_sdk::{
    auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation},
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype,
    token::TokenClient,
    vec, Address, Env, IntoVal, Map, Symbol, Val, Vec,
};

const DAY_LEDGERS: u32 = 17_280; // 5-second ledgers
const TTL_EXTEND_TO: u32 = 30 * DAY_LEDGERS;
const TTL_THRESHOLD: u32 = TTL_EXTEND_TO - DAY_LEDGERS;

#[contractclient(name = "VaultClient")]
#[allow(dead_code)]
pub trait VaultInterface {
    fn get_state(env: Env) -> Map<Symbol, Val>;
    fn redeem(env: Env, from: Address, rwa_amount: i128, min_usdc_out: i128) -> i128;
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum RepoError {
    InvalidTerms = 1,
    /// The last deal is not closed yet.
    DealOpen = 2,
    NoDeal = 3,
    /// The offer is not the one the lender signed for.
    TermsChanged = 4,
    /// The issuer took shares back after the offer was made.
    CollateralMissing = 5,
    AlreadyLent = 6,
    /// Nobody has lent, or everything has been paid.
    NothingOwed = 7,
    NotDueYet = 8,
}

/// What the borrower offers and the lender signs.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Terms {
    /// Shares of the fund.
    pub collateral: i128,
    /// USDC the borrower gets.
    pub cash: i128,
    /// USDC the borrower pays back.
    pub repurchase: i128,
    /// Seconds, counted from the moment somebody lends.
    pub term: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Deal {
    pub terms: Terms,
    pub lender: Option<Address>,
    pub maturity: u64,
    pub owed: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Parties {
    pub borrower: Address,
    pub vault: Address,
    pub rwa_token: Address,
    pub usdc_token: Address,
}

#[contracttype]
enum DataKey {
    Parties,
    Deal,
    /// USDC that its owner could not receive when it was due.
    Held(Address),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offered {
    #[topic]
    pub borrower: Address,
    pub terms: Terms,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lent {
    #[topic]
    pub borrower: Address,
    #[topic]
    pub lender: Address,
    pub cash: i128,
    pub owed: i128,
    pub maturity: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rolled {
    #[topic]
    pub borrower: Address,
    #[topic]
    pub lender: Address,
    pub owed: i128,
    pub maturity: u64,
}

/// The deal is over and the shares are back with the borrower.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Closed {
    #[topic]
    pub borrower: Address,
    pub usdc_paid: i128,
    pub rwa_returned: i128,
}

/// The borrower did not pay, and shares were sold to the vault.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settled {
    #[topic]
    pub borrower: Address,
    #[topic]
    pub lender: Address,
    pub rwa_sold: i128,
    pub to_lender: i128,
    pub to_borrower: i128,
    pub still_owed: i128,
}

#[contract]
pub struct RepoContract;

impl RepoContract {
    fn parties(env: &Env) -> Parties {
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage().instance().get(&DataKey::Parties).unwrap()
    }

    fn deal(env: &Env) -> Result<Deal, RepoError> {
        let deal = env.storage().instance().get(&DataKey::Deal);
        deal.ok_or(RepoError::NoDeal)
    }

    /// The deal and its lender, while there is a debt.
    fn debt(env: &Env) -> Result<(Deal, Address), RepoError> {
        let deal = Self::deal(env)?;
        match deal.lender.clone() {
            Some(lender) if deal.owed > 0 => Ok((deal, lender)),
            _ => Err(RepoError::NothingOwed),
        }
    }

    fn save(env: &Env, deal: &Deal) {
        env.storage().instance().set(&DataKey::Deal, deal);
    }

    /// Pays, or keeps the money for its owner: a lender who cannot receive USDC must not be able
    /// to keep the borrower's shares here, nor the other way round.
    fn pay(env: &Env, usdc: &TokenClient, to: &Address, amount: i128) {
        if amount == 0 {
            return;
        }
        let sent = usdc.try_transfer(&env.current_contract_address(), to, &amount);
        if matches!(sent, Ok(Ok(()))) {
            return;
        }
        let key = DataKey::Held(to.clone());
        let store = env.storage().persistent();
        store.set(&key, &(Self::held(env.clone(), to.clone()) + amount));
        store.extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }
}

#[contractimpl]
impl RepoContract {
    /// The fund and the dollar are the ones the vault trades.
    pub fn __constructor(env: Env, borrower: Address, vault: Address) {
        let state = VaultClient::new(&env, &vault).get_state();
        let token = |name| -> Address {
            let key = Symbol::new(&env, name);
            state.get_unchecked(key).into_val(&env)
        };
        let parties = Parties {
            borrower,
            rwa_token: token("rwa_token"),
            usdc_token: token("usdc_token"),
            vault,
        };
        env.storage().instance().set(&DataKey::Parties, &parties);
    }

    /// The borrower leaves the shares here and says what it wants for them. Anyone may lend.
    pub fn offer(env: Env, terms: Terms) -> Result<(), RepoError> {
        let p = Self::parties(&env);
        p.borrower.require_auth();
        if Self::deal(&env).is_ok() {
            return Err(RepoError::DealOpen);
        }
        if terms.collateral <= 0 || terms.cash <= 0 || terms.repurchase < terms.cash {
            return Err(RepoError::InvalidTerms);
        }
        if terms.term == 0 || env.ledger().timestamp().checked_add(terms.term).is_none() {
            return Err(RepoError::InvalidTerms);
        }
        TokenClient::new(&env, &p.rwa_token).transfer(
            &p.borrower,
            env.current_contract_address(),
            &terms.collateral,
        );
        Self::save(
            &env,
            &Deal {
                terms: terms.clone(),
                lender: None,
                maturity: 0,
                owed: 0,
            },
        );
        Offered {
            borrower: p.borrower,
            terms,
        }
        .publish(&env);
        Ok(())
    }

    /// The cash goes from the lender to the borrower, on exactly these terms or not at all.
    pub fn lend(env: Env, lender: Address, terms: Terms) -> Result<u64, RepoError> {
        lender.require_auth();
        let p = Self::parties(&env);
        let mut deal = Self::deal(&env)?;
        if deal.lender.is_some() {
            return Err(RepoError::AlreadyLent);
        }
        if deal.terms != terms {
            return Err(RepoError::TermsChanged);
        }
        let here = TokenClient::new(&env, &p.rwa_token).balance(&env.current_contract_address());
        if here < terms.collateral {
            return Err(RepoError::CollateralMissing);
        }
        TokenClient::new(&env, &p.usdc_token).transfer(&lender, &p.borrower, &terms.cash);
        deal.lender = Some(lender.clone());
        deal.maturity = env.ledger().timestamp() + terms.term;
        deal.owed = terms.repurchase;
        Self::save(&env, &deal);
        Lent {
            borrower: p.borrower,
            lender,
            cash: terms.cash,
            owed: deal.owed,
            maturity: deal.maturity,
        }
        .publish(&env);
        Ok(deal.maturity)
    }

    /// The same deal for another term, with a new amount to pay back. Both sign. No money and no
    /// share moves.
    pub fn roll(env: Env, repurchase: i128, term: u64) -> Result<u64, RepoError> {
        let p = Self::parties(&env);
        let (mut deal, lender) = Self::debt(&env)?;
        p.borrower.require_auth();
        lender.require_auth();
        let maturity = env.ledger().timestamp().checked_add(term);
        if repurchase <= 0 || term == 0 {
            return Err(RepoError::InvalidTerms);
        }
        deal.maturity = maturity.ok_or(RepoError::InvalidTerms)?;
        deal.owed = repurchase;
        Self::save(&env, &deal);
        Rolled {
            borrower: p.borrower,
            lender,
            owed: repurchase,
            maturity: deal.maturity,
        }
        .publish(&env);
        Ok(deal.maturity)
    }

    /// The borrower pays what is owed and takes back every share that is here. If nobody has lent
    /// yet, nothing is owed and this withdraws the offer. Late is fine, until the shares are sold.
    /// Returns the shares.
    pub fn repay(env: Env) -> Result<i128, RepoError> {
        let p = Self::parties(&env);
        p.borrower.require_auth();
        let deal = Self::deal(&env)?;
        let this = env.current_contract_address();
        if let Ok((_, lender)) = Self::debt(&env) {
            let usdc = TokenClient::new(&env, &p.usdc_token);
            usdc.transfer(&p.borrower, &this, &deal.owed);
            Self::pay(&env, &usdc, &lender, deal.owed);
        }
        let rwa = TokenClient::new(&env, &p.rwa_token);
        let shares = rwa.balance(&this);
        if shares > 0 {
            rwa.transfer(&this, &p.borrower, &shares);
        }
        env.storage().instance().remove(&DataKey::Deal);
        Closed {
            borrower: p.borrower,
            usdc_paid: deal.owed,
            rwa_returned: shares,
        }
        .publish(&env);
        Ok(shares)
    }

    /// The deal is due and nobody paid: the lender has `rwa_amount` of the shares sold to the
    /// vault. The lender is paid first and the borrower gets the rest. When the vault is short of
    /// cash, part of the shares can go now and the others later. Returns what the lender got.
    pub fn settle(env: Env, rwa_amount: i128, min_usdc_out: i128) -> Result<i128, RepoError> {
        let p = Self::parties(&env);
        let (mut deal, lender) = Self::debt(&env)?;
        lender.require_auth();
        if env.ledger().timestamp() < deal.maturity {
            return Err(RepoError::NotDueYet);
        }
        let this = env.current_contract_address();
        env.authorize_as_current_contract(vec![
            &env,
            InvokerContractAuthEntry::Contract(SubContractInvocation {
                context: ContractContext {
                    contract: p.rwa_token.clone(),
                    fn_name: Symbol::new(&env, "transfer"),
                    args: (this.clone(), p.vault.clone(), rwa_amount).into_val(&env),
                },
                sub_invocations: Vec::new(&env),
            }),
        ]);
        let proceeds = VaultClient::new(&env, &p.vault).redeem(&this, &rwa_amount, &min_usdc_out);

        let to_lender = proceeds.min(deal.owed);
        let to_borrower = proceeds - to_lender;
        let usdc = TokenClient::new(&env, &p.usdc_token);
        Self::pay(&env, &usdc, &lender, to_lender);
        Self::pay(&env, &usdc, &p.borrower, to_borrower);
        deal.owed -= to_lender;
        // Shares that were not needed wait for the borrower, and a debt that is left stays written.
        if deal.owed == 0 && TokenClient::new(&env, &p.rwa_token).balance(&this) == 0 {
            env.storage().instance().remove(&DataKey::Deal);
        } else {
            Self::save(&env, &deal);
        }
        Settled {
            borrower: p.borrower,
            lender,
            rwa_sold: rwa_amount,
            to_lender,
            to_borrower,
            still_owed: deal.owed,
        }
        .publish(&env);
        Ok(to_lender)
    }

    /// Sends `owner` the USDC it could not receive when it was due. Anyone may ask.
    pub fn collect(env: Env, owner: Address) -> Result<i128, RepoError> {
        let p = Self::parties(&env);
        let amount = Self::held(env.clone(), owner.clone());
        if amount == 0 {
            return Err(RepoError::NothingOwed);
        }
        let key = DataKey::Held(owner.clone());
        env.storage().persistent().remove(&key);
        TokenClient::new(&env, &p.usdc_token).transfer(
            &env.current_contract_address(),
            &owner,
            &amount,
        );
        Ok(amount)
    }

    pub fn held(env: Env, owner: Address) -> i128 {
        let key = DataKey::Held(owner);
        env.storage().persistent().get(&key).unwrap_or(0)
    }

    pub fn get_parties(env: Env) -> Parties {
        Self::parties(&env)
    }

    pub fn get_deal(env: Env) -> Option<Deal> {
        Self::deal(&env).ok()
    }
}

#[cfg(test)]
mod test;
