extern crate std;

use crate::{
    Closed, Deal, Lent, Offered, RepoContract, RepoContractClient, RepoError, Rolled, Settled,
    Terms,
};
use clearexit_oracle_guard::{Asset as GuardAsset, OracleGuardContract};
use clearexit_price_feed::{Asset, PriceFeedContract, PriceFeedContractClient};
use clearexit_vault::{ClearExitVaultContract, ClearExitVaultContractClient};
use soroban_sdk::{
    testutils::{Address as _, Events as _, IssuerFlags, Ledger as _, MockAuth, MockAuthInvoke},
    token::{StellarAssetClient, TokenClient},
    vec, Address, Env, Event as _, IntoVal,
};

const ONE: i128 = 10_000_000;
const HOUR: u64 = 3_600;
const NAV: i128 = 10_425_000; // 1.0425 USDC
const TERMS: Terms = Terms {
    collateral: 1_000 * ONE,
    cash: 1_000 * ONE,
    repurchase: 10_001_200_000, // 1,000.12 USDC: a night at 4.4% a year
    term: HOUR,
};

struct Weekend {
    env: Env,
    usdc: StellarAssetClient<'static>,
    rwa: StellarAssetClient<'static>,
    vault: ClearExitVaultContractClient<'static>,
    repo: RepoContractClient<'static>,
    borrower: Address,
    lender: Address,
}

impl Weekend {
    /// A fund whose issuer approves its holders, a vault with 10,000 USDC, a borrower with 1,000
    /// shares and a lender with cash. The issuer has never heard of the lender.
    fn new() -> Self {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().with_mut(|l| {
            l.timestamp = 1_800_000_000;
            l.sequence_number = 1_000;
            l.max_entry_ttl = 3_110_400;
            l.min_persistent_entry_ttl = 2_073_600;
        });
        let admin = Address::generate(&env);
        let asset = |flags: &[IssuerFlags]| {
            let sac = env.register_stellar_asset_contract_v2(Address::generate(&env));
            flags.iter().for_each(|f| sac.issuer().set_flag(*f));
            StellarAssetClient::new(&env, &sac.address())
        };
        use IssuerFlags::*;
        let usdc = asset(&[RevocableFlag]);
        let rwa = asset(&[RequiredFlag, RevocableFlag, ClawbackEnabledFlag]);
        let base = Asset::Stellar(usdc.address.clone());
        let feed = env.register(PriceFeedContract, (&admin, &admin, 7_u32, base));
        PriceFeedContractClient::new(&env, &feed).attest_nav(
            &admin,
            &Asset::Stellar(rwa.address.clone()),
            &NAV,
            &0,
            &(env.ledger().timestamp() + 96 * HOUR),
        );
        let priced = GuardAsset::Stellar(rwa.address.clone());
        let guard = env.register(
            OracleGuardContract,
            (
                &admin,
                priced,
                vec![&env, feed],
                1_u32,
                HOUR,
                200_u32,
                50_u32,
            ),
        );
        let (fee, quarantine, reserve, delay) = (25_u32, 500_u32, 1_000_u32, 24 * HOUR);
        let vault = env.register(
            ClearExitVaultContract,
            (
                &admin,
                &rwa.address,
                &usdc.address,
                &guard,
                fee,
                quarantine,
                reserve,
                delay,
            ),
        );
        let (borrower, lender) = (Address::generate(&env), Address::generate(&env));
        let repo = env.register(RepoContract, (&borrower, &vault));
        for holder in [&vault, &repo, &borrower] {
            rwa.set_authorized(holder, &true);
        }
        rwa.mint(&borrower, &TERMS.collateral);
        usdc.mint(&lender, &(5_000 * ONE));
        let lp = Address::generate(&env);
        usdc.mint(&lp, &(10_000 * ONE));
        let w = Weekend {
            vault: ClearExitVaultContractClient::new(&env, &vault),
            repo: RepoContractClient::new(&env, &repo),
            env,
            usdc,
            rwa,
            borrower,
            lender,
        };
        w.vault.deposit_usdc(&lp, &(10_000 * ONE));
        w
    }

    fn lent() -> Self {
        let w = Self::new();
        w.repo.offer(&TERMS);
        w.repo.lend(&w.lender, &TERMS);
        w
    }

    fn pass(&self, secs: u64) {
        self.env.ledger().with_mut(|l| l.timestamp += secs);
    }

    fn cash(&self, who: &Address) -> i128 {
        TokenClient::new(&self.env, &self.usdc.address).balance(who)
    }

    fn shares(&self, who: &Address) -> i128 {
        TokenClient::new(&self.env, &self.rwa.address).balance(who)
    }

    /// Nothing is left in the contract, and it is ready for the next deal.
    fn is_empty(&self) -> bool {
        let repo = &self.repo.address;
        self.repo.get_deal().is_none() && (self.cash(repo), self.shares(repo)) == (0, 0)
    }
}

#[test]
fn cash_for_an_hour_and_the_shares_come_back() {
    let w = Weekend::new();
    let start = w.env.ledger().timestamp();
    let said = |event: soroban_sdk::xdr::ContractEvent| {
        assert_eq!(
            w.env
                .events()
                .all()
                .filter_by_contract(&w.repo.address)
                .events(),
            [event]
        );
    };
    w.repo.offer(&TERMS);
    let (borrower, lender) = (w.borrower.clone(), w.lender.clone());
    said(
        Offered {
            borrower: borrower.clone(),
            terms: TERMS,
        }
        .to_xdr(&w.env, &w.repo.address),
    );
    assert_eq!(w.shares(&w.repo.address), TERMS.collateral);

    // The hour counts from the loan, not from the offer.
    w.pass(HOUR);
    let maturity = w.repo.lend(&w.lender, &TERMS);
    let (cash, owed) = (TERMS.cash, TERMS.repurchase);
    said(
        Lent {
            borrower: borrower.clone(),
            lender: lender.clone(),
            cash,
            owed,
            maturity,
        }
        .to_xdr(&w.env, &w.repo.address),
    );
    assert_eq!(maturity, start + 2 * HOUR);
    let deal = Deal {
        terms: TERMS,
        lender: Some(lender.clone()),
        maturity,
        owed,
    };
    assert_eq!(w.repo.get_deal(), Some(deal));
    assert_eq!(
        (w.cash(&borrower), w.cash(&lender)),
        (cash, 5_000 * ONE - cash)
    );

    w.usdc.mint(&borrower, &(owed - cash));
    assert_eq!(w.repo.repay(), TERMS.collateral);
    said(
        Closed {
            borrower: borrower.clone(),
            usdc_paid: owed,
            rwa_returned: TERMS.collateral,
        }
        .to_xdr(&w.env, &w.repo.address),
    );
    assert_eq!(
        (w.cash(&borrower), w.shares(&borrower)),
        (0, TERMS.collateral)
    );
    assert_eq!(w.cash(&lender), 5_000 * ONE - cash + owed);
    assert!(w.is_empty());
    w.repo.offer(&TERMS); // and again
}

/// Sunday, and the borrower is gone. The lender may not hold the fund, and gets its dollars.
#[test]
fn a_lender_the_issuer_never_approved_is_paid_in_dollars_when_the_borrower_is_not() {
    let w = Weekend::lent();
    assert!(!w.rwa.authorized(&w.lender));
    w.pass(HOUR - 1);
    assert_eq!(
        w.repo.try_settle(&TERMS.collateral, &0),
        Err(Ok(RepoError::NotDueYet))
    );
    w.pass(1);
    let quote = w.vault.preview_redeem(&TERMS.collateral).net_usdc;
    let too_much = w.repo.try_settle(&TERMS.collateral, &(quote + 1));
    assert!(too_much.is_err(), "the vault holds to the minimum");
    assert_eq!(w.repo.settle(&TERMS.collateral, &quote), TERMS.repurchase);
    let told = Settled {
        borrower: w.borrower.clone(),
        lender: w.lender.clone(),
        rwa_sold: TERMS.collateral,
        to_lender: TERMS.repurchase,
        to_borrower: quote - TERMS.repurchase,
        still_owed: 0,
    };
    assert_eq!(
        w.env
            .events()
            .all()
            .filter_by_contract(&w.repo.address)
            .events(),
        [told.to_xdr(&w.env, &w.repo.address)]
    );
    assert_eq!(
        w.cash(&w.lender),
        5_000 * ONE - TERMS.cash + TERMS.repurchase
    );
    assert_eq!(w.cash(&w.borrower), TERMS.cash + quote - TERMS.repurchase);
    assert!(w.is_empty() && w.vault.check_invariants().all_hold);
}

#[test]
fn rolled_hour_by_hour_over_a_weekend_and_repaid_on_monday() {
    let w = Weekend::lent();
    let mut owed = TERMS.repurchase;
    for _ in 0..48 {
        w.pass(HOUR);
        owed += 50_000;
        let maturity = w.repo.roll(&owed, &HOUR);
        assert_eq!(maturity, w.env.ledger().timestamp() + HOUR);
        let told = Rolled {
            borrower: w.borrower.clone(),
            lender: w.lender.clone(),
            owed,
            maturity,
        };
        assert_eq!(
            w.env.events().all().events(),
            [told.to_xdr(&w.env, &w.repo.address)]
        );
        assert_eq!(w.repo.try_settle(&ONE, &0), Err(Ok(RepoError::NotDueYet)));
    }
    w.usdc.mint(&w.borrower, &(owed - TERMS.cash));
    w.repo.repay();
    assert_eq!(w.cash(&w.lender), 5_000 * ONE - TERMS.cash + owed);
    assert!(w.is_empty());
}

#[test]
fn an_offer_nobody_took_costs_nothing_to_withdraw() {
    let w = Weekend::new();
    w.repo.offer(&TERMS);
    assert_eq!(w.repo.try_roll(&1, &1), Err(Ok(RepoError::NothingOwed)));
    assert_eq!(w.repo.try_settle(&1, &0), Err(Ok(RepoError::NothingOwed)));
    assert_eq!(w.repo.repay(), TERMS.collateral);
    assert_eq!(
        (w.cash(&w.borrower), w.shares(&w.borrower)),
        (0, TERMS.collateral)
    );
    assert!(w.is_empty());
    assert_eq!(w.repo.try_repay(), Err(Ok(RepoError::NoDeal)));
    assert_eq!(
        w.repo.try_lend(&w.lender, &TERMS),
        Err(Ok(RepoError::NoDeal))
    );
}

#[test]
fn the_lender_gets_the_terms_it_signed_or_nothing() {
    let w = Weekend::new();
    w.repo.offer(&TERMS);
    assert_eq!(w.repo.try_offer(&TERMS), Err(Ok(RepoError::DealOpen)));
    let changed = [
        Terms {
            collateral: TERMS.collateral + 1,
            ..TERMS
        },
        Terms {
            cash: TERMS.cash - 1,
            ..TERMS
        },
        Terms {
            repurchase: TERMS.repurchase + 1,
            ..TERMS
        },
        Terms {
            term: TERMS.term - 1,
            ..TERMS
        },
    ];
    for terms in changed {
        assert_eq!(
            w.repo.try_lend(&w.lender, &terms),
            Err(Ok(RepoError::TermsChanged))
        );
    }
    w.rwa.clawback(&w.repo.address, &1);
    assert_eq!(
        w.repo.try_lend(&w.lender, &TERMS),
        Err(Ok(RepoError::CollateralMissing))
    );
    w.rwa.mint(&w.repo.address, &1);
    w.repo.lend(&w.lender, &TERMS);
    assert_eq!(
        w.repo.try_lend(&w.lender, &TERMS),
        Err(Ok(RepoError::AlreadyLent))
    );
}

#[test]
fn terms_that_make_no_sense_are_refused() {
    let w = Weekend::new();
    let nonsense = [
        Terms {
            collateral: 0,
            ..TERMS
        },
        Terms {
            cash: 0,
            repurchase: 0,
            ..TERMS
        },
        Terms {
            repurchase: TERMS.cash - 1,
            ..TERMS
        },
        Terms { term: 0, ..TERMS },
        Terms {
            term: u64::MAX,
            ..TERMS
        },
    ];
    for terms in nonsense {
        assert_eq!(w.repo.try_offer(&terms), Err(Ok(RepoError::InvalidTerms)));
    }
    let free = Terms {
        repurchase: TERMS.cash,
        ..TERMS
    };
    w.repo.offer(&free);
    w.repo.lend(&w.lender, &free);
    for (repurchase, term) in [(0, 1), (1, 0), (1, u64::MAX)] {
        let refused = w.repo.try_roll(&repurchase, &term);
        assert_eq!(refused, Err(Ok(RepoError::InvalidTerms)));
    }
    w.repo.roll(&1, &1);
}

/// The vault can be short of cash: the shares go in slices, and what was not needed comes back.
#[test]
fn sold_in_slices_until_the_lender_is_whole() {
    let w = Weekend::lent();
    w.pass(HOUR);
    let first = w.repo.settle(&(400 * ONE), &0);
    assert!(first < TERMS.repurchase && w.cash(&w.borrower) == TERMS.cash);
    assert_eq!(w.repo.get_deal().unwrap().owed, TERMS.repurchase - first);
    let second = w.repo.settle(&(570 * ONE), &0);
    assert_eq!(first + second, TERMS.repurchase);
    assert_eq!(w.repo.try_settle(&ONE, &0), Err(Ok(RepoError::NothingOwed)));
    let cash = w.cash(&w.borrower);
    assert!(cash > TERMS.cash);
    w.usdc.set_authorized(&w.borrower, &false); // nothing is owed, so no dollar has to move
    assert_eq!(w.repo.repay(), 30 * ONE);
    assert_eq!(
        (w.cash(&w.borrower), w.shares(&w.borrower)),
        (cash, 30 * ONE)
    );
    assert!(w.is_empty());
}

/// The issuer keeps its powers, and what it takes is the lender's risk. The debt stays written.
#[test]
fn after_a_clawback_the_lender_gets_what_is_left_and_is_still_owed_the_rest() {
    let w = Weekend::lent();
    w.rwa.clawback(&w.repo.address, &(500 * ONE));
    w.pass(HOUR);
    let got = w.repo.settle(&(500 * ONE), &0);
    let left = TERMS.repurchase - got;
    assert!(got > 0 && left > 0);
    assert_eq!(w.repo.get_deal().unwrap().owed, left);
    assert_eq!(w.repo.try_offer(&TERMS), Err(Ok(RepoError::DealOpen)));
    w.rwa.set_authorized(&w.borrower, &false); // paying a debt takes no approval to hold the fund
    assert_eq!(w.repo.repay(), 0);
    assert_eq!(
        w.cash(&w.lender),
        5_000 * ONE - TERMS.cash + TERMS.repurchase
    );
    assert!(w.is_empty());
}

/// Neither side can hold the other hostage by not being able to receive money.
#[test]
fn a_frozen_account_stops_nobody_else() {
    let w = Weekend::lent();
    w.usdc.mint(&w.borrower, &(TERMS.repurchase - TERMS.cash));
    w.usdc.set_authorized(&w.lender, &false);
    w.repo.repay();
    assert_eq!(w.shares(&w.borrower), TERMS.collateral);
    assert_eq!(w.repo.held(&w.lender), TERMS.repurchase);
    assert!(w.repo.try_collect(&w.lender).is_err());

    // The next deal goes ahead with that money still here, and this time the borrower is frozen.
    let other = Address::generate(&w.env);
    w.usdc.mint(&other, &TERMS.cash);
    w.repo.offer(&TERMS);
    w.repo.lend(&other, &TERMS);
    w.usdc.set_authorized(&w.borrower, &false);
    w.rwa.set_authorized(&w.borrower, &false);
    w.pass(HOUR);
    let quote = w.vault.preview_redeem(&TERMS.collateral).net_usdc;
    assert_eq!(w.repo.settle(&TERMS.collateral, &0), TERMS.repurchase);
    assert_eq!(w.cash(&other), TERMS.repurchase);

    for (who, amount) in [
        (&w.lender, TERMS.repurchase),
        (&w.borrower, quote - TERMS.repurchase),
    ] {
        w.usdc.set_authorized(who, &true);
        let before = w.cash(who);
        assert_eq!(w.repo.collect(who), amount);
        assert_eq!(w.cash(who), before + amount);
        assert_eq!(w.repo.try_collect(who), Err(Ok(RepoError::NothingOwed)));
    }
    assert!(w.is_empty());
}

#[test]
fn each_step_wants_the_signature_of_whoever_it_binds() {
    let w = Weekend::lent();
    w.pass(HOUR);
    let signs = |who: &Address, name: &'static str, args: soroban_sdk::Vec<soroban_sdk::Val>| {
        w.env.mock_auths(&[MockAuth {
            address: who,
            invoke: &MockAuthInvoke {
                contract: &w.repo.address,
                fn_name: name,
                args,
                sub_invokes: &[],
            },
        }]);
    };
    let roll = (TERMS.repurchase, HOUR);
    for one in [&w.borrower, &w.lender] {
        signs(one, "roll", roll.into_val(&w.env));
        assert!(
            w.repo.try_roll(&roll.0, &roll.1).is_err(),
            "a roll takes two"
        );
    }
    signs(&w.borrower, "settle", (ONE, 0_i128).into_val(&w.env));
    assert!(w.repo.try_settle(&ONE, &0).is_err());
    signs(&w.lender, "repay", ().into_val(&w.env));
    assert!(w.repo.try_repay().is_err());

    // The lender's signature is enough to be paid: the contract signs for its own shares.
    signs(
        &w.lender,
        "settle",
        (TERMS.collateral, 0_i128).into_val(&w.env),
    );
    assert_eq!(w.repo.settle(&TERMS.collateral, &0), TERMS.repurchase);

    signs(&w.lender, "offer", (TERMS,).into_val(&w.env));
    assert!(w.repo.try_offer(&TERMS).is_err());
}

#[test]
fn it_stays_alive_for_thirty_days_after_the_last_step() {
    use soroban_sdk::testutils::storage::Instance as _;
    let w = Weekend::lent();
    w.env
        .ledger()
        .with_mut(|l| l.sequence_number += 2_073_600 - 29 * 17_280 + 1);
    w.repo.get_parties();
    let ttl = w
        .env
        .as_contract(&w.repo.address, || w.env.storage().instance().get_ttl());
    assert!(ttl >= 30 * 17_280);
}
