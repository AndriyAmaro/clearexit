use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _, IssuerFlags, MockAuth, MockAuthInvoke},
    token::TokenClient,
    IntoVal,
};

fn setup(env: &Env) -> (Address, TestIssuerContractClient<'_>, Address) {
    let admin = Address::generate(env);
    let id = env.register(TestIssuerContract, (admin.clone(), 1_000_i128));
    let asset = env.register_stellar_asset_contract_v2(id.clone());
    for flag in [
        IssuerFlags::RequiredFlag,
        IssuerFlags::RevocableFlag,
        IssuerFlags::ClawbackEnabledFlag,
    ] {
        asset.issuer().set_flag(flag);
    }
    (
        admin,
        TestIssuerContractClient::new(env, &id),
        asset.address(),
    )
}

#[test]
fn the_faucet_approves_and_pays_up_to_its_cap() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();
    let (_, issuer, asset) = setup(&env);
    let visitor = Address::generate(&env);
    let grant = |amount: i128| Vec::from_array(&env, [(asset.clone(), amount)]);

    assert!(!StellarAssetClient::new(&env, &asset).authorized(&visitor));
    let asset_events = || env.events().all().filter_by_contract(&asset).events().len();
    issuer.faucet(&visitor, &grant(0));
    let opened = asset_events();
    assert!(StellarAssetClient::new(&env, &asset).authorized(&visitor));
    issuer.faucet(&visitor, &grant(1_000));
    assert_eq!(asset_events(), opened + 1, "zero must not mint");
    assert_eq!(TokenClient::new(&env, &asset).balance(&visitor), 1_000);
    for bad in [-1, 1_001] {
        assert_eq!(
            issuer.try_faucet(&visitor, &grant(bad)),
            Err(Ok(IssuerError::InvalidAmount))
        );
    }
}

#[test]
fn only_the_admin_freezes_and_claws_back() {
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();
    let (admin, issuer, asset) = setup(&env);
    let (holder, stranger) = (Address::generate(&env), Address::generate(&env));
    issuer.faucet(
        &holder,
        &Vec::from_array(&env, [(asset.clone(), 1_000_i128)]),
    );

    let authorized = || StellarAssetClient::new(&env, &asset).authorized(&holder);
    assert!(authorized());
    issuer.set_authorized(&asset, &holder, &false);
    assert!(!authorized());
    assert!(TokenClient::new(&env, &asset)
        .try_transfer(&holder, &admin, &1)
        .is_err());
    issuer.clawback(&asset, &holder, &400);
    assert_eq!(TokenClient::new(&env, &asset).balance(&holder), 600);

    let args = (asset.clone(), holder.clone(), 100_i128);
    let signed_by = |who: &Address| {
        issuer
            .mock_auths(&[MockAuth {
                address: who,
                invoke: &MockAuthInvoke {
                    contract: &issuer.address,
                    fn_name: "clawback",
                    args: args.clone().into_val(&env),
                    sub_invokes: &[],
                },
            }])
            .try_clawback(&asset, &holder, &100)
            .is_ok()
    };
    assert!(!signed_by(&stranger));
    assert!(signed_by(&admin));
}

#[test]
fn using_the_faucet_pays_for_30_days_of_storage() {
    use soroban_sdk::testutils::{storage::Instance as _, Ledger as _};
    let env = Env::default();
    env.mock_all_auths_allowing_non_root_auth();
    let (_, issuer, asset) = setup(&env);
    let ttl = || env.as_contract(&issuer.address, || env.storage().instance().get_ttl());
    let visit = || {
        issuer.faucet(
            &Address::generate(&env),
            &Vec::from_array(&env, [(asset.clone(), 1)]),
        )
    };
    visit();
    assert_eq!(ttl(), 30 * 17_280);
    env.ledger().with_mut(|li| li.sequence_number += 2 * 17_280);
    visit();
    assert_eq!(ttl(), 30 * 17_280);
}
