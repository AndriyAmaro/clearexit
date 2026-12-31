# Put it in front of your fund

For an issuer, a lending market or anybody else who wants this for a token of their own. The code is MIT, there is nobody to ask, and no fee in it comes to us. It has not been audited: do everything here on Testnet, and get an audit before real money.

## 1. Ask what your token still needs

```bash
git clone https://github.com/AndriyAmaro/clearexit && cd clearexit && npm ci --prefix web
node tools/ready.mjs CODE:G...        # or C..., or the code of one of the twenty funds we tried
```

It reads mainnet and answers with who prices the token, how much of it could be sold today, and what is missing. The vault takes any SEP-41 token of up to 18 decimals, the classic assets of Stellar included.

## 2. Open a vault on Testnet

Edit the block at the top of [`examples/open_vault.mjs`](../examples/open_vault.mjs) and run it:

```bash
node examples/open_vault.mjs
```

It takes less than a minute, and there is nothing to compile: both contracts are created from the code that is already on the ledger, the same the auditor checks. As it comes, it opens a vault for XLM on the live Reflector price, and CI runs it on every push.

If nobody prices your token yet, publish the price yourself with [the feed](../contracts/price_feed/src/lib.rs): `attest_nav` takes the NAV, its yearly yield and the date it stops being valid.

## 3. Choose the numbers

They are set once. After that the admin can change only the fee, the review limit and the reserve, inside hard caps and with the notice you chose, and nobody can change the rest.

| Setting | What to think about |
|:--|:--|
| `feeds`, `quorum` | with one oracle, whoever controls it controls the price, up to the daily limit. We would not hold real money with fewer than two, run by different companies |
| `maxPriceAge` | longer than the oracle's own rhythm, or the vault stops between two updates. For a NAV that is struck on business days, use a feed that says [when it expires](../README.md#a-price-for-sunday) |
| `maxSpread` | more than two honest oracles ever differ, and no more. 2% is what we use |
| `maxDailyMove` | the most that stolen keys can move the price in a day, and the most a real move can be before redemptions wait. See below |
| `fee` | a starting point. It [learns](../README.md#a-fee-that-learns) between half of this and four times this, and never goes over 5% |
| `quarantineAfter` | how much the issuer may claw back before somebody has to look |
| `cashReserve` | cash that redemptions leave alone. A higher reserve pays fewer holders and calls desks earlier |
| `notice` | the time LPs have to leave when they do not like a change |

**The daily limit is the number that matters most.** A dollar fund of Treasury bills moves about a hundredth of a percent a day, so 0.5% leaves room. A fund in euros or pesos with a price in dollars moves with its currency, and needs more. This is what the choice costs if every price key is stolen, nobody notices and nobody leaves, for each million in the vault ([test](../contracts/clearexit_vault/src/stolen_keys.rs), run with each limit):

| Limit | Gone after one day | After a week |
|--:|--:|--:|
| 0.5% | $3,352 | $29,754 |
| 1% | $7,785 | $59,428 |
| 2% | $16,522 | $115,370 |

## 4. Approve the vault

If your token asks for approval, approve the vault's address as you would any holder's. For a classic Stellar asset that is one call from the issuer:

```bash
stellar contract invoke --network testnet --source <issuer> --id <token contract> -- set_authorized --id <vault> --authorize true
```

You give up no control. You can take the approval back, freeze the vault or claw back from it on any day, and it hands shares only to accounts your token accepts. Approve [the liquidator](../contracts/liquidator/src/lib.rs) as well if you want loans against your fund to be closed, or [a repo account](../contracts/repo/src/lib.rs) of a client you know.

## 5. Look after it

- `node tools/watch.mjs <vault>` books clawbacks, trips the breaker on a bad price and keeps the daily limit fresh. It needs no key. [Our schedule](../.github/workflows/watch.yml) asks for it every half hour; GitHub starts it a few times a day, so a vault with real money needs a scheduler of its own.
- Give the admin role to a multisig account: `propose_admin`, then `accept_admin` from the new one, on the vault and on the guard.
- On mainnet, `node scripts/deploy_mainnet.mjs` shows what a vault costs before anything is sent. The code of the vault and the guard is already on that ledger, which is most of the bill.
- Keep the [runbook](INCIDENT.md) at hand, and read [what the vault trusts](../SECURITY.md#what-the-vault-trusts) before anybody puts money in it.

## 6. Give holders a button

[`examples/redeem.mjs`](../examples/redeem.mjs) is a whole redemption: a quote, and one call that the user signs. `redeem_muxed` pays straight into one client's number at a custodian.

## If you change the contracts

`cargo test` runs in a few minutes, offline once the crates are there. To try your token as it is on mainnet, add its contract to [`tools/fork_mainnet.mjs`](../tools/fork_mainnet.mjs) and a line to `funds()` in [`tests/mainnet.rs`](../contracts/clearexit_vault/tests/mainnet.rs): it goes through a redemption, a clawback, a freeze, an exit and a repo, in a copy of the ledger. [`regressions.rs`](../contracts/clearexit_vault/src/regressions.rs) has the mistakes we already made for you.
