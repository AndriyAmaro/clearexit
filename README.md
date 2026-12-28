<div align="center">

# ClearExit

### Cash out a tokenized Treasury on a Sunday, on Stellar

[![CI](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml)
[![Heartbeat: redeems for real twice a day](https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml)
[![Watchman: every half hour](https://github.com/AndriyAmaro/clearexit/actions/workflows/watch.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/watch.yml)
[![Stellar Protocol 30](https://img.shields.io/badge/Stellar-Protocol%2030-7b4dc4)](https://stellar.expert/explorer/testnet/contract/CCYKNJ6R4KFI2AJ5CO4WCAYQCZ33T3HW6ELQIY3WSMVA6OBTT6U2BJ32)
[![Tests: 87](https://img.shields.io/badge/contract%20tests-87-23784a)](#tested-like-it-matters)
[![License: MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE)

**[Try it live, no wallet](https://andriyamaro.github.io/clearexit/)** &nbsp;|&nbsp;
[For the judges](#what-the-judges-asked-for-and-where-it-is) &nbsp;|&nbsp;
[The problem](#the-problem) &nbsp;|&nbsp;
[On the ledger](#on-the-ledger) &nbsp;|&nbsp;
[When something breaks](#when-something-breaks) &nbsp;|&nbsp;
[Run it](#run-it)

</div>

**What it does, in four lines:** liquidity providers fund a vault with USDC; a holder of a tokenized fund redeems against it in one transaction, any day, at a
guarded oracle price; a custodian can have each client paid by number inside one account; and when the token's issuer freezes it or claws it back,
the loss is booked in the open and **every liquidity provider can still leave with its share of what remains**, even one the issuer never approved.

<table>
  <tr><td align="right"><b>~4&nbsp;s</b></td><td>from signing to USDC in the account, any hour of any day (3.8 to 4.8 s in the runs we timed; <a href="https://andriyamaro.github.io/clearexit/">time your own</a>)</td></tr>
  <tr><td align="right"><b>0</b></td><td>wallets needed to try it: the page signs real Testnet transactions with a throwaway account</td></tr>
  <tr><td align="right"><b>4</b></td><td>roles you can play: the holder, the LP the issuer never approved, the issuer who tries to trap an LP, and the insider who controls every price feed and lies</td></tr>
  <tr><td align="right"><b>USTRY, BENJI</b></td><td>and Circle's USDC, priced by RedStone and Reflector: the deployed bytes also run on <a href="#on-mainnets-own-ledger">a copy of mainnet's ledger</a>, with the assets and oracles a real vault would use</td></tr>
  <tr><td align="right"><b>0.5%</b></td><td>a day is as fast as the tTBILL price may move, even if all three feeds and the admin agree on more (<a href="#a-price-for-sunday">the exact rule</a>)</td></tr>
  <tr><td align="right"><b>2&nbsp;/&nbsp;3</b></td><td>price feeds must be fresh and all fresh feeds within 2% of each other, or the vault refuses to price</td></tr>
  <tr><td align="right"><b>95&nbsp;/&nbsp;95</b></td><td>public checks pass in <code>tools/check.py</code>, which rebuilds the vault's books from ledger events and trusts nothing in this repository</td></tr>
  <tr><td align="right"><b>2</b></td><td>robots with no keys: the <a href="https://github.com/AndriyAmaro/clearexit/actions/workflows/watch.yml">watchman</a> looks after the vaults every half hour, the <a href="https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml">heartbeat</a> repeats all four roles twice a day and pays the storage rent</td></tr>
</table>

<p align="center">
<a href="https://andriyamaro.github.io/clearexit/"><img src="docs/dashboard.png" width="860" alt="The ClearExit page after a visitor played the issuer: it issued its own Stellar asset, deployed a vault for it, took 200 tokens back, froze the other 300, and the liquidity provider was still paid 480.05 tUSDC. Each step links to its transaction."></a>
<br><sub>A visitor with no wallet plays the issuer: claws back, freezes, and still cannot trap the liquidity provider. Every line is a real transaction.</sub>
</p>

## Check it in 5 minutes

1. **Be the issuer.** Open the [live page](https://andriyamaro.github.io/clearexit/), choose *I am the issuer, and I want my tokens back*, press the button. You issue a real Stellar
   asset with clawback on and get a vault for it, you claw back 200 of its 500 tokens and freeze the rest, and the LP still leaves with all the cash, 480 of the 1,000 it put in, and its frozen tokens in its name. What you clawed back is a loss, shown as one. Then be the insider: *I control every price feed, and I lie*. The other two tabs redeem 100 tTBILL and take an unapproved LP in and out.
2. **Audit it.** `python3 tools/check.py` (standard library only, no key, about 40 seconds). It ends with `95/95 checks passed`; step 3 adds four and ends with 99.
3. **Rebuild it.** `stellar contract build && python3 tools/check.py --wasm target/wasm32v1-none/release` proves the live contracts run the code you just read. CI does this on every push.
4. **Read the two files that matter:** the vault, [`clearexit_vault/src/lib.rs`](contracts/clearexit_vault/src/lib.rs), and the ten bugs we found in our own first version, [`regressions.rs`](contracts/clearexit_vault/src/regressions.rs).

**What is real.** The transactions, on Testnet. The asset controls: tTBILL is a classic Stellar asset whose issuer account requires approval, can revoke it and can claw back, so every freeze and clawback here is
done by the network's own asset contract, not by a token we wrote. The XLM and the Reflector price in the [second vault](#real-infrastructure). The USDC, USTRY, BENJI, RedStone and Reflector entries in the [mainnet copy](#on-mainnets-own-ledger), though what the tests do with them happens in the copy only.

**What is not.** The money: tTBILL and tUSDC are our test assets, and one click approves you to hold tTBILL, in place of an issuer's KYC. The NAV: three operators with separate keys sign it, and we are all three, so
they show the guard at work, not independent data. Our NAV statement is valid for 45 days, so the page outlives the judging; a real fund would sign one per business day, valid to the next. When you play the issuer, your
asset is priced by the tTBILL feeds. The code is unaudited, and no issuer or liquidity provider has committed to this.

## What the judges asked for, and where it is

| Asked for | Where it is |
|:--|:--|
| **Working product** (30) | the [live page](https://andriyamaro.github.io/clearexit/) runs complete journeys with real transactions, no wallet and no server; ten contracts on Testnet; [two robots](#two-robots-no-keys) use it and look after it; the same bytes run on [mainnet's own ledger](#on-mainnets-own-ledger), in a copy; [`check.py`](tools/check.py) audits all of it from public data |
| **Innovation** (25) | [**claims**](#how-an-lp-leaves-a-frozen-vault): a freeze or a refused approval stops an LP's tokens, but not its cash, and not its title to the tokens; a later clawback is shared by everyone still exposed; [**attested NAV**](#a-price-for-sunday): Friday's NAV earns its yield until it expires, so Sunday has an honest price; a [daily price limit](#a-price-for-sunday) that no role can lift; [proofs that outlive RPC history](#proofs-that-do-not-expire) |
| **Market fit** (25) | [the problem](#the-problem), from the issuers' own documents: business-day redemption windows on one side, and lending pools with no answer to a clawback on the other |
| **Code quality** (20) | four small contracts, 87 tests including randomized runs that check who owns every unit, clippy with warnings denied, reproducible WASM, and [our own bugs on display](#ten-bugs-we-found-in-ourselves) |

## The problem

**The holder.** Tokenized funds trade around the clock and redeem in office hours. Franklin Templeton's BENJI, whose main chain is Stellar, takes requests at any time and
[processes them only in business hours on business days](https://www.franklintempleton.com/forms-literature/download-preview/9001-P). Redeeming Ondo's USDY on Stellar is
[manual, reviewed one by one, with a $5,000 minimum](https://docs.ondo.finance/general-access-products/usdy/minting-and-redeeming.md). A margin call on a Saturday does not wait.

**The liquidity provider.** Someone has to hold cash against those tokens on a Sunday, and on Stellar the tokens answer to their issuer: it can freeze an account, refuse one, or claw a balance back. The
[Blend v3 proposal](https://github.com/zenith-protocols/blend-v3-proposal) says what that does to a pool today: v2 has no accounting for a clawback, so the last to withdraw absorb the loss. Money that can be trapped does not come.

**Why now.** The Stellar Development Foundation reports real-world assets on the network going [from $869M to more than $6B during 2026](https://stellar.org/blog/foundation-news/stellar-2026-year-in-review), and
wants them used as collateral and in payments next. Instant exits for tokenized Treasuries already exist on Ethereum: RedStone Settle [does it for Midas](https://www.redstone.finance/blog/redstone-settle-powers-instant-redemptions-for-midass-mtbill/), and RedStone [calls Soroban a future step](https://www.redstone.finance/research/next-phase-rwa-stellar-2026/).

**Who uses it.** Custodians and desks redeeming for clients; market makers who earn the 0.25% fee and restock the vault at NAV; issuers who want weekend liquidity without giving up their compliance controls.

## How it works

```mermaid
sequenceDiagram
    autonumber
    participant LP as Liquidity provider
    participant V as ClearExit vault
    participant G as Oracle guard
    participant H as Holder or custodian
    participant D as Desk
    LP->>V: deposit_usdc: shares at NAV
    H->>V: redeem_muxed(tokens, client number, minimum)
    V->>G: safe price?
    G-->>V: median of fresh feeds, or a refusal
    V->>H: USDC in the same transaction, event names the client
    D->>V: settle_rwa: USDC in, tokens out at NAV
    Note over V: issuer claws back or freezes
    V->>V: reconcile_clawback: loss booked, vault quarantined (anyone can call)
    LP->>V: withdraw_pro_rata: always open
    V->>LP: USDC now, tokens now or as a claim
```

### How an LP leaves a frozen vault

A pool that holds a regulated token owes each LP some cash and some tokens. If the token refuses to move, most designs either lock the LP in or make it give up the tokens. ClearExit splits the two:

- **Cash leaves at once.** Withdrawals ignore the pause, the quarantine and the oracle.
- **Tokens leave if they can.** If the transfer is refused, they become a **claim**: set aside from the pool, in the LP's name.
- **The claim has two ways out.** `claim_rwa` delivers it to an account the issuer accepts, such as the LP's custodian. `redeem_claim` sells it to the vault for USDC, for an LP that will never be approved.
- **Nobody escapes a clawback by leaving first.** The issuer takes tokens from one balance, so the loss is split between the pool and the claims in proportion.

### A price for Sunday

A fund strikes its NAV on business days. A feed that repeats Friday's number looks stale by Sunday; a feed that stamps it as new is lying. `attest_nav` publishes the NAV with its yield and an **expiry**: the
price accrues by the second and stops being valid on time. Superstate's oracle for USTB [works on the same idea](https://docs.superstate.com/investors/tokenized-funds/nav-income-and-yield.md) on Ethereum. The
[guard](contracts/oracle_guard/src/lib.rs) then reads every SEP-40 feed, puts 7, 8 and 14 decimals on one scale, drops the stale and the broken, and gives a median only with a quorum in agreement. Anyone can trip its breaker when feeds
disagree; only a healthy set of feeds lets the admin reset it.

A quorum does not help when every operator is wrong, or bought. So the price may also be at most 0.5% away from its last anchor, and **no role can lift that**: not the feeds, not the admin, not all of them together. The anchor moves to the current price once a day,
when the vault is used. So the most that fits in 24 hours of use is two steps, one on each side of that moment, about 1%; days without use add 0.5% each, which is why the [watchman](#two-robots-no-keys) uses it every day. If a fund really does lose more, redemptions stop until the days catch up, and LPs can leave meanwhile.

### Stellar pieces it depends on

| Piece | What it does here |
|:--|:--|
| CAP-84 muxed addresses in contracts | a holder redeems into a custodian's shared account as client 42001, and the USDC transfer itself carries the number |
| Clawback, revocation and required approval, on a classic asset | the reason the vault is built this way: it survives all three |
| SEP-40 oracles | the guard reads any provider with the standard interface, and does read Reflector |
| SEP-41 and the Stellar Asset Contract | every token in this deployment, tTBILL included, moves through the protocol's own contract |
| Storage rent anyone can pay | why the robot needs no keys to keep the deployment alive |

## On the ledger

| What happened | Transaction |
|:--|:--|
| Two LPs fund the vault with 30,000 and 20,000 tUSDC | [`432626f4…`](https://stellar.expert/explorer/testnet/tx/432626f454c5df5caf942c346c4cb15f31d3c11a677ea00e763c3ed136253104) [`09f5ffbe…`](https://stellar.expert/explorer/testnet/tx/09f5ffbeab1f47108f7b8d56a679a0d9bd5b72b9b153807b174bbc3b09ca6d6b) |
| 5,000 tTBILL redeemed for 5,199.4692487 tUSDC | [`c97ed1f2…`](https://stellar.expert/explorer/testnet/tx/c97ed1f243fde8a8643946ce587b95320947d7250b39681191913d29f9a1c7e4) |
| 3,000 tTBILL redeemed for 3,119.6815492 tUSDC, to client 42001 in the custodian's shared account | [`a5660b74…`](https://stellar.expert/explorer/testnet/tx/a5660b74aa4fcb684f6b9827db2f912b1d7006efb3766a351fa3300b7f368653) |
| One feed is pushed 15% up; an account with no role trips the breaker; it resets once the feeds agree | [`96233702…`](https://stellar.expert/explorer/testnet/tx/96233702cc13651dc897a05f10d71162c4b197cefe097985abe5f340f9b7fb2f) [`14fbd7df…`](https://stellar.expert/explorer/testnet/tx/14fbd7dfe1ecc268860a796af432280ae8fdc1932fde59918b6c35da6e380cb7) [`23ffb081…`](https://stellar.expert/explorer/testnet/tx/23ffb081770f5a3b38e4146bac9c85e5422a07a071cd7021b343450d31382d0f) |
| **The issuer claws back** 1,600 of the vault's 8,000 tTBILL; the loss is booked and the vault quarantined | [`4efba3a7…`](https://stellar.expert/explorer/testnet/tx/4efba3a76f35a1216a3c0654b1fe976a524d8a3b5100f60cc9880dd81a7e7133) [`bfc8ca4b…`](https://stellar.expert/explorer/testnet/tx/bfc8ca4b737efdfd26d477556a2316ed6b3e42f6723bb730be6dd33f9c49f960) |
| An LP that may not hold tTBILL leaves during the quarantine: 16,672.3396808 tUSDC at once, 2,560 tTBILL kept as its claim | [`d9c26624…`](https://stellar.expert/explorer/testnet/tx/d9c26624696396ea4b7f89009fca4032ffad8439975b3a205dc1f69d25c2f503) |
| It then sells the claim for 2,662.128 tUSDC | [`d2341273…`](https://stellar.expert/explorer/testnet/tx/d23412731e287a12cbf9868316bbfd88f96c76869ef7245d801d89e3bbec7b4c) |
| **The issuer freezes the vault**, and another LP leaves: 3,724.3969202 tUSDC paid, 1,066.6666666 tTBILL kept as a claim | [`87ebaa06…`](https://stellar.expert/explorer/testnet/tx/87ebaa06efed9bdcb749c1956a99d3f223493cdadb6700dffa68940beba6851b) [`d99803b4…`](https://stellar.expert/explorer/testnet/tx/d99803b4241a7b76bb6f0af4de94106343fb8eacc5c279a64ca94c2e1b93c9ec) |
| After the freeze, the claim goes to its custodian | [`3eca692b…`](https://stellar.expert/explorer/testnet/tx/3eca692bae6cc05682f0c5a62ddafd6d652192091e8097ac411989398397dff5) |
| A desk buys 2,000 tTBILL and puts 2,085 tUSDC back in the vault | [`996d8dcb…`](https://stellar.expert/explorer/testnet/tx/996d8dcb9039ef35cbc635a894e72298210b37ef0e4a007c377458a0e41770a2) |
| **All three feeds agree on a price 5% too high.** The guard refuses it, and refuses the admin's reset until they are back | [`076267a4…`](https://stellar.expert/explorer/testnet/tx/076267a4cebcb3cf60129b311a008a2d35d222c4edc99a980f789c49c12b5bbc) [`b9641511…`](https://stellar.expert/explorer/testnet/tx/b96415116c89e4021b38139cde27409b27612655aabd86e452e80cafa3275fd9) [`bf01c884…`](https://stellar.expert/explorer/testnet/tx/bf01c884d47c449ed52fe83dda9fab61973b2f0e001bea98c4bc7fc253b18760) [`2779c100…`](https://stellar.expert/explorer/testnet/tx/2779c1002f559d824ca02a8b143a545994872c985c45e63611b2ffe4fe771587) [`22439456…`](https://stellar.expert/explorer/testnet/tx/224394561a76f9227cf22620c14fe9b9a4b3828042fb581d3ad5a718e2cf476b) |

### Real infrastructure

The same vault and guard code, with nothing of ours on the redeemed side: [`CACBTB…MA6S`](https://stellar.expert/explorer/testnet/contract/CACBTB37Y4X5NFNOCNR7HFOZF4Y6LT4JWXIUXCXKVILKSI7JJAVVMA6S) holds **XLM through the network's own Stellar Asset Contract**, and [`CDGHA6…ZDH2`](https://stellar.expert/explorer/testnet/contract/CDGHA66HF2AWQDYMJPX5645UDHCYSK3EB24IB5KYDZVX7KKZ2IY3ZDH2) prices it from the
**live Reflector feed** alone. Its limits are its own: one feed, and 20% a day, because XLM moves like that. 1,000 XLM redeemed for 109.9542255 tUSDC at Reflector's price of that minute: [`af02e1db…`](https://stellar.expert/explorer/testnet/tx/af02e1db3acc206c95157123bb80b3b9a484dbf0c9f634763273ad29f202ea25). When Reflector stops for more than an hour, this vault refuses to redeem, and the auditor reports it.

### On mainnet's own ledger

A test asset proves the idea; it does not prove that the vault gets along with the tokens and oracles that exist. So [`tests/mainnet.rs`](contracts/clearexit_vault/tests/mainnet.rs) takes **the bytes Testnet runs**, checks their hash, and runs them on ledger entries copied from
Stellar mainnet: Circle's USDC, Etherfuse's USTRY and Franklin Templeton's BENJI, with the flags their issuers set, and the RedStone and Reflector oracle contracts with their data.

| On mainnet ledger 66,241,513 | Result |
|:--|:--|
| USTRY priced by two operators unrelated to us and to each other | Reflector $1.0836341, RedStone $1.0850590; the guard accepts them, with 8 and 14 decimals |
| 100 USTRY redeemed | 108.1635633 USDC |
| Etherfuse's account claws back 400 of 1,000 USTRY and freezes the vault | loss booked, quarantine, and the LP leaves with all the cash and a claim on the 600 left |
| Both oracles go silent for two days | redemptions stop, the LP leaves whole |
| BENJI, which admits nobody by default | the vault needs Franklin Templeton's approval; the LP never does |

It runs offline with `cargo test`. `node tools/fork_mainnet.mjs` copies the ledger of this minute instead, and the heartbeat does that twice a day. Nothing was sent to mainnet: in the copy, the tests sign for the issuers. None of these companies takes part in this project.
No standard SEP-40 feed publishes BENJI, so there the price is ours, a flat $1.00.

### Two robots, no keys

Everything a vault needs from the outside is open to anyone, so the robots have no key and no role. They run on GitHub Actions with a throwaway account, and the page shows their last run.

- **[Watchman](tools/watch.mjs)**, every half hour. It books a clawback the vault has not noticed, moves the anchor of the daily price limit so that idle days do not widen it, trips the breaker if the feeds disagree, and warns a week before a NAV statement ends. It writes only when there is something to do. It works for any ClearExit vault: `node tools/watch.mjs <vault id>`.
- **[Heartbeat](tools/heartbeat.mjs)**, twice a day. It plays all four roles of the page for real, then pays for 30 more days of storage.

GitHub may start a scheduled run late, and a vault does not depend on it: every transaction books a clawback first, and the guard refuses a bad price with or without a breaker.

### Proofs that do not expire

Testnet RPC deletes contract events after 7 days, so most on-chain claims in a hackathon cannot be checked by the time someone reads them. The transaction result keeps `sha256(return value + events)` for good. We store the events in
[`deployment/testnet.json`](deployment/testnet.json), and the auditor (and the page, in your browser) hashes them against the ledger before believing a single number. It then replays them from zero and must land on the vault's books to the last unit.
A Testnet reset would still erase it all: none is [announced](https://developers.stellar.org/docs/networks), and one command redeploys everything.

## When something breaks

| Failure | What the vault does |
|:--|:--|
| One feed is wrong, stale, or its contract is broken | the other two carry the quorum; a wrong price more than 2% away stops redemptions |
| Every feed is wrong in the same way | a move of more than 0.5% from the day's anchor is refused, whoever signs it |
| No safe price at all | the quote answers "not executable", redemptions fail with `OracleUnavailable`, withdrawals keep working |
| Issuer claws tokens back | anyone books it with `reconcile_clawback`, and so does the next transaction; above 5% of the inventory, redemptions stop until the admin reviews |
| Many small clawbacks | they add up until the review, so slicing does not get under the limit |
| Issuer freezes the vault or refuses an LP | cash leaves, tokens wait as a claim |
| A run on the vault | redemptions stop at a 10% cash reserve; LP withdrawals do not have a floor |
| The admin turns hostile | it can pause redemptions and, after a 24-hour delay, change fees within a 5% cap and the cash reserve up to 50%, which stops redemptions sooner; it can lift a quarantine at once. It has no function that moves funds or stops a withdrawal |
| The USDC issuer freezes the vault | nobody can be paid in cash until it is lifted; no shares are burned, so nothing is lost by trying |
| Someone donates tokens to bend the share price | shares follow the booked amounts, not the balance |

Operators have a [runbook](docs/INCIDENT.md); the full threat model is in [SECURITY.md](SECURITY.md).

## Tested like it matters

87 contract tests, run against the network's real asset contract with approval, revocation and clawback on. Four of them run the deployed bytes on [mainnet's ledger](#on-mainnets-own-ledger). Ten are for [our own bugs](contracts/clearexit_vault/src/regressions.rs), twelve for [claims](contracts/clearexit_vault/src/claims.rs). Four more run long random sequences of deposits, redemptions, exits, freezes and clawbacks and check after every step
that the vault is solvent and that each unit has an owner.

**The tests are tested too.** On every contract change, [cargo-mutants](https://github.com/AndriyAmaro/clearexit/actions/workflows/mutants.yml) breaks the code in 461 ways that compile and runs the tests against each. They notice 460. The one they miss changes nothing: it turns `>` into `>=` on a line that equal values never reach.
The first run missed 84, and closing them is how we found the order of the feeds and the exact limits had no test.

### Ten bugs we found in ourselves

Our first version was live, with every test and every public check green. A review the day before the deadline, and then running the page against the real network, found ten defects. Each one now has a test:

| Defect | What it could do |
|:--|:--|
| Leaving in cash burned the whole share | the LP's tokens went to the other LPs. Our showcase exit did exactly this |
| Tokens left by the last LP had no owner | the next deposit, of a tenth of a cent, could take $5,000 |
| The exit in kind failed if the issuer froze the vault | the exit we called unstoppable was not |
| A feed that crashes took the guard down | two healthy feeds of three were not enough |
| One feed could be registered twice | a single provider could form a quorum |
| The quote ignored the cash reserve | it said yes, the redemption said no |
| Quarantine compared losses with an old peak | losing 80% of what was left did not trigger it |
| Deposits into a wiped-out pool were accepted | new money was shared with dead shares |
| Restocking signed the exact price of the simulation | any price tick before the ledger closed voided it |
| The quote crashed along with the oracle | silence, exactly when a holder needs the answer |

## Run it

Node 22.18+ and Python 3. Nothing here needs a key.

```bash
git clone https://github.com/AndriyAmaro/clearexit && cd clearexit
python3 tools/check.py                          # audit the live deployment
npm ci --prefix web && npm run dev --prefix web # the page, at http://localhost:5173/clearexit/
node tools/heartbeat.mjs                        # the four journeys from a terminal, about 3 minutes
node tools/watch.mjs                            # what the watchman sees right now
```

The contracts, with Rust 1.101.0 (target `wasm32v1-none`) and [Stellar CLI](https://developers.stellar.org/docs/tools/cli) 30.0.1:

```bash
cargo test                                      # 87 tests
stellar contract build
node scripts/deploy_testnet.mjs                 # your own deployment, all scenarios included, about 5 minutes
```

**Redeem from your own app**, with a client from `stellar contract bindings typescript`. A quote and one call, with no approval step; the user signs the token amount and a minimum:

```ts
const quote = await vault.preview_redeem({ rwa_amount });      // executable: false when it would fail
await vault.redeem_muxed({ from, to: 'M…', rwa_amount, min_usdc_out: quote.net_usdc * 995n / 1000n });
```

| Path | What is in it |
|:--|:--|
| `contracts/clearexit_vault` | the vault: deposits, redemptions, exits, claims, clawback accounting |
| `contracts/oracle_guard` | SEP-40 median, quorum, daily price limit, circuit breaker |
| `contracts/price_feed` | a SEP-40 feed with attested NAV |
| `contracts/test_issuer` | administers the two test assets: faucet, approval, clawback |
| `web` | the page: static, reads and signs from the browser |
| `tools`, `scripts` | auditor, watchman, heartbeat, mainnet copy, deployment |

**Going to mainnet** takes an audit, feeds operated by independent providers, an issuer that approves the vault, a multisig admin, and LPs. The contracts take any SEP-41 token and any SEP-40 feed, so none of it needs a rewrite: the [tests on mainnet's ledger](#on-mainnets-own-ledger) already run them with USDC, USTRY, RedStone and Reflector. Storing the code of both contracts there costs about 67 XLM, by simulation.

Built for [Stellar Hacks: Full Orbit](https://dorahacks.io/hackathon/stellar-hacks-full-orbit/detail) by Andri Amaro with Claude as a coding agent. [MIT license](LICENSE).
