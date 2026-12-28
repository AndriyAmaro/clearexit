<div align="center">

# ClearExit

### Cash out a tokenized Treasury on a Sunday, on Stellar

[![CI](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml)
[![Heartbeat: redeems for real twice a day](https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml)
[![Stellar Protocol 30](https://img.shields.io/badge/Stellar-Protocol%2030-7b4dc4)](https://stellar.expert/explorer/testnet/contract/CBFPT3BNFMHIN7YVBVUEMBOATTD7H4DQXYLS7BPM2UB7XOLF6BJMRUGM)
[![Tests: 82](https://img.shields.io/badge/contract%20tests-82-23784a)](#tested-like-it-matters)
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
  <tr><td align="right"><b>~4&nbsp;s</b></td><td>from signing to USDC in the account, any hour of any day (3.8 to 4.8 s in our last four runs; <a href="https://andriyamaro.github.io/clearexit/">time your own</a>)</td></tr>
  <tr><td align="right"><b>0</b></td><td>wallets needed to try it: the page signs real Testnet transactions with a throwaway account</td></tr>
  <tr><td align="right"><b>3</b></td><td>roles you can play: the holder, the LP the issuer never approved, and the issuer who tries to trap an LP</td></tr>
  <tr><td align="right"><b>1%</b></td><td>is the most the price may move in a day, even if all three feeds and the admin agree on more</td></tr>
  <tr><td align="right"><b>2&nbsp;/&nbsp;3</b></td><td>price feeds must be fresh and all fresh feeds within 2% of each other, or the vault refuses to price</td></tr>
  <tr><td align="right"><b>94&nbsp;/&nbsp;94</b></td><td>public checks pass in <code>tools/check.py</code>, which rebuilds the vault's books from ledger events and trusts nothing in this repository</td></tr>
  <tr><td align="right"><b>2×&nbsp;a&nbsp;day</b></td><td>a robot with no keys redeems for real, tries to trap an LP, and pays the contracts' storage rent (<a href="https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml">log</a>)</td></tr>
</table>

<p align="center">
<a href="https://andriyamaro.github.io/clearexit/"><img src="docs/dashboard.png" width="860" alt="The ClearExit page after a visitor played the issuer: it issued its own Stellar asset, deployed a vault for it, took 200 tokens back, froze the other 300, and the liquidity provider was still paid 480.05 tUSDC. Each step links to its transaction."></a>
<br><sub>A visitor with no wallet plays the issuer: claws back, freezes, and still cannot trap the liquidity provider. Every line is a real transaction.</sub>
</p>

## Check it in 5 minutes

1. **Be the issuer.** Open the [live page](https://andriyamaro.github.io/clearexit/), choose *I am the issuer, and I want my tokens back*, press the button. You issue a real Stellar
   asset with clawback on and get a vault for it, you claw back 200 of its 500 tokens and freeze the rest, and the LP is paid anyway. The other two tabs redeem 100 tTBILL and take an unapproved LP in and out.
2. **Audit it.** `python3 tools/check.py` (standard library only, no key, about 40 seconds). It ends with `94/94 checks passed`.
3. **Rebuild it.** `stellar contract build && python3 tools/check.py --wasm target/wasm32v1-none/release` proves the live contracts run the code you just read. CI does this on every push.
4. **Read the two files that matter:** the vault, [`clearexit_vault/src/lib.rs`](contracts/clearexit_vault/src/lib.rs), and the ten bugs we found in our own first version, [`regressions.rs`](contracts/clearexit_vault/src/regressions.rs).

**What is real.** The transactions, on Testnet. The asset controls: tTBILL is a classic Stellar asset whose issuer account requires approval, can revoke it and can claw back, so every freeze and clawback here is
done by the network's own asset contract, not by a token we wrote. The XLM and the Reflector price in the [second vault](#real-infrastructure).

**What is not.** The money: tTBILL and tUSDC are our test assets, and one click approves you to hold tTBILL, in place of an issuer's KYC. The NAV: three operators with separate keys sign it, and we are all three, so
they show the guard at work, not independent data. The code is unaudited, and no issuer or liquidity provider has committed to this.

## What the judges asked for, and where it is

| Asked for | Where it is |
|:--|:--|
| **Working product** (30) | the [live page](https://andriyamaro.github.io/clearexit/) runs complete journeys with real transactions, no wallet and no server; ten contracts on Testnet; a [robot](.github/workflows/heartbeat.yml) repeats the journeys twice a day; [`check.py`](tools/check.py) audits all of it from public data |
| **Innovation** (25) | [**claims**](#how-an-lp-leaves-a-frozen-vault): a freeze or a refused approval can delay an LP's tokens but never take them, and a later clawback is shared by everyone still exposed; [**attested NAV**](#a-price-for-sunday): Friday's NAV earns its yield until it expires, so Sunday has an honest price; a [daily price limit](#a-price-for-sunday) that no role can lift; [proofs that outlive RPC history](#proofs-that-do-not-expire) |
| **Market fit** (25) | [the problem](#the-problem), from the issuers' own documents: business-day redemption windows on one side, and lending pools with no answer to a clawback on the other |
| **Code quality** (20) | four small contracts, 82 tests including randomized runs that check who owns every unit, clippy with warnings denied, reproducible WASM, and [our own bugs on display](#ten-bugs-we-found-in-ourselves) |

## The problem

**The holder.** Tokenized funds trade around the clock and redeem in office hours. Franklin Templeton's BENJI, whose main chain is Stellar, takes requests at any time and
[processes them only in business hours on business days](https://www.franklintempleton.com/forms-literature/download-preview/9001-P). Redeeming Ondo's USDY on Stellar is
[manual, reviewed one by one, with a $5,000 minimum](https://docs.ondo.finance/general-access-products/usdy/minting-and-redeeming.md). A margin call on a Saturday does not wait.

**The liquidity provider.** Someone has to hold cash against those tokens on a Sunday, and on Stellar the tokens answer to their issuer: it can freeze an account, refuse one, or claw a balance back. The
[Blend v3 proposal](https://github.com/zenith-protocols/blend-v3-proposal) says what that does to a pool today: v2 has no accounting for a clawback, so the last to withdraw absorb the loss. Money that can be trapped does not come.

**Why now.** The Stellar Development Foundation reports real-world assets on the network going [from $869M to more than $6B during 2026](https://stellar.org/blog/foundation-news/stellar-2026-year-in-review), and
wants them used as collateral and in payments next. Instant exits for tokenized Treasuries already exist on Ethereum: RedStone Settle does it for Midas, and [calls Soroban a future step](https://www.redstone.finance/research/next-phase-rwa-stellar-2026/).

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

A quorum does not help when every operator is wrong, or bought. So the price may also move only 1% a day from its last anchor, and **no role can lift that**: not the feeds, not the admin, not all of them together. If a fund really does lose more, redemptions stop until the days catch up, and LPs can leave meanwhile.

### Stellar pieces it depends on

| Piece | What it does here |
|:--|:--|
| CAP-84 muxed addresses in contracts | a custodian redeems for client 42001 into one shared account, and the event carries the number |
| Clawback, revocation and required approval, on a classic asset | the reason the vault is built this way: it survives all three |
| SEP-40 oracles | the guard reads any provider with the standard interface, and does read Reflector |
| SEP-41 and the Stellar Asset Contract | every token in this deployment, tTBILL included, moves through the protocol's own contract |
| Storage rent anyone can pay | why the robot needs no keys to keep the deployment alive |

## On the ledger

| What happened | Transaction |
|:--|:--|
| Two LPs fund the vault with 30,000 and 20,000 tUSDC | [`4483ca99…`](https://stellar.expert/explorer/testnet/tx/4483ca990f0303e4f30d203c24de802ac5fdc894e3a43eca612b7085c5ccf94b) [`d7c0b9d5…`](https://stellar.expert/explorer/testnet/tx/d7c0b9d5a062bee914b7b19cee7a6e85bd9811b57e2f239599865380b3c4ae47) |
| 5,000 tTBILL redeemed for 5,199.4692487 tUSDC | [`30c57fbd…`](https://stellar.expert/explorer/testnet/tx/30c57fbdbc28e60d2e130b5f1c212445347183ea80acf408ce0d0d095a294fbd) |
| 3,000 tTBILL redeemed for 3,119.6815492 tUSDC, to client 42001 of a shared account | [`731f3e27…`](https://stellar.expert/explorer/testnet/tx/731f3e27039794caa3d21ef446b27119d1203be23fbe6ba1715eb7ddb2be42c5) |
| One feed is pushed 15% up; an account with no role trips the breaker; it resets once the feeds agree | [`192e765a…`](https://stellar.expert/explorer/testnet/tx/192e765a5041e7d580a40f154504d8ccbf663742716412763eb39636ecd1d3fb) [`59d3dde4…`](https://stellar.expert/explorer/testnet/tx/59d3dde4b58c5d4517b4cb8d0c440da0d78179aa3233cf18c29e8941e2b4f6a1) [`ec1d3cf6…`](https://stellar.expert/explorer/testnet/tx/ec1d3cf637ab89b3da345002d7509d9a35f2e66a46af193c71d75525e4b180ee) |
| **The issuer claws back** 1,600 of the vault's 8,000 tTBILL; the loss is booked and the vault quarantined | [`7fb3522a…`](https://stellar.expert/explorer/testnet/tx/7fb3522ae11a76b8c90f8a930b569deae1c9ddfd6b03f05fc11dfed53746f077) [`593541bc…`](https://stellar.expert/explorer/testnet/tx/593541bc504f6cc2406843d41d37e9ef3f45bc6d7f6d9b7ebf6b6c5dcde4770d) |
| An LP that may not hold tTBILL leaves during the quarantine: 16,672.3396808 tUSDC at once, 2,560 tTBILL kept as its claim | [`6b505859…`](https://stellar.expert/explorer/testnet/tx/6b5058596e372f61887cd1f9a86054239004cc562d160c07155eae46ab78a37f) |
| It then sells the claim for 2,662.128 tUSDC | [`40fb4b85…`](https://stellar.expert/explorer/testnet/tx/40fb4b857e89f3d70e3f4147e511dd53b9c118775c4a910107d9506cb6286b1c) |
| **The issuer freezes the vault**, and another LP leaves: 3,724.3969202 tUSDC paid, 1,066.6666666 tTBILL kept as a claim | [`d6c9d8fc…`](https://stellar.expert/explorer/testnet/tx/d6c9d8fc10c9e92448c9dd8d07db99f0656b8440da53ea98b31efae3ffbcbe9e) [`bedb9228…`](https://stellar.expert/explorer/testnet/tx/bedb9228ad4f5849d497c2fcd9f15bf6c4ef594ffd2d33d5e7624a0b7c078df9) |
| After the freeze, the claim goes to its custodian | [`d4db8fcd…`](https://stellar.expert/explorer/testnet/tx/d4db8fcd06bdeefca83780eb41e122540d9876517d9c9c9db3d243ec9d2382c8) |
| A desk buys 2,000 tTBILL and puts 2,085 tUSDC back in the vault | [`4d7da101…`](https://stellar.expert/explorer/testnet/tx/4d7da10101b74f147d6d62e4404714d182e32f8f899eb5d600a32cee5e0e20b7) |
| **All three feeds agree on a price 5% too high.** The guard refuses it, and refuses the admin's reset until they are back | [`d0967c38…`](https://stellar.expert/explorer/testnet/tx/d0967c38e7641d64b0ba6c5fffe2a1aeb46a02b61d8a6c097f6e9599f822e6a4) [`81df7cf2…`](https://stellar.expert/explorer/testnet/tx/81df7cf20eb63e876e030e349272c45bb05156625fcadb1a3f7876213b9e51d4) [`24196f5c…`](https://stellar.expert/explorer/testnet/tx/24196f5c0e468873a52e9ffc7e8c7342809412af8bc97854839103db6481d3e6) [`a60d4e6b…`](https://stellar.expert/explorer/testnet/tx/a60d4e6b2d956e3c7470de08d305634df72b07eaf27e773439cb59a64c0a0e23) [`b3d0be41…`](https://stellar.expert/explorer/testnet/tx/b3d0be4157fbb01d9f2e2f55acd11c1d7c8f580b4e85575e735769a6d9e434b7) |

### Real infrastructure

The same vault and guard code, with nothing of ours on the redeemed side: [`CB2BWR…W3AA`](https://stellar.expert/explorer/testnet/contract/CB2BWRJ5GUNX4YZUDRRHNFCIYQZ3R6IQ3BTZKXJBWS7VR4YYZTH6W3AA) holds **XLM through the network's own Stellar Asset Contract**, and [`CDXXAD…SADA`](https://stellar.expert/explorer/testnet/contract/CDXXADQE2H7RRSKGCB27NLPDXNLMJWLNMLXWZKTYUKTQDU3N47FJSADA) prices it from the
**live Reflector feed** alone. 1,000 XLM redeemed for 110.137167 tUSDC at Reflector's price of that minute: [`70d756a5…`](https://stellar.expert/explorer/testnet/tx/70d756a586f42612413dc3c7b1f52f1c4cbe290d67b28725a327e9404aa3e1c1). When Reflector stops for more than an hour, this vault refuses to redeem, and the auditor reports it.

### Proofs that do not expire

Testnet RPC deletes contract events after 7 days, so most on-chain claims in a hackathon cannot be checked by the time someone reads them. The transaction result keeps `sha256(return value + events)` for good. We store the events in
[`deployment/testnet.json`](deployment/testnet.json), and the auditor (and the page, in your browser) hashes them against the ledger before believing a single number. It then replays them from zero and must land on the vault's books to the last unit.
A Testnet reset would still erase it all: none is [announced](https://developers.stellar.org/docs/networks), and one command redeploys everything.

## When something breaks

| Failure | What the vault does |
|:--|:--|
| One feed is wrong, stale, or its contract is broken | the other two carry the quorum; a wrong price more than 2% away stops redemptions |
| Every feed is wrong in the same way | a move of more than 1% in a day is refused, whoever signs it |
| No safe price at all | the quote answers "not executable", redemptions fail with `OracleUnavailable`, withdrawals keep working |
| Issuer claws tokens back | anyone books it with `reconcile_clawback`, and so does the next transaction; above 5% of the inventory, redemptions stop until the admin reviews |
| Many small clawbacks | they add up until the review, so slicing does not get under the limit |
| Issuer freezes the vault or refuses an LP | cash leaves, tokens wait as a claim |
| A run on the vault | redemptions stop at a 10% cash reserve; LP withdrawals do not have a floor |
| The admin turns hostile | it can pause redemptions and, after a 24-hour delay, change fees within a 5% cap; it has no function that moves funds or stops a withdrawal |
| The USDC issuer freezes the vault | nobody can be paid in cash until it is lifted; no shares are burned, so nothing is lost by trying |
| Someone donates tokens to bend the share price | shares follow the booked amounts, not the balance |

Operators have a [runbook](docs/INCIDENT.md); the full threat model is in [SECURITY.md](SECURITY.md).

## Tested like it matters

82 contract tests, run against the network's real asset contract with approval, revocation and clawback on. Ten are for [our own bugs](contracts/clearexit_vault/src/regressions.rs), twelve for [claims](contracts/clearexit_vault/src/claims.rs). Four of them run long random sequences of deposits, redemptions, exits, freezes and clawbacks and check after every step
that the vault is solvent and that each unit has an owner.

**The tests are tested too.** On every contract change, [cargo-mutants](https://github.com/AndriyAmaro/clearexit/actions/workflows/mutants.yml) breaks the code in 461 ways that compile and runs the tests against each. They notice 460. The one they miss changes nothing: it turns `>` into `>=` on a line that equal values never reach.
The first run missed 84, and closing them is how we found the order of the feeds and the exact limits had no test.

### Ten bugs we found in ourselves

Our first version was live, with every test and every public check green. A review the day before the deadline, and then running the page against the real network, found ten defects. Each one has a test that fails on the old code:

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
node tools/heartbeat.mjs                        # the three journeys from a terminal, about 2 minutes
```

The contracts, with Rust 1.101.0 (target `wasm32v1-none`) and [Stellar CLI](https://developers.stellar.org/docs/tools/cli) 30.0.1:

```bash
cargo test                                      # 82 tests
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
| `tools`, `scripts` | auditor, heartbeat, deployment |

**Going to mainnet** takes an audit, feeds operated by independent providers, an issuer that approves the vault, a multisig admin, and LPs. The contracts take any SEP-41 token and any SEP-40 feed, so none of it needs a rewrite.

Built for [Stellar Hacks: Full Orbit](https://dorahacks.io/hackathon/stellar-hacks-full-orbit/detail) by Andri Amaro with Claude as a coding agent. [MIT license](LICENSE).
