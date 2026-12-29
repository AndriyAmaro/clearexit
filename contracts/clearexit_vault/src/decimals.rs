//! Funds on Stellar do not agree on decimals: SAFO has 5, BENJI 7, JQQQ and deJTRSY 18. The vault
//! has to pay the same dollars for the same shares whatever the token counts in.

use super::test::{deploy_vault, Harness, ONE, PRICE_100};
use super::*;
extern crate std;
use soroban_sdk::{testutils::Address as _, Address, Env};

mod fund {
    use soroban_sdk::{contract, contractimpl, symbol_short, Address, Env};

    /// The least a fund token can be, with the decimals it is told to have.
    #[contract]
    pub struct Fund;

    #[contractimpl]
    impl Fund {
        pub fn __constructor(env: Env, decimals: u32) {
            env.storage()
                .instance()
                .set(&symbol_short!("decimals"), &decimals);
        }
        pub fn decimals(env: Env) -> u32 {
            env.storage()
                .instance()
                .get(&symbol_short!("decimals"))
                .unwrap()
        }
        pub fn balance(env: Env, id: Address) -> i128 {
            env.storage().persistent().get(&id).unwrap_or(0)
        }
        pub fn mint(env: Env, to: Address, amount: i128) {
            let held = Self::balance(env.clone(), to.clone());
            env.storage().persistent().set(&to, &(held + amount));
        }
        pub fn transfer(env: Env, from: Address, to: Address, amount: i128) {
            from.require_auth();
            Self::mint(env.clone(), from, -amount);
            Self::mint(env, to, amount);
        }
    }
}
use fund::{Fund, FundClient};

/// $1 billion of cash and five million shares at $100: the size of the funds this is for.
#[test]
fn the_same_shares_are_worth_the_same_dollars_whatever_the_token_counts_in() {
    for decimals in [0, 2, 5, 6, 7, 9, 18] {
        let env = Env::default();
        let h = Harness::setup(&env);
        h.set_all_prices(PRICE_100, env.ledger().timestamp());
        let unit = 10_i128.pow(decimals);
        let fund = env.register(Fund, (decimals,));
        let shares_of_fund = FundClient::new(&env, &fund);
        let tokens = (&fund, &h.usdc_addr, &h.guard_addr);
        let vault = deploy_vault(&env, &h.admin, tokens, (30, 500, 0));
        let vault = ClearExitVaultContractClient::new(&env, &vault);
        let [lp, late, holder, desk] = [(); 4].map(|_| Address::generate(&env));

        h.mint_usdc(&lp, 1_000_000_000 * ONE);
        let shares = vault.deposit_usdc(&lp, &(1_000_000_000 * ONE));
        shares_of_fund.mint(&holder, &(5_000_000 * unit));
        let quote = vault.preview_redeem(&(5_000_000 * unit));
        assert_eq!(quote.gross_usdc, 500_000_000 * ONE, "{decimals} decimals");
        let paid = vault.redeem(&holder, &(5_000_000 * unit), &0);
        assert_eq!(paid, 498_500_000 * ONE); // $500 million minus 0.30%

        // Half of the $1.5 million fee is the LP's, so the pool is worth $1,000,750,000.
        h.mint_usdc(&late, 1_000_750_000 * ONE);
        assert_eq!(vault.deposit_usdc(&late, &(1_000_750_000 * ONE)), shares);
        h.mint_usdc(&desk, 100_000_000 * ONE);
        let cost = vault.settle_rwa(&desk, &(1_000_000 * unit), &(100_000_000 * ONE));
        assert!(cost > 99_000_000 * ONE && cost < 100_000_000 * ONE);

        // Both leave with half of the four million shares left, one in kind and one as a claim.
        assert_eq!(vault.withdraw_pro_rata(&lp, &shares).1, 2_000_000 * unit);
        vault.withdraw_usdc(&late, &(shares / 2));
        assert_eq!(vault.claim_of(&late), 1_000_000 * unit);
        assert!(vault.redeem_claim(&late, &0) > 99_000_000 * ONE);
        assert!(vault.check_invariants().all_hold);
    }
}

#[test]
fn a_token_the_vault_cannot_count_is_refused_when_the_vault_is_created() {
    let refused = |rwa_decimals: u32, usdc_decimals: u32| {
        let env = Env::default();
        let h = Harness::setup(&env);
        let rwa = env.register(Fund, (rwa_decimals,));
        let usdc = env.register(Fund, (usdc_decimals,));
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            deploy_vault(&env, &h.admin, (&rwa, &usdc, &h.guard_addr), (30, 500, 0))
        }))
        .is_err()
    };
    assert!(!refused(18, 7));
    assert!(refused(19, 7));
    assert!(refused(7, 6));
}
