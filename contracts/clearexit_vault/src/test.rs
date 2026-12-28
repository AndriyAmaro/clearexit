use super::*;
use clearexit_oracle_guard::{
    Asset as GuardAsset, OracleError, OracleGuardContract, OracleGuardContractClient,
    REASON_DEVIATION_EXCEEDED, REASON_MANUAL_TRIP, REASON_STALE_OR_INSUFFICIENT,
};
use clearexit_price_feed::{
    Asset as FeedAsset, FeedError, PriceFeedContract, PriceFeedContractClient,
};
use clearexit_regulated_token::{RegulatedTokenContract, RegulatedTokenContractClient, TokenError};
use soroban_sdk::{
    testutils::{Address as _, Ledger, MuxedAddress as _},
    Address, Env, MuxedAddress, String, Symbol, Vec,
};

pub const ONE: i128 = 10_000_000; // 1.0000000 (7 decimals)
pub const PRICE_100: i128 = 1_000_000_000; // $100.00 (7 decimals)

pub struct Harness<'a> {
    pub env: &'a Env,
    pub admin: Address,
    pub updater: Address,
    pub rwa_addr: Address,
    pub usdc_addr: Address,
    pub feed1_addr: Address,
    pub feed2_addr: Address,
    pub feed3_addr: Address,
    pub guard_addr: Address,
    pub vault_addr: Address,
}

impl<'a> Harness<'a> {
    pub fn setup(env: &'a Env) -> Self {
        env.mock_all_auths();
        env.ledger().with_mut(|li| {
            li.timestamp = 1_760_000_000;
            li.sequence_number = 100;
        });

        let admin = Address::generate(env);
        let updater = Address::generate(env);

        let rwa_addr = env.register(RegulatedTokenContract, ());
        let usdc_addr = env.register(RegulatedTokenContract, ());
        let feed1_addr = env.register(PriceFeedContract, ());
        let feed2_addr = env.register(PriceFeedContract, ());
        let feed3_addr = env.register(PriceFeedContract, ());
        let guard_addr = env.register(OracleGuardContract, ());
        let vault_addr = env.register(ClearExitVaultContract, ());

        // Regulated RWA token: allowlist_required = true, clawback_enabled = true
        let rwa = RegulatedTokenContractClient::new(env, &rwa_addr);
        rwa.initialize(
            &admin,
            &7,
            &String::from_str(env, "Tokenized US Treasury Bill"),
            &String::from_str(env, "tTBILL"),
            &true,
            &true,
            &(10_000 * ONE),
        );

        // Stablecoin token: allowlist_required = false, clawback_enabled = true (for USDC clawback stress tests)
        let usdc = RegulatedTokenContractClient::new(env, &usdc_addr);
        usdc.initialize(
            &admin,
            &7,
            &String::from_str(env, "Test USD Coin"),
            &String::from_str(env, "tUSDC"),
            &false,
            &true,
            &(1_000_000 * ONE),
        );

        // Allowlist the vault to hold tTBILL
        rwa.set_allowlisted(&vault_addr, &true);

        // Initialize 3 independent SEP-40 price feeds with mixed decimals (7, 8, 14)
        let base_usd = FeedAsset::Other(Symbol::new(env, "USD"));
        PriceFeedContractClient::new(env, &feed1_addr).initialize(&admin, &updater, &7, &base_usd);
        PriceFeedContractClient::new(env, &feed2_addr).initialize(&admin, &updater, &8, &base_usd);
        PriceFeedContractClient::new(env, &feed3_addr).initialize(&admin, &updater, &14, &base_usd);

        let now = env.ledger().timestamp();
        let asset_feed = FeedAsset::Stellar(rwa_addr.clone());
        // Feed 1 (7 dec): $100.00
        PriceFeedContractClient::new(env, &feed1_addr).set_price(
            &updater,
            &asset_feed,
            &1_000_000_000,
            &now,
        );
        // Feed 2 (8 dec): $100.10
        PriceFeedContractClient::new(env, &feed2_addr).set_price(
            &updater,
            &asset_feed,
            &10_010_000_000,
            &now,
        );
        // Feed 3 (14 dec, Reflector-style): $100.20
        PriceFeedContractClient::new(env, &feed3_addr).set_price(
            &updater,
            &asset_feed,
            &10_020_000_000_000_000,
            &now,
        );

        let mut feeds = Vec::new(env);
        feeds.push_back(feed1_addr.clone());
        feeds.push_back(feed2_addr.clone());
        feeds.push_back(feed3_addr.clone());

        OracleGuardContractClient::new(env, &guard_addr).initialize(
            &admin,
            &GuardAsset::Stellar(rwa_addr.clone()),
            &feeds,
            &2,   // quorum 2 of 3
            &300, // max_age_sec = 5 minutes
            &100, // max_deviation_bps = 1.00%
        );

        ClearExitVaultContractClient::new(env, &vault_addr).initialize(
            &admin,
            &rwa_addr,
            &usdc_addr,
            &guard_addr,
            &30,    // 0.30% redemption fee
            &500,   // 5.00% clawback quarantine threshold
            &0,     // min_liquidity_bps = 0%
            &3_600, // 1 hour governance timelock
        );

        Self {
            env,
            admin,
            updater,
            rwa_addr,
            usdc_addr,
            feed1_addr,
            feed2_addr,
            feed3_addr,
            guard_addr,
            vault_addr,
        }
    }

    pub fn rwa(&self) -> RegulatedTokenContractClient<'a> {
        RegulatedTokenContractClient::new(self.env, &self.rwa_addr)
    }

    pub fn usdc(&self) -> RegulatedTokenContractClient<'a> {
        RegulatedTokenContractClient::new(self.env, &self.usdc_addr)
    }

    pub fn feed1(&self) -> PriceFeedContractClient<'a> {
        PriceFeedContractClient::new(self.env, &self.feed1_addr)
    }

    pub fn feed2(&self) -> PriceFeedContractClient<'a> {
        PriceFeedContractClient::new(self.env, &self.feed2_addr)
    }

    pub fn feed3(&self) -> PriceFeedContractClient<'a> {
        PriceFeedContractClient::new(self.env, &self.feed3_addr)
    }

    pub fn guard(&self) -> OracleGuardContractClient<'a> {
        OracleGuardContractClient::new(self.env, &self.guard_addr)
    }

    pub fn vault(&self) -> ClearExitVaultContractClient<'a> {
        ClearExitVaultContractClient::new(self.env, &self.vault_addr)
    }

    pub fn set_all_prices(&self, p7: i128, ts: u64) {
        let asset = FeedAsset::Stellar(self.rwa_addr.clone());
        self.feed1().set_price(&self.updater, &asset, &p7, &ts);
        self.feed2()
            .set_price(&self.updater, &asset, &(p7 * 10), &ts);
        self.feed3()
            .set_price(&self.updater, &asset, &(p7 * 10_000_000), &ts);
    }

    pub fn allowlist_and_mint_rwa(&self, user: &Address, amount: i128) {
        self.rwa().set_allowlisted(user, &true);
        self.rwa().mint(user, &amount);
    }

    pub fn advance(&self, secs: u64) {
        self.env.ledger().with_mut(|li| li.timestamp += secs);
    }

    pub fn mint_usdc(&self, user: &Address, amount: i128) {
        self.usdc().mint(user, &amount);
    }
}

// ============================================================================
// 1. SEP-40 Price Feed Tests
// ============================================================================

#[test]
fn test_price_feed_sep40_interface_and_auth() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());

    assert_eq!(h.feed1().decimals(), 7);
    assert_eq!(h.feed2().decimals(), 8);
    assert_eq!(h.feed3().decimals(), 14);
    assert_eq!(h.feed1().assets().len(), 1);
    assert_eq!(h.feed1().base(), FeedAsset::Other(Symbol::new(&env, "USD")));

    let pd = h.feed1().lastprice(&asset).unwrap();
    assert_eq!(pd.price, 1_000_000_000);

    // Unauthorized caller cannot update price
    let rando = Address::generate(&env);
    let res = h
        .feed1()
        .try_set_price(&rando, &asset, &1_000_000_000, &env.ledger().timestamp());
    assert_eq!(res, Err(Ok(FeedError::Unauthorized)));

    // Non-positive price rejected
    let res = h
        .feed1()
        .try_set_price(&h.updater, &asset, &0, &env.ledger().timestamp());
    assert_eq!(res, Err(Ok(FeedError::InvalidPrice)));
}

#[test]
fn test_price_feed_reinit_and_invalid_decimals_rejected() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let base = FeedAsset::Other(Symbol::new(&env, "USD"));

    assert_eq!(
        h.feed1().try_initialize(&h.admin, &h.updater, &7, &base),
        Err(Ok(FeedError::AlreadyInitialized))
    );

    let fresh_feed = env.register(PriceFeedContract, ());
    let client = PriceFeedContractClient::new(&env, &fresh_feed);
    assert_eq!(
        client.try_initialize(&h.admin, &h.updater, &19, &base),
        Err(Ok(FeedError::InvalidDecimals))
    );
}

// ============================================================================
// 2. Multi-Oracle Guard & Circuit Breaker Tests
// ============================================================================

#[test]
fn test_oracle_guard_mixed_decimal_median_3_of_3() {
    let env = Env::default();
    let h = Harness::setup(&env);

    // Feeds: $100.00 (7 dec), $100.10 (8 dec), $100.20 (14 dec)
    let safe = h.guard().get_safe_price();
    assert_eq!(safe.median_price, 1_001_000_000); // $100.10
    assert_eq!(safe.min_price, 1_000_000_000);
    assert_eq!(safe.max_price, 1_002_000_000);
    assert_eq!(safe.fresh_feeds, 3);
    assert_eq!(safe.total_feeds, 3);
    assert!(safe.spread_bps <= 20); // ~0.20%
}

#[test]
fn test_oracle_guard_2_of_3_quorum_when_one_feed_stale() {
    let env = Env::default();
    let h = Harness::setup(&env);

    // Advance time by 350s (past 300s max_age_sec) and refresh only feed1 and feed2
    let new_ts = env.ledger().timestamp() + 350;
    env.ledger().with_mut(|li| li.timestamp = new_ts);
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());
    h.feed1()
        .set_price(&h.updater, &asset, &1_000_000_000, &new_ts);
    h.feed2()
        .set_price(&h.updater, &asset, &10_020_000_000, &new_ts); // $100.20

    let safe = h.guard().get_safe_price();
    assert_eq!(safe.fresh_feeds, 2);
    assert_eq!(safe.median_price, 1_001_000_000); // average of 100.00 and 100.20
}

#[test]
fn test_oracle_guard_rejects_stale_below_quorum_and_trips_breaker() {
    let env = Env::default();
    let h = Harness::setup(&env);

    // Advance time by 400s -> all 3 feeds stale
    env.ledger().with_mut(|li| li.timestamp += 400);
    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::StaleOrInsufficientFeeds))
    );

    // Permissionless keeper latches the circuit breaker
    assert!(h.guard().evaluate_and_trip());
    let cfg = h.guard().get_config();
    assert!(cfg.circuit_breaker_tripped);
    assert_eq!(cfg.trip_reason, REASON_STALE_OR_INSUFFICIENT);

    // Even after refreshing feeds, breaker stays latched until admin resets
    let now = env.ledger().timestamp();
    h.set_all_prices(PRICE_100, now);
    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::CircuitBreakerActive))
    );

    // Admin resets circuit breaker now that feeds are healthy
    let safe = h.guard().reset_circuit_breaker();
    assert_eq!(safe.median_price, PRICE_100);
    assert!(!h.guard().get_config().circuit_breaker_tripped);
}

#[test]
fn test_oracle_guard_rejects_15pct_manipulation_and_blocks_reset_while_attacked() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let now = env.ledger().timestamp();
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());

    // Attack feed3 with +15% manipulated price ($115.00 in 14 decimals)
    h.feed3()
        .set_price(&h.updater, &asset, &11_500_000_000_000_000, &now);

    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::OracleDeviationExceeded))
    );

    // Latch circuit breaker
    assert!(h.guard().evaluate_and_trip());
    assert_eq!(
        h.guard().get_config().trip_reason,
        REASON_DEVIATION_EXCEEDED
    );

    // Admin CANNOT reset breaker while feed3 is still attacked
    assert_eq!(
        h.guard().try_reset_circuit_breaker(),
        Err(Ok(OracleError::OracleDeviationExceeded))
    );

    // Restore feed3 to $100.15 -> admin reset succeeds
    h.feed3()
        .set_price(&h.updater, &asset, &10_015_000_000_000_000, &now);
    let safe = h.guard().reset_circuit_breaker();
    assert_eq!(safe.median_price, 1_001_000_000);
}

#[test]
fn test_oracle_guard_manual_trip_and_two_step_admin_transfer() {
    let env = Env::default();
    let h = Harness::setup(&env);

    h.guard().manual_trip();
    assert!(h.guard().get_config().circuit_breaker_tripped);
    assert_eq!(h.guard().get_config().trip_reason, REASON_MANUAL_TRIP);

    let new_admin = Address::generate(&env);
    h.guard().propose_admin(&new_admin);
    assert_eq!(
        h.guard().get_config().pending_admin,
        Some(new_admin.clone())
    );
    h.guard().accept_admin();
    assert_eq!(h.guard().get_config().admin, new_admin);
    assert_eq!(h.guard().get_config().pending_admin, None);
}

#[test]
fn test_oracle_guard_invalid_init_configs() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let guard_id = env.register(OracleGuardContract, ());
    let guard = OracleGuardContractClient::new(&env, &guard_id);
    let empty: Vec<Address> = Vec::new(&env);

    assert_eq!(
        guard.try_initialize(
            &admin,
            &GuardAsset::Stellar(token.clone()),
            &empty,
            &1,
            &300,
            &100
        ),
        Err(Ok(OracleError::InvalidConfig))
    );

    let mut one_feed = Vec::new(&env);
    one_feed.push_back(Address::generate(&env));
    // quorum > feeds
    assert_eq!(
        guard.try_initialize(
            &admin,
            &GuardAsset::Stellar(token.clone()),
            &one_feed,
            &2,
            &300,
            &100
        ),
        Err(Ok(OracleError::InvalidConfig))
    );
    // deviation > 5000 bps
    assert_eq!(
        guard.try_initialize(
            &admin,
            &GuardAsset::Stellar(token),
            &one_feed,
            &1,
            &300,
            &5001
        ),
        Err(Ok(OracleError::InvalidConfig))
    );
}

// ============================================================================
// 3. Regulated Token (SEP-41 + Allowlist + Freeze + Clawback) Tests
// ============================================================================

#[test]
fn test_regulated_token_allowlist_and_freeze_enforcement() {
    let env = Env::default();
    let h = Harness::setup(&env);

    let alice = Address::generate(&env);
    let bob = Address::generate(&env);

    // Non-allowlisted mint fails
    assert_eq!(
        h.rwa().try_mint(&alice, &(10 * ONE)),
        Err(Ok(TokenError::NotAllowlisted))
    );

    // Allowlist alice, mint succeeds, transfer to non-allowlisted bob fails
    h.rwa().set_allowlisted(&alice, &true);
    h.rwa().mint(&alice, &(10 * ONE));
    assert_eq!(
        h.rwa().try_transfer(&alice, &bob, &(5 * ONE)),
        Err(Ok(TokenError::NotAllowlisted))
    );

    // Allowlist bob -> transfer succeeds
    h.rwa().set_allowlisted(&bob, &true);
    h.rwa().transfer(&alice, &bob, &(4 * ONE));
    assert_eq!(h.rwa().balance(&alice), 6 * ONE);
    assert_eq!(h.rwa().balance(&bob), 4 * ONE);

    // Freeze alice -> transfer & burn fail
    h.rwa().set_frozen(&alice, &true);
    assert_eq!(
        h.rwa().try_transfer(&alice, &bob, &ONE),
        Err(Ok(TokenError::AccountFrozen))
    );
    assert_eq!(
        h.rwa().try_burn(&alice, &ONE),
        Err(Ok(TokenError::AccountFrozen))
    );

    // Issuer clawback STILL works on a frozen account (real Stellar semantics)
    h.rwa().clawback(&alice, &(2 * ONE));
    assert_eq!(h.rwa().balance(&alice), 4 * ONE);
    assert_eq!(h.rwa().total_supply(), 8 * ONE);
}

#[test]
fn test_regulated_token_allowance_expiration_and_faucet() {
    let env = Env::default();
    let h = Harness::setup(&env);

    let alice = Address::generate(&env);
    let spender = Address::generate(&env);
    let bob = Address::generate(&env);

    // Faucet respects cap
    h.usdc().faucet(&alice, &(500 * ONE));
    assert_eq!(h.usdc().balance(&alice), 500 * ONE);
    assert_eq!(
        h.usdc().try_faucet(&alice, &(2_000_000 * ONE)),
        Err(Ok(TokenError::FaucetCapExceeded))
    );

    // Approve & transfer_from
    h.usdc().approve(&alice, &spender, &(200 * ONE), &150);
    assert_eq!(h.usdc().allowance(&alice, &spender), 200 * ONE);
    h.usdc().transfer_from(&spender, &alice, &bob, &(120 * ONE));
    assert_eq!(h.usdc().allowance(&alice, &spender), 80 * ONE);
    assert_eq!(h.usdc().balance(&bob), 120 * ONE);

    // Approving with an already-expired ledger returns AllowanceExpired
    assert_eq!(
        h.usdc().try_approve(&alice, &spender, &(10 * ONE), &99),
        Err(Ok(TokenError::AllowanceExpired))
    );

    // Advance ledger past expiration_ledger -> temporary storage entry evicted, allowance returns 0 and transfer_from fails
    env.ledger().with_mut(|li| li.sequence_number = 151);
    assert_eq!(h.usdc().allowance(&alice, &spender), 0);
    assert!(h
        .usdc()
        .try_transfer_from(&spender, &alice, &bob, &ONE)
        .is_err());
}

#[test]
fn test_regulated_token_clawback_disabled_rejects() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let alice = Address::generate(&env);
    let tok_id = env.register(RegulatedTokenContract, ());
    let tok = RegulatedTokenContractClient::new(&env, &tok_id);

    tok.initialize(
        &admin,
        &7,
        &String::from_str(&env, "Plain Token"),
        &String::from_str(&env, "PLN"),
        &false,
        &false,
        &0,
    );
    tok.mint(&alice, &(100 * ONE));
    assert_eq!(
        tok.try_clawback(&alice, &(10 * ONE)),
        Err(Ok(TokenError::ClawbackDisabled))
    );
    assert_eq!(
        tok.try_faucet(&alice, &(10 * ONE)),
        Err(Ok(TokenError::FaucetDisabled))
    );
}

// ============================================================================
// 4. ClearExit Vault: Happy Path, Fees, Settlement, Protocol 30 MuxedAddress
// ============================================================================

#[test]
fn test_vault_happy_path_deposit_redeem_settle_withdraw_with_fees() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp()); // exact $100.00

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    let settler = Address::generate(&env);

    // 1. LP deposits 50,000 tUSDC
    h.mint_usdc(&lp, 50_000 * ONE);
    let shares = h.vault().deposit_usdc(&lp, &(50_000 * ONE));
    assert_eq!(shares, 50_000 * ONE);
    assert_eq!(h.vault().shares_of(&lp), shares);

    // 2. RWA holder redeems 100 tTBILL ($10,000 gross, 0.30% fee = $30, net = $9,970)
    h.allowlist_and_mint_rwa(&holder, 100 * ONE);
    let preview = h.vault().preview_redeem(&(100 * ONE));
    assert_eq!(preview.gross_usdc, 10_000 * ONE);
    assert_eq!(preview.fee_usdc, 30 * ONE);
    assert_eq!(preview.net_usdc, 9_970 * ONE);
    assert!(preview.executable);

    let out = h.vault().redeem(&holder, &(100 * ONE), &(9_970 * ONE));
    assert_eq!(out, 9_970 * ONE);
    assert_eq!(h.usdc().balance(&holder), 9_970 * ONE);
    assert_eq!(h.rwa().balance(&h.vault_addr), 100 * ONE);

    // 3. Allowlisted market maker settles 100 tTBILL for 10,000 tUSDC
    h.rwa().set_allowlisted(&settler, &true);
    h.mint_usdc(&settler, 10_000 * ONE);
    let paid = h
        .vault()
        .settle_rwa(&settler, &(100 * ONE), &(10_000 * ONE));
    assert_eq!(paid, 10_000 * ONE);
    assert_eq!(h.rwa().balance(&settler), 100 * ONE);

    // 4. LP withdraws all shares -> gets 50,000 + 30 fee = 50,030 tUSDC!
    let withdrawn = h.vault().withdraw_usdc(&lp, &shares);
    assert_eq!(withdrawn, 50_030 * ONE);
    assert_eq!(h.usdc().balance(&lp), 50_030 * ONE);

    let inv = h.vault().check_invariants();
    assert!(inv.all_hold);
}

#[test]
fn test_vault_protocol30_redeem_muxed_with_and_without_id() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    let treasury = Address::generate(&env);

    h.mint_usdc(&lp, 50_000 * ONE);
    h.vault().deposit_usdc(&lp, &(50_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 20 * ONE);

    // CAP-84 MuxedAddress with u64 invoice/account routing ID = 42001
    let muxed_to = MuxedAddress::new(treasury.clone(), 42_001);
    let out1 = h
        .vault()
        .redeem_muxed(&holder, &muxed_to, &(10 * ONE), &(990 * ONE));
    assert_eq!(out1, 997 * ONE);
    assert_eq!(h.usdc().balance(&treasury), 997 * ONE);

    // Plain Address converted to MuxedAddress (id == None)
    let plain_to = MuxedAddress::from(treasury.clone());
    let out2 = h
        .vault()
        .redeem_muxed(&holder, &plain_to, &(10 * ONE), &(990 * ONE));
    assert_eq!(out2, 997 * ONE);
    assert_eq!(h.usdc().balance(&treasury), 1_994 * ONE);

    let state = h.vault().get_state();
    assert_eq!(state.total_redeemed_rwa, 20 * ONE);
    assert_eq!(state.total_redeemed_usdc, 1_994 * ONE);
}

#[test]
fn test_vault_multiple_lps_fair_share_accounting_across_fees() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp1 = Address::generate(&env);
    let lp2 = Address::generate(&env);
    let holder = Address::generate(&env);
    let settler = Address::generate(&env);

    // LP1 deposits 10,000 tUSDC
    h.mint_usdc(&lp1, 10_000 * ONE);
    let s1 = h.vault().deposit_usdc(&lp1, &(10_000 * ONE));

    // Redemption generates $30 fee (100 tTBILL -> $9,970 out)
    h.allowlist_and_mint_rwa(&holder, 100 * ONE);
    h.vault().redeem(&holder, &(100 * ONE), &0);

    // Settle RWA so vault NAV is 10,030 tUSDC
    h.rwa().set_allowlisted(&settler, &true);
    h.mint_usdc(&settler, 10_000 * ONE);
    h.vault()
        .settle_rwa(&settler, &(100 * ONE), &(10_000 * ONE));

    // LP2 deposits 10,030 tUSDC -> must get exact same shares as LP1 (cannot steal LP1's prior fees!)
    h.mint_usdc(&lp2, 10_030 * ONE);
    let s2 = h.vault().deposit_usdc(&lp2, &(10_030 * ONE));
    assert_eq!(s2, s1);

    let out1 = h.vault().withdraw_usdc(&lp1, &s1);
    let out2 = h.vault().withdraw_usdc(&lp2, &s2);
    assert_eq!(out1, 10_030 * ONE);
    assert_eq!(out2, 10_030 * ONE);
}

// ============================================================================
// 5. Live Oracle Attack Protection Tests
// ============================================================================

#[test]
fn test_vault_blocks_redemption_on_oracle_manipulation_and_recovers() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 50_000 * ONE);
    h.vault().deposit_usdc(&lp, &(50_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 10 * ONE);

    // Attack feed3 with +15% price ($115.00 in 14 decimals)
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());
    h.feed3().set_price(
        &h.updater,
        &asset,
        &11_500_000_000_000_000,
        &env.ledger().timestamp(),
    );

    // Redemption MUST fail on-chain
    assert!(h.vault().try_redeem(&holder, &(10 * ONE), &0).is_err());
    assert_eq!(h.rwa().balance(&holder), 10 * ONE);
    assert_eq!(h.usdc().balance(&holder), 0);

    // Keeper latches circuit breaker
    assert!(h.guard().evaluate_and_trip());

    // Restore feed3 and reset breaker -> redemption now succeeds
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    h.guard().reset_circuit_breaker();
    let out = h.vault().redeem(&holder, &(10 * ONE), &(990 * ONE));
    assert_eq!(out, 997 * ONE);
}

#[test]
fn test_vault_blocks_redemption_on_stale_oracle() {
    let env = Env::default();
    let h = Harness::setup(&env);

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 50_000 * ONE);
    h.vault().deposit_usdc(&lp, &(50_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 10 * ONE);

    // Advance ledger beyond 300s staleness window
    env.ledger().with_mut(|li| li.timestamp += 301);
    assert!(h.vault().try_redeem(&holder, &(10 * ONE), &0).is_err());
    assert_eq!(h.usdc().balance(&holder), 0);
}

// ============================================================================
// 6. Clawback-Immune Accounting & Auto-Quarantine Tests
// ============================================================================

#[test]
fn test_vault_reconciles_20pct_rwa_clawback_quarantines_and_never_bricks_lps() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp1 = Address::generate(&env);
    let lp2 = Address::generate(&env);
    let holder = Address::generate(&env);

    h.mint_usdc(&lp1, 10_000 * ONE);
    h.mint_usdc(&lp2, 10_000 * ONE);
    let s1 = h.vault().deposit_usdc(&lp1, &(10_000 * ONE));
    let s2 = h.vault().deposit_usdc(&lp2, &(10_000 * ONE));

    // Holder redeems 50 tTBILL -> vault holds 15,015 tUSDC and 50 tTBILL
    h.allowlist_and_mint_rwa(&holder, 50 * ONE);
    let out = h.vault().redeem(&holder, &(50 * ONE), &0);
    assert_eq!(out, 4_985 * ONE);

    // ISSUER CLAWS BACK 10 tTBILL (20% of vault's RWA > 5% quarantine threshold!)
    h.rwa().clawback(&h.vault_addr, &(10 * ONE));

    // Audit view detects unreconciled shortfall before any tx even runs
    let summary_before = h.vault().get_clawback_summary();
    assert_eq!(summary_before.unreconciled_rwa_shortfall, 10 * ONE);
    assert!(!h.vault().check_invariants().no_unreconciled_clawback);

    // Permissionless reconcile (or any LP withdrawal) absorbs shortfall & activates quarantine
    let delta = h.vault().reconcile_clawback();
    assert_eq!(delta.rwa_shortfall, 10 * ONE);
    assert_eq!(delta.usdc_shortfall, 0);
    assert!(delta.quarantined_now);

    let state = h.vault().get_state();
    assert!(state.quarantined);
    assert_eq!(state.booked_rwa, 40 * ONE);
    assert_eq!(state.total_clawback_loss_rwa, 10 * ONE);
    assert_eq!(state.clawback_events_count, 1);

    // New deposits and redemptions are blocked during quarantine
    h.mint_usdc(&lp1, 100 * ONE);
    assert_eq!(
        h.vault().try_deposit_usdc(&lp1, &(100 * ONE)),
        Err(Ok(VaultError::VaultQuarantined))
    );
    h.allowlist_and_mint_rwa(&holder, ONE);
    assert_eq!(
        h.vault().try_redeem(&holder, &ONE, &0),
        Err(Ok(VaultError::VaultQuarantined))
    );

    // BOTH LPs can STILL exit their exact pro-rata share (never bricked!)
    h.rwa().set_allowlisted(&lp1, &true);
    let (u1, r1) = h.vault().withdraw_pro_rata(&lp1, &s1);
    assert_eq!(u1, 75_075_000_000); // half of 15,015 tUSDC
    assert_eq!(r1, 20 * ONE); // half of remaining 40 tTBILL

    // LP2 is NOT allowlisted for tTBILL, so LP2 uses withdraw_usdc and still exits cleanly!
    let u2 = h.vault().withdraw_usdc(&lp2, &s2);
    assert_eq!(u2, 75_075_000_000);

    assert!(h.vault().check_invariants().all_hold);
}

#[test]
fn test_vault_salami_clawback_triggers_quarantine_cumulatively() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 50_000 * ONE);
    h.vault().deposit_usdc(&lp, &(50_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 100 * ONE);
    h.vault().redeem(&holder, &(100 * ONE), &0);

    // 1st clawback: 3% (3 tTBILL < 5% threshold) -> reconciles, NOT quarantined
    h.rwa().clawback(&h.vault_addr, &(3 * ONE));
    let d1 = h.vault().reconcile_clawback();
    assert_eq!(d1.rwa_shortfall, 3 * ONE);
    assert!(!d1.quarantined_now);

    // 2nd clawback: 3% (cumulative 6% >= 5% threshold) -> triggers quarantine!
    h.rwa().clawback(&h.vault_addr, &(3 * ONE));
    let d2 = h.vault().reconcile_clawback();
    assert_eq!(d2.rwa_shortfall, 3 * ONE);
    assert!(d2.quarantined_now);
    assert_eq!(h.vault().get_state().clawback_events_count, 2);

    // Governance clears quarantine -> vault resumes cleanly
    h.vault().clear_quarantine();
    assert!(!h.vault().get_state().quarantined);
}

#[test]
fn test_vault_survives_100pct_rwa_clawback_and_usdc_clawback() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp1 = Address::generate(&env);
    let lp2 = Address::generate(&env);
    let holder = Address::generate(&env);

    h.mint_usdc(&lp1, 10_000 * ONE);
    h.mint_usdc(&lp2, 10_000 * ONE);
    let s1 = h.vault().deposit_usdc(&lp1, &(10_000 * ONE));
    let s2 = h.vault().deposit_usdc(&lp2, &(10_000 * ONE));

    h.allowlist_and_mint_rwa(&holder, 50 * ONE);
    h.vault().redeem(&holder, &(50 * ONE), &0); // booked_usdc = 15,015, booked_rwa = 50

    // Wipe 100% of RWA AND 20% of USDC!
    h.rwa().clawback(&h.vault_addr, &(50 * ONE));
    h.usdc().clawback(&h.vault_addr, &(3_003 * ONE)); // leaves 12,012 tUSDC

    // Withdraw directly without calling reconcile_clawback first -> auto-reconciles inside withdraw!
    let u1 = h.vault().withdraw_usdc(&lp1, &s1);
    let u2 = h.vault().withdraw_usdc(&lp2, &s2);
    assert_eq!(u1, 6_006 * ONE);
    assert_eq!(u2, 6_006 * ONE);
    assert_eq!(h.vault().get_state().total_clawback_loss_rwa, 50 * ONE);
    assert_eq!(h.vault().get_state().total_clawback_loss_usdc, 3_003 * ONE);
    assert!(h.vault().check_invariants().all_hold);
}

// ============================================================================
// 7. DeFi Security: Inflation Defense, Slippage, Liquidity Buffer, Timelock, Pause
// ============================================================================

#[test]
fn test_vault_immune_to_first_depositor_donation_inflation_attack() {
    let env = Env::default();
    let h = Harness::setup(&env);

    let attacker = Address::generate(&env);
    let victim = Address::generate(&env);

    h.mint_usdc(&attacker, 100_001 * ONE);
    h.mint_usdc(&victim, 100 * ONE);

    // Attacker deposits tiny minimum (0.001 tUSDC) then donates 100,000 tUSDC directly to vault
    let attacker_shares = h.vault().deposit_usdc(&attacker, &MIN_DEPOSIT_USDC);
    h.usdc()
        .transfer(&attacker, &h.vault_addr, &(100_000 * ONE));

    // Victim deposits 100 tUSDC -> because unsolicited donations never inflate booked_usdc,
    // victim gets FULL 100 * ONE shares (zero dilution / zero rounding theft!)
    let victim_shares = h.vault().deposit_usdc(&victim, &(100 * ONE));
    assert_eq!(victim_shares, 100 * ONE);

    let victim_out = h.vault().withdraw_usdc(&victim, &victim_shares);
    assert_eq!(victim_out, 100 * ONE);

    let attacker_out = h.vault().withdraw_usdc(&attacker, &attacker_shares);
    assert_eq!(attacker_out, MIN_DEPOSIT_USDC);
}

#[test]
fn test_vault_slippage_and_min_liquidity_reserve_protection() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 10_000 * ONE);
    h.vault().deposit_usdc(&lp, &(10_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 90 * ONE);

    // Slippage check: 10 tTBILL nets 997 tUSDC, requiring 998 fails
    assert_eq!(
        h.vault().try_redeem(&holder, &(10 * ONE), &(998 * ONE)),
        Err(Ok(VaultError::SlippageExceeded))
    );

    // Enable 20% min_liquidity_bps via timelocked governance
    h.vault().propose_params(&30, &500, &2_000);
    // Early execute fails
    assert_eq!(
        h.vault().try_execute_params(),
        Err(Ok(VaultError::TimelockNotElapsed))
    );
    env.ledger().with_mut(|li| li.timestamp += 3_600);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    h.vault().execute_params();

    // Redeeming 90 tTBILL ($8,973) would leave $1,027 < 20% ($2,000) reserve -> rejected!
    assert_eq!(
        h.vault().try_redeem(&holder, &(90 * ONE), &0),
        Err(Ok(VaultError::InsufficientLiquidity))
    );
    // Redeeming 80 tTBILL ($7,976) leaves $2,024 >= $2,000 -> succeeds!
    let out = h.vault().redeem(&holder, &(80 * ONE), &0);
    assert_eq!(out, 7_976 * ONE);
}

#[test]
fn test_vault_pause_blocks_entries_but_never_blocks_withdrawals() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 10_000 * ONE);
    let s = h.vault().deposit_usdc(&lp, &(5_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 10 * ONE);

    h.vault().set_paused(&true);
    assert_eq!(
        h.vault().try_deposit_usdc(&lp, &(1_000 * ONE)),
        Err(Ok(VaultError::VaultPaused))
    );
    assert_eq!(
        h.vault().try_redeem(&holder, &ONE, &0),
        Err(Ok(VaultError::VaultPaused))
    );

    // Withdrawal MUST still succeed while paused
    let out = h.vault().withdraw_usdc(&lp, &s);
    assert_eq!(out, 5_000 * ONE);
}

#[test]
fn test_vault_min_deposit_and_invalid_amounts_rejected() {
    let env = Env::default();
    let h = Harness::setup(&env);

    let lp = Address::generate(&env);
    h.mint_usdc(&lp, 1_000 * ONE);

    assert_eq!(
        h.vault().try_deposit_usdc(&lp, &(MIN_DEPOSIT_USDC - 1)),
        Err(Ok(VaultError::MinDepositNotMet))
    );
    assert_eq!(
        h.vault().try_withdraw_usdc(&lp, &0),
        Err(Ok(VaultError::InvalidAmount))
    );
    assert_eq!(
        h.vault().try_withdraw_usdc(&lp, &100),
        Err(Ok(VaultError::InsufficientShares))
    );
    assert_eq!(
        h.vault().try_redeem(&lp, &0, &0),
        Err(Ok(VaultError::InvalidAmount))
    );
}

#[test]
fn test_vault_two_step_admin_transfer_and_preview_withdraw() {
    let env = Env::default();
    let h = Harness::setup(&env);

    let new_admin = Address::generate(&env);
    assert_eq!(
        h.vault().try_accept_admin(),
        Err(Ok(VaultError::NoPendingAdmin))
    );
    h.vault().propose_admin(&new_admin);
    h.vault().accept_admin();
    assert_eq!(h.vault().get_state().admin, new_admin);

    let lp = Address::generate(&env);
    h.mint_usdc(&lp, 1_000 * ONE);
    let s = h.vault().deposit_usdc(&lp, &(1_000 * ONE));
    let pw = h.vault().preview_withdraw(&(s / 2));
    assert_eq!(pw.usdc_out, 500 * ONE);
    assert_eq!(pw.rwa_out, 0);
}

// ============================================================================
// 8. Property & Invariant Fuzz Suites (Deterministic Multi-Actor Sequences)
// ============================================================================

pub struct Lcg(pub u64);
impl Lcg {
    pub fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 16
    }
    pub fn range(&mut self, lo: i128, hi: i128) -> i128 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next() as i128 % (hi - lo + 1))
    }
}

#[test]
fn invariant_1_solvency_and_4_strict_conservation_across_200_random_ops() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let mut rng = Lcg(0xC1EA_EE17_2026);

    let lps = [
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
    ];
    let holders = [Address::generate(&env), Address::generate(&env)];
    let settler = Address::generate(&env);
    h.rwa().set_allowlisted(&settler, &true);

    let mut total_minted_usdc: i128 = 0;
    let mut total_minted_rwa: i128 = 0;

    for lp in &lps {
        h.mint_usdc(lp, 100_000 * ONE);
        total_minted_usdc += 100_000 * ONE;
    }
    for holder in &holders {
        h.allowlist_and_mint_rwa(holder, 2_000 * ONE);
        total_minted_rwa += 2_000 * ONE;
    }
    h.mint_usdc(&settler, 500_000 * ONE);
    total_minted_usdc += 500_000 * ONE;

    for step in 0..200 {
        let now = env.ledger().timestamp() + 5;
        env.ledger().with_mut(|li| li.timestamp = now);
        // Gentle realistic Treasury price drift ($99.50 to $101.50)
        let price = 995_000_000 + rng.range(0, 20_000_000);
        h.set_all_prices(price, now);

        match rng.next() % 4 {
            0 => {
                // Random LP deposit
                let lp = &lps[(rng.next() as usize) % lps.len()];
                let bal = h.usdc().balance(lp);
                if bal >= ONE {
                    let amt = rng.range(ONE, (bal / 4).max(ONE));
                    let _ = h.vault().try_deposit_usdc(lp, &amt);
                }
            }
            1 => {
                // Random holder redemption (alternating redeem and redeem_muxed)
                let holder = &holders[(rng.next() as usize) % holders.len()];
                let bal = h.rwa().balance(holder);
                if bal >= ONE {
                    let amt = rng.range(ONE, (bal / 10).max(ONE));
                    if step % 2 == 0 {
                        let _ = h.vault().try_redeem(holder, &amt, &0);
                    } else {
                        let mux = MuxedAddress::new(holder.clone(), step as u64 + 1);
                        let _ = h.vault().try_redeem_muxed(holder, &mux, &amt, &0);
                    }
                }
            }
            2 => {
                // Random partial LP withdrawal
                let lp = &lps[(rng.next() as usize) % lps.len()];
                let sh = h.vault().shares_of(lp);
                if sh > 0 {
                    let burn = rng.range(1, sh);
                    let _ = h.vault().try_withdraw_usdc(lp, &burn);
                }
            }
            _ => {
                // Random RWA settlement
                let st = h.vault().get_state();
                if st.booked_rwa >= ONE {
                    let amt = rng.range(ONE, st.booked_rwa);
                    let limit = h.usdc().balance(&settler);
                    let _ = h.vault().try_settle_rwa(&settler, &amt, &limit);
                }
            }
        }

        // Assert Solvency Invariant
        let inv = h.vault().check_invariants();
        assert!(inv.all_hold, "Solvency invariant violated at step {}", step);

        // Assert Strict Value Conservation Invariant (exact stroop!)
        let mut sum_usdc = h.usdc().balance(&h.vault_addr) + h.usdc().balance(&settler);
        for lp in &lps {
            sum_usdc += h.usdc().balance(lp);
        }
        for holder in &holders {
            sum_usdc += h.usdc().balance(holder);
        }
        assert_eq!(
            sum_usdc, total_minted_usdc,
            "USDC conservation violated at step {}",
            step
        );

        let mut sum_rwa = h.rwa().balance(&h.vault_addr) + h.rwa().balance(&settler);
        for holder in &holders {
            sum_rwa += h.rwa().balance(holder);
        }
        assert_eq!(
            sum_rwa, total_minted_rwa,
            "RWA conservation violated at step {}",
            step
        );
    }
}

#[test]
fn invariant_2_zero_redemptions_succeed_under_100_attacked_or_stale_oracle_states() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let mut rng = Lcg(0xBAD_0EAC1E);

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 500_000 * ONE);
    h.vault().deposit_usdc(&lp, &(500_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 1_000 * ONE);

    let asset = FeedAsset::Stellar(h.rwa_addr.clone());

    for i in 0..100 {
        let now = env.ledger().timestamp() + 10;
        env.ledger().with_mut(|li| li.timestamp = now);

        if i % 2 == 0 {
            // Deviation attack: feed1 & feed2 at $100, feed3 deviated by +2% to +50%
            let spike_bps = rng.range(200, 5_000); // 2% to 50% (> 1% max_deviation_bps)
            let p_bad_14 = (PRICE_100 * (10_000 + spike_bps) / 10_000) * 10_000_000;
            h.feed1().set_price(&h.updater, &asset, &PRICE_100, &now);
            h.feed2()
                .set_price(&h.updater, &asset, &(PRICE_100 * 10), &now);
            h.feed3().set_price(&h.updater, &asset, &p_bad_14, &now);
        } else {
            // Staleness attack: only 0 or 1 fresh feed (< quorum 2)
            let stale_ts = now - 301 - (rng.next() % 1000);
            h.feed1()
                .set_price(&h.updater, &asset, &PRICE_100, &stale_ts);
            h.feed2()
                .set_price(&h.updater, &asset, &(PRICE_100 * 10), &stale_ts);
            h.feed3()
                .set_price(&h.updater, &asset, &(PRICE_100 * 10_000_000), &now);
        }

        assert!(
            h.vault().try_redeem(&holder, &ONE, &0).is_err(),
            "Oracle safety invariant violated on attack iteration {}",
            i
        );
    }

    // Zero tokens moved
    assert_eq!(h.rwa().balance(&holder), 1_000 * ONE);
    assert_eq!(h.usdc().balance(&holder), 0);
}

#[test]
fn invariant_3_no_brick_under_50_random_clawback_scenarios() {
    for seed in 0..50u64 {
        let env = Env::default();
        let h = Harness::setup(&env);
        h.set_all_prices(PRICE_100, env.ledger().timestamp());
        let mut rng = Lcg(0xC1A0_0000 + seed);

        let lp1 = Address::generate(&env);
        let lp2 = Address::generate(&env);
        let lp3 = Address::generate(&env);
        let holder = Address::generate(&env);

        let d1 = rng.range(1_000 * ONE, 20_000 * ONE);
        let d2 = rng.range(1_000 * ONE, 20_000 * ONE);
        let d3 = rng.range(1_000 * ONE, 20_000 * ONE);
        h.mint_usdc(&lp1, d1);
        h.mint_usdc(&lp2, d2);
        h.mint_usdc(&lp3, d3);

        let s1 = h.vault().deposit_usdc(&lp1, &d1);
        let s2 = h.vault().deposit_usdc(&lp2, &d2);
        let s3 = h.vault().deposit_usdc(&lp3, &d3);

        // Redeem random portion of liquidity into RWA
        let max_rwa = ((d1 + d2 + d3) / 200).max(ONE);
        let red_rwa = rng.range(ONE, max_rwa);
        h.allowlist_and_mint_rwa(&holder, red_rwa);
        h.vault().redeem(&holder, &red_rwa, &0);

        // Random RWA clawback between 1% and 100%
        let vault_rwa = h.rwa().balance(&h.vault_addr);
        let cb_rwa = rng.range(1, vault_rwa);
        h.rwa().clawback(&h.vault_addr, &cb_rwa);

        // Optional random USDC clawback between 0% and 50%
        let vault_usdc = h.usdc().balance(&h.vault_addr);
        if seed % 3 == 0 && vault_usdc > 2 {
            let cb_usdc = rng.range(1, vault_usdc / 2);
            h.usdc().clawback(&h.vault_addr, &cb_usdc);
        }

        let remaining_usdc = h.usdc().balance(&h.vault_addr);

        // ALL 3 LPs MUST be able to withdraw 100% of their shares cleanly without panicking!
        let o1 = h.vault().withdraw_usdc(&lp1, &s1);
        let o2 = h.vault().withdraw_usdc(&lp2, &s2);
        let o3 = h.vault().withdraw_usdc(&lp3, &s3);

        assert_eq!(
            o1 + o2 + o3,
            remaining_usdc,
            "Dust/solvency mismatch on seed {}",
            seed
        );
        assert_eq!(h.vault().get_state().total_shares, 0);
        assert!(h.vault().check_invariants().all_hold);
    }
}

// ============================================================================
// 9. Additional Edge-Case & Branch Coverage Tests (45+ Total)
// ============================================================================

#[test]
fn test_price_feed_set_updater_and_admin_view() {
    let env = Env::default();
    let h = Harness::setup(&env);
    assert_eq!(h.feed1().admin(), h.admin);

    let new_updater = Address::generate(&env);
    h.feed1().set_updater(&new_updater);

    let asset = FeedAsset::Stellar(h.rwa_addr.clone());
    // Old updater now rejected
    assert_eq!(
        h.feed1()
            .try_set_price(&h.updater, &asset, &PRICE_100, &env.ledger().timestamp()),
        Err(Ok(FeedError::Unauthorized))
    );
    // New updater succeeds
    h.feed1().set_price(
        &new_updater,
        &asset,
        &(PRICE_100 + 500),
        &env.ledger().timestamp(),
    );
    assert_eq!(h.feed1().lastprice(&asset).unwrap().price, PRICE_100 + 500);
}

#[test]
fn test_price_feed_negative_price_and_unknown_asset_returns_none() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let unknown = FeedAsset::Other(Symbol::new(&env, "GOLD"));
    assert_eq!(h.feed1().lastprice(&unknown), None);
    assert_eq!(
        h.feed1()
            .try_set_price(&h.admin, &unknown, &-100, &env.ledger().timestamp()),
        Err(Ok(FeedError::InvalidPrice))
    );
}

#[test]
fn test_oracle_guard_future_timestamp_feed_ignored() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let now = env.ledger().timestamp();
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());

    // Feed3 reports a future timestamp -> ignored as invalid, quorum 2 of 3 still passes via feed1 & feed2
    h.feed3()
        .set_price(&h.updater, &asset, &15_000_000_000_000_000, &(now + 60));
    let safe = h.guard().get_safe_price();
    assert_eq!(safe.fresh_feeds, 2);
    assert_eq!(safe.median_price, 1_000_500_000);
}

#[test]
fn test_oracle_guard_evaluate_and_trip_returns_false_when_healthy() {
    let env = Env::default();
    let h = Harness::setup(&env);
    assert!(!h.guard().evaluate_and_trip());
    assert!(!h.guard().get_config().circuit_breaker_tripped);
}

#[test]
fn test_oracle_guard_reinit_and_no_pending_admin_rejected() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let mut feeds = Vec::new(&env);
    feeds.push_back(h.feed1_addr.clone());
    assert_eq!(
        h.guard().try_initialize(
            &h.admin,
            &GuardAsset::Stellar(h.rwa_addr.clone()),
            &feeds,
            &1,
            &300,
            &100
        ),
        Err(Ok(OracleError::AlreadyInitialized))
    );
    assert_eq!(
        h.guard().try_accept_admin(),
        Err(Ok(OracleError::NoPendingAdmin))
    );
}

#[test]
fn test_oracle_guard_exact_deviation_boundary_passes_and_1bps_over_fails() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let now = env.ledger().timestamp();
    let asset = FeedAsset::Stellar(h.rwa_addr.clone());

    // Feeds: $100.00, $100.50, $101.00 -> median = $100.50, spread = 1.00 / 100.50 = 99 bps <= 100 bps (passes!)
    h.feed1()
        .set_price(&h.updater, &asset, &1_000_000_000, &now);
    h.feed2()
        .set_price(&h.updater, &asset, &10_050_000_000, &now);
    h.feed3()
        .set_price(&h.updater, &asset, &10_100_000_000_000_000, &now);
    let safe = h.guard().get_safe_price();
    assert!(safe.spread_bps <= 100);

    // Push feed3 to $101.10 -> spread = 1.10 / 100.50 = 109 bps > 100 bps (fails!)
    h.feed3()
        .set_price(&h.updater, &asset, &10_110_000_000_000_000, &now);
    assert_eq!(
        h.guard().try_get_safe_price(),
        Err(Ok(OracleError::OracleDeviationExceeded))
    );
}

#[test]
fn test_regulated_token_metadata_flags_and_burn_from() {
    let env = Env::default();
    let h = Harness::setup(&env);

    assert_eq!(h.rwa().decimals(), 7);
    assert_eq!(h.rwa().symbol(), String::from_str(&env, "tTBILL"));
    assert_eq!(
        h.rwa().name(),
        String::from_str(&env, "Tokenized US Treasury Bill")
    );
    let flags = h.rwa().asset_flags();
    assert!(flags.allowlist_required);
    assert!(flags.clawback_enabled);
    assert_eq!(flags.faucet_cap, 10_000 * ONE);

    let alice = Address::generate(&env);
    let spender = Address::generate(&env);
    h.allowlist_and_mint_rwa(&alice, 100 * ONE);
    h.rwa().approve(&alice, &spender, &(40 * ONE), &200);
    h.rwa().burn_from(&spender, &alice, &(25 * ONE));
    assert_eq!(h.rwa().balance(&alice), 75 * ONE);
    assert_eq!(h.rwa().allowance(&alice, &spender), 15 * ONE);
    assert_eq!(h.rwa().total_supply(), 75 * ONE);
}

#[test]
fn test_regulated_token_zero_transfer_and_insufficient_balance_errors() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    h.mint_usdc(&alice, 10 * ONE);

    // Zero transfer succeeds as no-op
    h.usdc().transfer(&alice, &bob, &0);
    assert_eq!(h.usdc().balance(&bob), 0);

    // Negative transfer rejected
    assert_eq!(
        h.usdc().try_transfer(&alice, &bob, &-1),
        Err(Ok(TokenError::InvalidAmount))
    );
    // Over-balance transfer rejected
    assert_eq!(
        h.usdc().try_transfer(&alice, &bob, &(11 * ONE)),
        Err(Ok(TokenError::InsufficientBalance))
    );
    // Over-balance clawback rejected
    assert_eq!(
        h.usdc().try_clawback(&alice, &(11 * ONE)),
        Err(Ok(TokenError::InsufficientBalance))
    );
}

#[test]
fn test_regulated_token_reinit_and_unfreeze_restores_transfers() {
    let env = Env::default();
    let h = Harness::setup(&env);
    assert_eq!(
        h.usdc().try_initialize(
            &h.admin,
            &7,
            &String::from_str(&env, "Dup"),
            &String::from_str(&env, "DUP"),
            &false,
            &false,
            &0
        ),
        Err(Ok(TokenError::AlreadyInitialized))
    );

    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    h.mint_usdc(&alice, 50 * ONE);
    h.usdc().set_frozen(&alice, &true);
    assert!(h.usdc().is_frozen(&alice));
    assert_eq!(
        h.usdc().try_transfer(&alice, &bob, &(10 * ONE)),
        Err(Ok(TokenError::AccountFrozen))
    );
    h.usdc().set_frozen(&alice, &false);
    h.usdc().transfer(&alice, &bob, &(10 * ONE));
    assert_eq!(h.usdc().balance(&bob), 10 * ONE);
}

#[test]
fn test_vault_reinit_and_invalid_init_params_rejected() {
    let env = Env::default();
    let h = Harness::setup(&env);

    assert_eq!(
        h.vault().try_initialize(
            &h.admin,
            &h.rwa_addr,
            &h.usdc_addr,
            &h.guard_addr,
            &30,
            &500,
            &0,
            &60
        ),
        Err(Ok(VaultError::AlreadyInitialized))
    );

    let fresh = env.register(ClearExitVaultContract, ());
    let client = ClearExitVaultContractClient::new(&env, &fresh);
    // fee > MAX_FEE_BPS (500)
    assert_eq!(
        client.try_initialize(
            &h.admin,
            &h.rwa_addr,
            &h.usdc_addr,
            &h.guard_addr,
            &501,
            &500,
            &0,
            &60
        ),
        Err(Ok(VaultError::InvalidConfig))
    );
    // quarantine_bps == 0
    assert_eq!(
        client.try_initialize(
            &h.admin,
            &h.rwa_addr,
            &h.usdc_addr,
            &h.guard_addr,
            &30,
            &0,
            &0,
            &60
        ),
        Err(Ok(VaultError::InvalidConfig))
    );
    // min_liquidity_bps > 5000
    assert_eq!(
        client.try_initialize(
            &h.admin,
            &h.rwa_addr,
            &h.usdc_addr,
            &h.guard_addr,
            &30,
            &500,
            &5001,
            &60
        ),
        Err(Ok(VaultError::InvalidConfig))
    );
}

#[test]
fn test_vault_redeem_exceeding_liquidity_and_preview_executable_false() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 500 * ONE);
    h.vault().deposit_usdc(&lp, &(500 * ONE));
    h.allowlist_and_mint_rwa(&holder, 10 * ONE);

    // 10 tTBILL needs 997 tUSDC, vault only has 500 tUSDC
    let preview = h.vault().preview_redeem(&(10 * ONE));
    assert!(!preview.executable);
    assert_eq!(preview.available_usdc, 500 * ONE);

    assert_eq!(
        h.vault().try_redeem(&holder, &(10 * ONE), &0),
        Err(Ok(VaultError::InsufficientLiquidity))
    );
}

#[test]
fn test_vault_settle_rwa_errors_on_excess_amount_slippage_and_pause() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    let settler = Address::generate(&env);
    h.rwa().set_allowlisted(&settler, &true);
    h.mint_usdc(&lp, 20_000 * ONE);
    h.vault().deposit_usdc(&lp, &(20_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 10 * ONE);
    h.vault().redeem(&holder, &(10 * ONE), &0);

    h.mint_usdc(&settler, 5_000 * ONE);
    // Asking to settle more RWA than vault holds
    assert_eq!(
        h.vault()
            .try_settle_rwa(&settler, &(11 * ONE), &(5_000 * ONE)),
        Err(Ok(VaultError::InsufficientRwaBalance))
    );
    // max_usdc_in too low (needs 1,000 tUSDC)
    assert_eq!(
        h.vault()
            .try_settle_rwa(&settler, &(10 * ONE), &(999 * ONE)),
        Err(Ok(VaultError::SlippageExceeded))
    );
    // Paused blocks settle_rwa
    h.vault().set_paused(&true);
    assert_eq!(
        h.vault()
            .try_settle_rwa(&settler, &(5 * ONE), &(1_000 * ONE)),
        Err(Ok(VaultError::VaultPaused))
    );
}

#[test]
fn test_vault_settle_rwa_still_works_during_quarantine_to_restore_liquidity() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    let settler = Address::generate(&env);
    h.rwa().set_allowlisted(&settler, &true);
    h.mint_usdc(&lp, 20_000 * ONE);
    let shares = h.vault().deposit_usdc(&lp, &(20_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 50 * ONE);
    h.vault().redeem(&holder, &(50 * ONE), &0);

    // 20% RWA clawback -> quarantined, 40 tTBILL remains
    h.rwa().clawback(&h.vault_addr, &(10 * ONE));
    h.vault().reconcile_clawback();
    assert!(h.vault().get_state().quarantined);

    // Market maker can STILL settle remaining 40 tTBILL into 4,000 tUSDC during quarantine!
    h.mint_usdc(&settler, 4_000 * ONE);
    h.vault().settle_rwa(&settler, &(40 * ONE), &(4_000 * ONE));

    // LP withdraws full remaining liquid USDC (15,015 + 4,000 = 19,015 tUSDC)
    let out = h.vault().withdraw_usdc(&lp, &shares);
    assert_eq!(out, 19_015 * ONE);
}

#[test]
fn test_vault_fee_rounds_up_on_tiny_redemption_preventing_zero_fee_dust() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 1_000 * ONE);
    h.vault().deposit_usdc(&lp, &(1_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, ONE);

    // Tiny redemption: 100 stroops of tTBILL at $100 = 10,000 stroops gross, 0.30% fee = 30 stroops
    // Even smaller: 1 stroop of tTBILL at $100 = 100 stroops gross, 0.30% rounds UP to 1 stroop fee!
    let preview = h.vault().preview_redeem(&1);
    assert_eq!(preview.gross_usdc, 100);
    assert_eq!(preview.fee_usdc, 1);
    assert_eq!(preview.net_usdc, 99);
}

#[test]
fn test_vault_governance_no_pending_params_and_get_pending_params() {
    let env = Env::default();
    let h = Harness::setup(&env);

    assert_eq!(h.vault().get_pending_params(), None);
    assert_eq!(
        h.vault().try_execute_params(),
        Err(Ok(VaultError::NoPendingParams))
    );

    h.vault().propose_params(&50, &1_000, &500);
    let st = h.vault().get_state();
    assert!(st.has_pending_params);
    let pending = h.vault().get_pending_params().unwrap();
    assert_eq!(pending.fee_bps, 50);
    assert_eq!(pending.quarantine_bps, 1_000);
    assert_eq!(pending.min_liquidity_bps, 500);

    env.ledger()
        .with_mut(|li| li.timestamp = pending.execute_after);
    h.vault().execute_params();
    let st2 = h.vault().get_state();
    assert!(!st2.has_pending_params);
    assert_eq!(st2.fee_bps, 50);
    assert_eq!(st2.quarantine_bps, 1_000);
    assert_eq!(st2.min_liquidity_bps, 500);
}

#[test]
fn test_vault_withdraw_pro_rata_insufficient_and_invalid_amounts() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let lp = Address::generate(&env);
    h.mint_usdc(&lp, 1_000 * ONE);
    let s = h.vault().deposit_usdc(&lp, &(1_000 * ONE));

    assert_eq!(
        h.vault().try_withdraw_pro_rata(&lp, &0),
        Err(Ok(VaultError::InvalidAmount))
    );
    assert_eq!(
        h.vault().try_withdraw_pro_rata(&lp, &(s + 1)),
        Err(Ok(VaultError::InsufficientShares))
    );
}

#[test]
fn test_vault_deposit_when_vault_holds_rwa_uses_oracle_nav() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp1 = Address::generate(&env);
    let lp2 = Address::generate(&env);
    let holder = Address::generate(&env);

    h.mint_usdc(&lp1, 10_000 * ONE);
    let s1 = h.vault().deposit_usdc(&lp1, &(10_000 * ONE));

    // Holder redeems 50 tTBILL -> vault has 5,015 tUSDC + 50 tTBILL ($5,000) = $10,015 NAV
    h.allowlist_and_mint_rwa(&holder, 50 * ONE);
    h.vault().redeem(&holder, &(50 * ONE), &0);

    // LP2 deposits 10,015 tUSDC while vault holds RWA -> must mint exact same shares as LP1!
    h.mint_usdc(&lp2, 10_015 * ONE);
    let s2 = h.vault().deposit_usdc(&lp2, &(10_015 * ONE));
    assert_eq!(s2, s1);
}

#[test]
fn test_vault_minor_clawback_below_threshold_does_not_quarantine() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 50_000 * ONE);
    h.vault().deposit_usdc(&lp, &(50_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 100 * ONE);
    h.vault().redeem(&holder, &(100 * ONE), &0);

    // 1% clawback (1 tTBILL out of 100 < 5% quarantine_bps) -> reconciles, does NOT quarantine
    h.rwa().clawback(&h.vault_addr, &ONE);
    let delta = h.vault().reconcile_clawback();
    assert_eq!(delta.rwa_shortfall, ONE);
    assert!(!delta.quarantined_now);

    // Redemptions continue smoothly
    h.allowlist_and_mint_rwa(&holder, ONE);
    let out = h.vault().redeem(&holder, &ONE, &0);
    assert_eq!(out, 997_000_000);
}

#[test]
fn test_vault_reconcile_clawback_idempotent_when_no_shortfall() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let d1 = h.vault().reconcile_clawback();
    assert_eq!(d1.rwa_shortfall, 0);
    assert_eq!(d1.usdc_shortfall, 0);
    assert!(!d1.quarantined_now);
    assert_eq!(h.vault().get_state().clawback_events_count, 0);
}

#[test]
fn test_vault_preview_withdraw_zero_shares_and_empty_vault() {
    let env = Env::default();
    let h = Harness::setup(&env);
    let pw = h.vault().preview_withdraw(&(100 * ONE));
    assert_eq!(pw.usdc_out, 0);
    assert_eq!(pw.rwa_out, 0);
    assert_eq!(pw.total_shares, 0);
}

#[test]
fn test_vault_zero_fee_bps_redemption_pays_full_gross() {
    let env = Env::default();
    let h = Harness::setup(&env);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());

    h.vault().propose_params(&0, &500, &0);
    env.ledger().with_mut(|li| li.timestamp += 3_600);
    h.set_all_prices(PRICE_100, env.ledger().timestamp());
    h.vault().execute_params();

    let lp = Address::generate(&env);
    let holder = Address::generate(&env);
    h.mint_usdc(&lp, 5_000 * ONE);
    h.vault().deposit_usdc(&lp, &(5_000 * ONE));
    h.allowlist_and_mint_rwa(&holder, 10 * ONE);

    let out = h.vault().redeem(&holder, &(10 * ONE), &(1_000 * ONE));
    assert_eq!(out, 1_000 * ONE);
    assert_eq!(h.vault().get_state().total_fees_usdc, 0);
}
