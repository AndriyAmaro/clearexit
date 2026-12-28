# Security

ClearExit runs on Testnet and has not been audited. This page says what it defends against, what it trusts, and what it does not solve.
The steps an operator takes during an incident are in [docs/INCIDENT.md](docs/INCIDENT.md).

## What must always hold

`check_invariants()` answers these at any ledger, the randomized tests check them after every step, and `tools/check.py` checks them on Testnet:

1. The vault holds at least the USDC in its books.
2. The vault holds at least the RWA in its books, pool and claims together.
3. No book is negative.
4. No clawback is waiting to be booked.
5. No value is left in the books without an LP to own it.

The first version checked 1 to 4, passed, and lost LPs' tokens anyway. The fifth is what that taught us.

## Threats

| Threat | Defense |
|:--|:--|
| One price feed is manipulated | median of the fresh feeds, at least two of three, all within 2% of each other. One honest fresh feed is enough to stop a price that two others agree on |
| A feed is stale, dated in the future, or its contract crashes | it is left out; without a quorum there is no price and no redemption |
| The same feed is registered twice to form a quorum | rejected at setup, by address; that each feed has a different operator is for the admin to ensure |
| Feeds disagree for a moment, then "recover" | anyone can latch the breaker with `evaluate_and_trip`; the admin can reset it only while the feeds are healthy |
| The issuer claws tokens back | `reconcile_clawback` books the loss, split between the pool and the claims; anyone can call it, and every state change does it first |
| Clawbacks sliced to stay under the quarantine limit | losses add up until the admin clears the quarantine, measured against what the vault held |
| The issuer freezes the vault, or refuses an LP | `withdraw_pro_rata` pays the cash and turns the tokens into a claim |
| An LP leaves early to push a loss on the others | it takes its share of both assets, and its claim still shares later clawbacks |
| Share price bent by a donation | shares follow the booked amounts; a donated token changes nothing |
| New money diluted by a wiped-out pool | deposits are refused while old shares exist over an empty pool |
| Price moves between signing and execution | the holder signs a minimum, a desk signs a maximum; the vault pays or takes the real price inside that limit |
| A hostile or stolen admin key | it can pause entries, and change fees within hard caps after a public delay of one day. It has no function that moves funds, blocks a withdrawal, changes the tokens or the oracle, or upgrades the code |

## What the vault trusts

- **The USDC issuer.** Circle can freeze USDC like any issuer. If it froze the vault's USDC, nobody could be paid in cash until it was lifted. Claims do not help there.
- **The issuer's say over its own token.** A clawback is a real loss for LPs. ClearExit makes it visible and fair; it does not undo it.
- **The feeds' operators, up to the guard's limits.** A credit event that no feed reports yet lets holders exit at the old NAV, at the LPs' cost. The quarantine, the breaker and the 10% reserve limit that; they do not remove it.
- **The admin to be prompt.** Clearing a quarantine and resetting the breaker need its signature. Meanwhile holders wait, LPs do not.

## Known limits

- `initialize` is a separate transaction after the deployment, so someone could initialize a fresh contract first. The deployment script would stop at that step, and the auditor verifies the admin and the wiring of what is live.
- In this deployment one key is the admin of everything and we operate the three tTBILL feeds. On mainnet the admin should be a Stellar multisig account and the feeds should belong to different companies.
- The code cannot be upgraded. A fix means a new vault, and LPs move by withdrawing.
- The test token has an open allowlist and a faucet, so that anyone can try the page. Those two functions do not belong in a real token.

## Supply chain

CI builds the WASM on every push and proves that Testnet runs those exact bytes. It also scans for secrets and runs `cargo audit` and `npm audit`; the findings we accept, and why, are in
[tools/SECURITY_EXCEPTIONS.md](tools/SECURITY_EXCEPTIONS.md). The deployment keys live outside the repository, and the heartbeat needs none.

## Report a vulnerability

Open a [GitHub security advisory](https://github.com/AndriyAmaro/clearexit/security/advisories/new).
