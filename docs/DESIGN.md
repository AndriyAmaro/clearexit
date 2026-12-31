# Design

How the vault decides, and why. The [README](../README.md) has the short version of each part.

## A fee that learns

An instant-exit vault has a weak hour: the cash is gone, and someone has to bring more on a Sunday. What that is worth changes with rates, with the token and with the week, and the only people who know the number are the desks. An admin with a fixed fee is guessing.

ClearExit does not guess. **Half of every fee waits in a pot for whoever restocks the vault**, and the fee moves by itself:

- while the pool holds more tokens than cash, the fee climbs, up to double in a day;
- while it holds more cash than tokens, it falls at the same pace; a thousand small trades move it no faster than one;
- it stays between half and four times the fee the vault was deployed with (here 0.125% to 1%), and never above 5%.

So a desk that finds the reward too small only has to wait, and its waiting is what raises it. A desk that comes brings it down again. No vote, no keeper, no oracle for the price of liquidity.

A simulated month: holders redeem 4% of the pool every 4 hours. The desk comes for 0.20% until day 15 and for 0.50% after it, and nobody tells the vault either number. A desk gets half of the fee, so 0.40% is a perfect guess for the first half.

| Same contract, same holders, same desk | Redemptions refused | Holders paid, on average |
|:--|--:|--:|
| Fixed at 0.30%, a little low | 155 of 180 | 0.30% |
| Fixed at 0.40%, a perfect guess until day 15 | 65 of 180 | 0.40% |
| Fixed at 1.00%, to be safe | 0 of 180 | 1.00% |
| **The fee that learns** | **6 of 180** | **0.68%** |

<p align="center"><img src="fee.png" width="860" alt="The fee card of the page. Live: the fee now, what a desk earns, what is waiting for desks. Beside it, thirty simulated days: with a fee fixed at 0.40% the pool stays full until the desk wants more on day 15, and is empty for good by day 20; with the fee that learns the cash runs out twice for a few hours and returns to about half of the pool."></p>

This is a [test of the contract](../contracts/clearexit_vault/src/learning.rs), and the [chart on the page](https://andriyamaro.github.io/clearexit/) is drawn from the file that test checks. It is a model with one desk and steady holders, not a forecast.

**What keeps it honest.** The reward comes only out of fees already paid, so liquidity providers always get the full price for the tokens. Redeeming and restocking at once loses at least half of the fee. Someone who redeems, waits for the fee to climb and then restocks is a desk like any other: it can win what is in the pot, if no other desk comes first, and nothing more ([tested](../contracts/clearexit_vault/src/learning.rs)). If USDC is ever clawed back, the pot takes the loss first. The auditor works out the fee of every recorded trade again from the rule alone.

**What an LP earns, and when it is worth it.** Half of every fee, plus the fund's own yield on whatever tokens are in the pool. Cash earns nothing while it waits. With half of the pool in cash and a fund that yields 4.2%, an LP does better, on paper, than by holding the fund itself once the pool redeems 1.4 times its size in a month at a fee of 0.25%, or half of its size at 0.68%, the average of the simulated month. For scale: USTRY's market against USDC on Stellar's exchange traded [$244,006 in the 92 days to 28 December 2026](https://horizon.stellar.org/trade_aggregations?base_asset_type=credit_alphanum12&base_asset_code=USTRY&base_asset_issuer=GCRYUGD5NVARGXT56XEZI5CIFCQETYHAPQQTHO2O3IQZTHDH4LATMYWC&counter_asset_type=credit_alphanum4&counter_asset_code=USDC&counter_asset_issuer=GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN&resolution=86400000&start_time=1790553600000&end_time=1798502400000&limit=200). If all of that came through one vault at 0.25%, it would carry a pool of about $58,000. So today's trading does not pay for a large vault. What would is the demand the exchange cannot serve: [large exits](../README.md#the-problem), and [loans that go bad](EVIDENCE.md#a-loan-that-goes-bad).

The idea of a rate that drifts until the market agrees is proven in lending: Morpho's [AdaptiveCurveIRM](https://docs.morpho.org/learn/concepts/irm/) does it for interest. We use it for the price of an exit, and to pay the desk.

## A price for Sunday

A fund strikes its NAV on business days. A feed that repeats Friday's number looks stale by Sunday; a feed that stamps it as new is lying. `attest_nav` publishes the NAV with its yield and an **expiry**: the
price accrues by the second and stops being valid on time. Superstate's oracle for USTB [works on the same idea](https://docs.superstate.com/investors/tokenized-funds/nav-income-and-yield.md) on Ethereum. The
[guard](../contracts/oracle_guard/src/lib.rs) then reads every SEP-40 feed, puts 7, 8 and 14 decimals on one scale, drops the stale and the broken, and gives a median only with a quorum in agreement. Anyone can trip its breaker when feeds
disagree; only a healthy set of feeds lets the admin reset it.

A quorum does not help when every operator is wrong, or bought. So the price may also be at most 0.5% away from its last anchor, and **no role can lift that**: not the feeds, not the admin, not all of them together. The anchor moves to the current price once a day,
when the vault is used. So the most that fits in 24 hours of use is two steps, one on each side of that moment, about 1%; days without use add 0.5% each, which is why the [watchman](EVIDENCE.md#three-robots-no-keys) is there to use it on quiet days. If a fund really does lose more, redemptions stop until the days catch up, and LPs can leave meanwhile.

## If somebody steals the keys

Most of the money stolen in crypto no longer leaves through a bug in a contract. TRM Labs puts [about 15% of the incidents of the first half of 2026, and about 76% of the money](https://trmlabs.com/resources/blog/h1-2026-crypto-hacks-reach-record-high-as-losses-fall-below-usd-1-billion), on infrastructure and operations: credentials, signing keys, the systems around them. So we handed our own keys to a thief, in [tests](../contracts/clearexit_vault/src/stolen_keys.rs) with Testnet's price limit and a vault of $1 million, and counted what was missing afterwards.

| The thief has | What it gets |
|:--|:--|
| The admin's key | no money: no function moves funds, upgrades the code, or changes the oracle or the price limit. It can stop redemptions, and LPs still leave |
| Two of the three feeds, and pushes the price up and down inside the limit | a loss. It sells at +0.5%, buys back at -0.5%, 50 times, and ends with less than it had |
| Every feed, and nobody notices | one step of 0.5% a day, in public: $3,352 of the million after a day and $29,754 after a week, if no LP leaves in all that time and the issuer has approved the thief to hold the fund |

The second row was a hole until 30 December. A daily limit says how far a price may go, not how often, and the same 50 laps took $111,764 from the version before this one, in about four minutes. Now the guard also reports the price the day started with, and the vault **buys at the lower of the two and sells at the higher**. Pushing the price only moves it against whoever pushes. We did it on Testnet too, with all three feeds: [1,000 tTBILL sold on a price 0.4% too high](https://stellar.expert/explorer/testnet/tx/761cfb11680b206905982172d586636ce981202962ef0fabb2e24befc69772e8) and [bought back on one 0.4% too low](https://stellar.expert/explorer/testnet/tx/da7de37a1b3ec5a7ebc1632a6fa9baeb7cf394d04bbac49342379b9cb7e11b50) lost 1.3022088 tUSDC.

**What it costs an honest holder:** a price up to a day old, about one cent on $100 of a fund that yields 4.2%.

## When something breaks

| Failure | What the vault does |
|:--|:--|
| One feed is wrong, stale, or its contract is broken | the other two carry the quorum; a wrong price more than 2% away stops redemptions |
| One thin trade moves the market a feed reads | refused by the other feeds, or by the daily limit if there are none: [the February attack, replayed](EVIDENCE.md#the-sunday-somebody-moved-the-price) |
| Every feed is wrong in the same way | a move of more than 0.5% from the day's anchor is refused, whoever signs it; inside the limit, [going up and down pays nothing](#if-somebody-steals-the-keys) |
| No safe price at all | the quote answers "not executable", redemptions fail with `OracleUnavailable`, withdrawals keep working |
| Issuer claws tokens back | anyone books it with `reconcile_clawback`, and so does the next transaction; above 5% of the inventory, redemptions stop until the admin reviews |
| Many small clawbacks | they add up until the review, so slicing does not get under the limit |
| Issuer freezes the vault or refuses an LP | cash leaves, tokens wait as a claim |
| A run on the vault | the fee climbs and the reward for bringing cash with it; redemptions stop at a 10% cash reserve; LP withdrawals do not have a floor |
| The admin turns hostile | it can pause redemptions and, after a 24-hour delay, change the base fee within a 5% cap and the cash reserve up to 50%, which stops redemptions sooner; it can lift a quarantine at once. It has no function that moves funds or stops a withdrawal |
| The USDC issuer freezes the vault | nobody can be paid in cash until it is lifted; no shares are burned, so nothing is lost by trying |
| A loan backed by the fund goes bad | anyone with cash [liquidates it](EVIDENCE.md#a-loan-that-goes-bad) through the vault, without holding the fund. If the vault is dry or has no safe price, the liquidation is undone and the liquidator keeps its cash |
| A repo falls due and nobody repays | the lender has [the shares sold](EVIDENCE.md#a-repo-that-nobody-repays) to the vault and is paid first, without holding the fund. A side that cannot receive its dollars does not stop the other: they wait in its name |
| Someone donates tokens to bend the share price | shares follow the booked amounts, not the balance |

Operators have a [runbook](INCIDENT.md); the full threat model is in [SECURITY.md](../SECURITY.md).
