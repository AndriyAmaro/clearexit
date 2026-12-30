// How much of Stellar's tokenized Treasuries could be sold right now, as one line of JSON. Reads
// mainnet only: no key, no account. A robot runs it every hour and keeps the lines in the branch
// exit-data, where anybody can use them.
//
//   node tools/exit_log.mjs          (Node 22.18+, after npm ci in web/)
import { exitDepth, sell } from '../web/src/lib/depth.ts';

const funds = await exitDepth();
const sum = (key) => Math.round(funds.reduce((total, fund) => total + fund[key], 0));
console.log(JSON.stringify({
  at: new Date().toISOString(),
  value: sum('value'),
  // At 95 cents on the dollar or better.
  sellable: sum('sellable'),
  funds: Object.fromEntries(funds.map(({ code, value, sellable, book }) => [code, {
    value: Math.round(value),
    sellable: Math.round(sellable),
    paid_for_100k: Math.round(sell(book, 100_000)),
  }])),
}));
