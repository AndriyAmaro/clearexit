# How much of Stellar's tokenized Treasuries could be sold, hour by hour

`exit.jsonl` has one line of JSON per measurement, in dollars, for BENJI, USDY and USTRY on Stellar mainnet:

- `value`: everything issued, at the best bid, or $1 a token when nobody bids
- `sellable`: what could be sold at that minute at 95 cents on the dollar or better, against every USDC order on the network's own exchange and Aquarius's USDC pools
- `funds.*.paid_for_100k`: what $100,000 of that fund would have brought

A [robot](https://github.com/AndriyAmaro/clearexit/actions/workflows/exit.yml) adds a line every hour with [this script](https://github.com/AndriyAmaro/clearexit/blob/main/tools/exit_log.mjs). A reading that fails leaves a gap. Routes through a third token and private desks are not counted. MIT license, like the rest of [ClearExit](https://github.com/AndriyAmaro/clearexit).
