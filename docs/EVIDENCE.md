# Evidence

Every transaction, replay and drill behind the [README](../README.md), with its link. `python3 tools/check.py` checks the recorded scenarios on Testnet from public data.

## What happened on Testnet

| What happened | Transaction |
|:--|:--|
| Two LPs fund the vault with 30,000 and 20,000 tUSDC | [`d3410f9c…`](https://stellar.expert/explorer/testnet/tx/d3410f9c61a68bb2fb0755f5b529727020ecdaa03b0f9c5b82b9d293a460d42d) [`984ffcd6…`](https://stellar.expert/explorer/testnet/tx/984ffcd67d0857c030e9611776e6cf10d0c57c28c0c7841d81f162ee9af3af5e) |
| 5,000 tTBILL redeemed for 5,199.4697953 tUSDC | [`c0da87ff…`](https://stellar.expert/explorer/testnet/tx/c0da87ff3a3fce377f8d96487cecd297e46b8df0af42cc5d2aadf13737b90350) |
| 3,000 tTBILL redeemed for 3,119.6821254 tUSDC, to client 42001 in the custodian's shared account | [`76d61285…`](https://stellar.expert/explorer/testnet/tx/76d61285aa7659e84bc4830cb17cc16447fe7611e311a12008f9f209ebe1d5ad) |
| One feed is pushed 15% up; an account with no role trips the breaker; it resets once the feeds agree | [`f3734ef6…`](https://stellar.expert/explorer/testnet/tx/f3734ef61434ba369bf5d55a2003ebba9c938b2f81e713a467bb099a89504dec) [`3518e187…`](https://stellar.expert/explorer/testnet/tx/3518e18765cce847abbddfcdd6b39e42214fcf902eed5d14555db00f07ae3237) [`852970e1…`](https://stellar.expert/explorer/testnet/tx/852970e15b13c097485976df7d72bc73dc26633a0742ad94e633ba55efd05c87) |
| **The issuer claws back** 1,600 of the vault's 8,000 tTBILL; the loss is booked and the vault quarantined | [`f6e6a1e2…`](https://stellar.expert/explorer/testnet/tx/f6e6a1e2cebdf239db0e524fb4ffd210855277ba13ad6baf984e65a9edff25c4) [`037d5168…`](https://stellar.expert/explorer/testnet/tx/037d5168746320c94121c48ae53c173b923e437640922bd9a7480e982ca8b21d) |
| An LP that may not hold tTBILL leaves during the quarantine: 16,668.1696158 tUSDC at once, 2,560 tTBILL kept as its claim | [`bba745fc…`](https://stellar.expert/explorer/testnet/tx/bba745fc7ee2777cc1718c4e46f19b7b3956f3e365ed22e87d5885b73e45683a) |
| It then sells the claim for 2,662.1303518 tUSDC | [`274e55d2…`](https://stellar.expert/explorer/testnet/tx/274e55d2ec024e6eb3c9ec82bf7bb2b4ba80d3d29da7044515c7a519c4f8a7ee) |
| **The issuer freezes the vault**, and another LP leaves: 3,722.798208 tUSDC paid, 1,066.6666666 tTBILL kept as a claim | [`8cb8ec82…`](https://stellar.expert/explorer/testnet/tx/8cb8ec8286a2430015b4d12f2a4a1c0f3522b7dca6f662f6123764c5961d555b) [`0dae62d2…`](https://stellar.expert/explorer/testnet/tx/0dae62d2fe61a59218a68b6de010f5a7b9f74c4fa3f5a989236f90db38af1fc4) |
| After the freeze, the claim goes to its custodian | [`2632d42f…`](https://stellar.expert/explorer/testnet/tx/2632d42fd76bc5c60db99b0066862136eb59c1aa2557c9d9627c508f7f6665fd) |
| A desk buys 2,000 tTBILL and puts 2,082.3949509 tUSDC back in the vault: 2.6050491 below the price, its reward out of earlier fees | [`a27317f9…`](https://stellar.expert/explorer/testnet/tx/a27317f908921206618d31d523ab646b8bc42b29ff2875d460be54516f42d2a7) |
| **All three feeds agree on a price 5% too high.** The guard refuses it, and refuses the admin's reset until they are back | [`780197ab…`](https://stellar.expert/explorer/testnet/tx/780197ab61e5419f432610f9af77ece47256a4b95cca75b0090db909a441a1c9) [`1d4fb3ce…`](https://stellar.expert/explorer/testnet/tx/1d4fb3ce91c288d218e80330c97d6a5c4473d8ac603b98a0ad67b80f504bc2e5) [`55e439a0…`](https://stellar.expert/explorer/testnet/tx/55e439a0f99a4829bbda080f6d8160ce93266182ff6e2ac6cb0e050585c1bbf6) [`b3d71eb8…`](https://stellar.expert/explorer/testnet/tx/b3d71eb884f1584f49e15afc0b8a70c43fd575437b7e7c472a6b81bfbe7690df) [`d8fd72d2…`](https://stellar.expert/explorer/testnet/tx/d8fd72d25c7f6c5ac99b7610fe45333866bf6dc68c1a5a830057d68d226e17d6) |

## A loan that goes bad

A holder who needs cash can also borrow against the fund. On Stellar almost nobody does: RedStone counted more than $3 billion of tokenized assets in July 2026, and [just over $2 million](https://thedefiant.io/news/defi/stellar-rwa-3-billion-defi-tvl-gap-redstone-report) in the Blend pools that accept them. One reason is the last step. When a loan goes bad, Blend pays whoever repays it with the collateral, and a regulated fund can only go to an account its issuer approved. That leaves few liquidators, and too few liquidators is how a pool ends up with bad debt. On EVM chains, RedStone Settle answers with [a list of verified solvers](https://blog.redstone.finance/2026/04/28/redstone-settle-bringing-instant-settlement-to-real-world-assets-liquidations/).

Our answer is that the liquidator does not need the fund. [One small contract](../contracts/liquidator/src/lib.rs) takes the auction with the liquidator's cash, repays Blend, sells the collateral to the vault at the guarded price and returns the cash with the profit, or undoes everything. The issuer approves that contract once, and after that anyone with the cash can liquidate, on any day, while the vault has cash of its own. It has no admin and keeps nothing.

| On a Blend v2 market, [`CDZQ7E…RSLM`](https://stellar.expert/explorer/testnet/contract/CDZQ7ESLIQFVGS7B7VZJ32BVQ6EUDFUERK545NQNGTG2CUDH4FMMRSLM) | Transaction |
|:--|:--|
| A borrower puts up 10,000 tTBILL and borrows 8,913.1975874 tUSDC, all the market allows | [`95c83fbd…`](https://stellar.expert/explorer/testnet/tx/95c83fbd63ed176bbbd8558da3bb94419d31c12d45196721491e492dd8acb723) |
| Interest outgrows the collateral, and half of the loan goes to auction | [`ba1b5abc…`](https://stellar.expert/explorer/testnet/tx/ba1b5abcc343fa5ab9041926083f75d1e6c97b6f6f333c623f538e03aabf0bcd) |
| **193 ledgers later, an account that was never approved to hold tTBILL liquidates it:** 4,456.7722194 tUSDC repaid to Blend, 4,424.466135 tTBILL sold to the vault, 144.3678661 tUSDC of profit | [`d53533b4…`](https://stellar.expert/explorer/testnet/tx/d53533b4212efa4b3987860a2ff5870aa5ee262b4a7293399f4d9f1ba82a19c6) |
| A desk takes the tTBILL off the vault, which is ready for the next one | [`5af82e01…`](https://stellar.expert/explorer/testnet/tx/5af82e01c8e69cb07a4b3d928c16130d84f3015845aa8ad9f7535755bad50cbe) |

**What is Blend's and what is ours.** The pool, its factory, its backstop and the backstop's exchange were created from the bytes Blend uploaded to Testnet, and the pool's are [the same its mainnet pools run](../contracts/liquidator/blend/README.md); the auditor checks all four hashes. The market itself is ours, insured with a test BLND, because the public one asks for a deposit of a token only Blend can issue. The interest and the auction ran in real time.

**Why on a Sunday too.** Blend refuses a price older than a day. In [the tests](../contracts/liquidator/src/test.rs), a feed that stops on Friday leaves the pool blind on Sunday: nobody can liquidate. With the [attested NAV](DESIGN.md#a-price-for-sunday) the same pool works. **What it still needs:** an issuer that approves the pool and this contract, a vault with cash, and a liquidator with enough of it for one transaction. No lending market uses this yet, but the contract already runs [against a real one](#on-mainnets-own-ledger), in a copy of mainnet's ledger: Etherfuse's pool, with its USTRY reserve.

## A repo that nobody repays

In October Ascend and M1X Global did [the first institutional repo on Stellar](https://stellar.org/blog/foundation-news/stellar-2026-year-in-review): cash against a tokenized bond, rolled 72 times, once an hour, through a weekend, and then [repaid](https://dealroom.co/news/165429-first-institutional-repo-on-stellar-runs-72-automated-rolls-at-3-98/). That is the good end. In the other one the lender holds a fund it may not be allowed to own, on a day its issuer is closed.

[One small contract](../contracts/repo/src/lib.rs) covers both. The borrower leaves the shares in its own repo account and says what it wants for them. Any lender signs those exact terms, and the cash goes straight to the borrower. Both can sign for another term, as often as they like, and nothing moves. If the borrower repays, the shares go back. If it does not, the lender calls `settle`: the shares go to the vault, the lender gets its dollars and the borrower the rest, in one transaction. **The issuer approves the account of a client it already knows, and never the lender.**

| On the repo account [`CCT333…JTL7`](https://stellar.expert/explorer/testnet/contract/CCT333VDGIJPYOFM7TTGWHOOG5JE2UWRXDLGRWTNBEFUD46IROQHJTL7) | Transaction |
|:--|:--|
| 1,000 tTBILL offered for 1,021.65 tUSDC, 98% of their price, for an hour at 3.98% a year | [`a80a007d…`](https://stellar.expert/explorer/testnet/tx/a80a007d5b4b2df0a792a3e3b074a4305b34e83ff4ad946dc36d64bf6aa39cce) |
| A lender who may not hold tTBILL takes it | [`831a5717…`](https://stellar.expert/explorer/testnet/tx/831a57175773a0ce8645b5e3234b04fd9fe3803c99cd642899fde1ce5e54a47e) |
| Rolled three times, signed by both | [`017f241d…`](https://stellar.expert/explorer/testnet/tx/017f241d55f6846666ab50a48c841542d090f73641c937ea3a08faf0d7d1cdb0) [`ed96f961…`](https://stellar.expert/explorer/testnet/tx/ed96f9618411e8a4266dad752492e94fa88b72b3b57e98627ded890c243d5878) [`eefe6837…`](https://stellar.expert/explorer/testnet/tx/eefe68375c32dea854804cf6b6fcc6c3c9ff6adf5405a7d7c32a26df69e29685) |
| Repaid: 1,021.6688249 tUSDC to the lender, 1,000 tTBILL back | [`73faa801…`](https://stellar.expert/explorer/testnet/tx/73faa801a84d013e265df1bd396213fd75924d98a95543e785734914f8d99a00) |
| The same deal again, for a minute | [`691fa358…`](https://stellar.expert/explorer/testnet/tx/691fa358ec2b89e308aaf48d46bcabb0c31394898252fc7a2c6ec0b7e83aee2d) [`59f9d0ba…`](https://stellar.expert/explorer/testnet/tx/59f9d0ba969ace6571b57dee6aeca7c2f62a05d80c1cea358805cf69655363f8) |
| **Nobody repays, and the lender is paid:** 1,021.6547063 tUSDC, with 18.2474947 left over for the borrower | [`a6683de3…`](https://stellar.expert/explorer/testnet/tx/a6683de370b43986724500b03f8bac452ff15af2dcf005d4470e767fb142556e) |
| A desk takes the tTBILL off the vault | [`ff197016…`](https://stellar.expert/explorer/testnet/tx/ff197016f66bfb4886320807362b645d0492203ec81659ba27b266f0d907a0f3) |

[The tests](../contracts/repo/src/test.rs) roll it 48 times over a weekend, freeze each side in turn, claw the shares back in the middle of a deal, and sell in slices when the vault is short. The same bytes run on [all twenty funds](../README.md#twenty-funds-one-vault), in the copy of mainnet, with the borrower frozen by the issuer on the day it should have paid.

**What the lender still risks.** A clawback takes shares from under the deal: the lender gets what is left, and the rest stays written as a debt. There is no margin call, so the haircut has to cover the price until the deal is due. The issuer can freeze the account, and the vault can be short of cash or have no safe price; then the lender waits, or sells in parts. And the law sees a repo as a sale and a repurchase, under a master agreement. This contract is the settlement, not the paper.

## On mainnet's own ledger

A test asset proves the idea; it does not prove that the vault gets along with the tokens and oracles that exist. So [`tests/mainnet.rs`](../contracts/clearexit_vault/tests/mainnet.rs) takes **the bytes Testnet runs**, checks their hash, and runs them on ledger entries copied from
Stellar mainnet: Circle's USDC and [twenty tokenized funds](../README.md#twenty-funds-one-vault), with the flags their issuers set, and the oracle contracts of RedStone, Reflector and XOXNO with their data. All twenty redeem, and all twenty back a repo. With USTRY and BENJI it goes further:

| On mainnet ledger 66,275,210 | Result |
|:--|:--|
| USTRY priced by two operators unrelated to us and to each other | Reflector $1.0838243, RedStone $1.0853120; the guard accepts them, with 8 and 14 decimals |
| 100 USTRY redeemed, then bought back by a desk | 108.1856679 USDC to the holder; the desk pays the price minus half of the fee |
| Etherfuse's account claws back 400 of 1,000 USTRY and freezes the vault | loss booked, quarantine, and the LP leaves with all the cash and a claim on the 600 left |
| Both oracles go silent for two days | redemptions stop, the LP leaves whole |
| **A loan in Etherfuse's own lending pool on Blend goes bad:** 9,120 USDC against USTRY | the liquidator contract Testnet runs repays half of it, sells 4,370.1227124 USTRY to the vault and returns 166.5037977 USDC of profit |
| BENJI, which admits nobody by default | the vault needs Franklin Templeton's approval; the LP never does |

It runs offline, and `cargo test -p clearexit-vault --test mainnet -- --nocapture` prints these prices and amounts. `node tools/fork_mainnet.mjs` copies the ledger of this minute instead, and the heartbeat repeats the tests on a fresh copy. The tests send nothing to mainnet: in the copy, they sign for the issuers. None of these companies takes part in this project.
That [lending pool](https://stellar.expert/explorer/public/contract/CDMAVJPFXPADND3YRL4BSM3AKZWCTFMX27GLLXCML3PD62HEQS5FPVAI) is real and takes USTRY at 90% of its value, but its admin has frozen it. In the copy the test opens it, adds a lender and lets the last prices count for a day, because nobody publishes in a copy; the pool's code, reserves, interest and oracle contract are mainnet's.
No standard SEP-40 feed publishes BENJI, so there the price is ours, a flat $1.00.

## The Sunday somebody moved the price

On Sunday, 22 February 2026, at 00:10 UTC, somebody [paid $5.35 for 0.05 USTRY](https://stellar.expert/explorer/public/op/263454423513071617) on the Stellar exchange, a hundred times its price. Almost nobody else was trading, so that trade was the market, and Reflector reported it. Fourteen minutes later somebody had borrowed
[1,000,196 USDC](https://stellar.expert/explorer/public/tx/ae721cacee382bdecac8d2c47286ecd42cb4711f658bb2aec7cba60dc64a31ff) and [61 million XLM](https://stellar.expert/explorer/public/tx/3e81a3f7b6e17cc22d0a1f33e9dcf90e5664b125b9e61f108b8d2f082f2d4657) against USTRY from a lending pool, YieldBlox, that took the number as it came. Its contracts had no bug ([post-mortem](https://x.com/script3official/status/2029289721114051073)).

This is the asset we want to redeem, on the day we want to redeem it. So [a test](../contracts/clearexit_vault/tests/mainnet.rs) writes [the price Reflector published that night](https://github.com/DK27ss/YieldBlox-10M-PoC), $106.737283, into Reflector's own storage in the mainnet copy, and lets its own code serve it to our deployed bytes:

| The vault prices USTRY with | What the attacker gets |
|:--|:--|
| RedStone and Reflector | nothing: they disagree, `OracleDeviationExceeded` |
| Reflector alone, as that pool did | nothing: `PriceMovedTooFast`, the daily limit that no role can lift |

To see what the guard is worth, the test first gives the same vault a guard that believes the number: it pays **8,943.52 USDC for 84 USTRY worth about $91**, almost all the cash that its 10% reserve lets go. With ours, the same redemption is refused, and so is the same trick downwards, to buy the vault's USTRY for a cent on the dollar. When the market comes back, so do redemptions, and nobody has to be asked.

## Three robots, no keys

Everything a vault needs from the outside is open to anyone, so the robots have no key and no role. They run on GitHub Actions with a throwaway account, and the page shows their last run.

- **[Watchman](../tools/watch.mjs)**, scheduled every half hour. It books a clawback the vault has not noticed, moves the anchor of the daily price limit so that idle days do not widen it, trips the breaker if the feeds disagree, and warns a week before a NAV statement ends. It writes only when there is something to do. It works for any ClearExit vault: `node tools/watch.mjs <vault id>`.
  We drilled it: an issuer [took 200 tokens](https://stellar.expert/explorer/testnet/tx/f4717749fc805fd237b1ad6071443e1bc803bef52b05c3df97ae00512f61a736) out of a vault and told nobody. The watchman [found it](https://github.com/AndriyAmaro/clearexit/actions/runs/52412762656) and [booked the loss](https://stellar.expert/explorer/testnet/tx/407544e78de9c5e625f62c277bc99455a31113c473c392d0a009c1acae717ec3) with an account it had just made.
- **[Heartbeat](../tools/heartbeat.mjs)**, scheduled twice a day. It plays all five roles of the page for real, then pays for 180 days of storage, the most the network sells, for every contract. If the robots stop, nothing disappears for months.
- **[Liquidator](../tools/liquidate.mjs)**, scheduled once a day. Testnet has no strangers whose loans go bad, so it borrows from [our Blend market](#a-loan-that-goes-bad) itself, as much as Blend allows, and lets the interest do the rest. From there it does what any liquidator would: opens the auction, waits until it pays, and repays, sells and collects in one transaction. In its first run, in real time, the loan [went bad](https://stellar.expert/explorer/testnet/tx/8a47daa619e2a633b745a0c541358b1661e6fdf9957ee825053953aa0d9f187c) in 21 minutes and [was liquidated](https://stellar.expert/explorer/testnet/tx/8eb2822f2029a2a56bdb9ce2afc7c89cc543e0461e3baa057f17f8a767edf769) 193 ledgers later, with 62.2887398 tUSDC of profit for an account it had just made.

GitHub starts scheduled runs when it can, sometimes hours late, so do not take our word for how often they ran: the [list](https://github.com/AndriyAmaro/clearexit/actions/workflows/watch.yml) says which were scheduled and which we started by hand. A vault does not depend on them: every transaction books a clawback first, and the guard refuses a bad price with or without a breaker.

## Twelve bugs we found in ourselves

Our first version was live, with every test and every public check green. A review, then running the page against the real network, then trying the vault on real funds, then asking what a thief would do with our keys found twelve defects. Each one now has a test:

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
| Every token was assumed to have 7 decimals | a vault for SAFO would pay 1% of its price, and one for JQQQ would give its cash away. None was ever deployed |
| The daily limit let a price go up and down inside it all day | with two stolen feed keys, a thief could take $111,764 of a million in four minutes. It was on Testnet until 30 December |
