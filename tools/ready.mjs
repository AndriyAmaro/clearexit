// What would a tokenized fund need to have an exit on a Sunday, and how much of it could be sold today
// without one? Asks Stellar mainnet. Reads only: no
// key, no account. For any token, tried here or not.
//
//   npm ci --prefix web                       once. Node 22.18+
//   node tools/ready.mjs SAFO                 one of the twenty funds of contracts/clearexit_vault/tests
//   node tools/ready.mjs C...                 any token contract
//   node tools/ready.mjs CODE:G...            any classic asset
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { buyers, room } from '../web/src/lib/depth.ts';
import { missing, read } from '../web/src/lib/funds.ts';

const { Address, Asset, Networks, xdr } = createRequire(import.meta.url)('../web/node_modules/@stellar/stellar-sdk');
const { funds } = JSON.parse(readFileSync(new URL('../contracts/clearexit_vault/tests/funds.json', import.meta.url)));
const FEEDS = {
  RedStone: 'CBMGLKUQZVSAIL5CPDDAWSUY7MAKXISHMOZEVLMBUWBMFGHRJSR4WYRF',
  Reflector: 'CALI2BYU2JE6WVRUFYTS6MSBNEHGJ35P4AVCZYF3B6QOE3QKOB2PLE6M',
  XOXNO: 'CDA3XS2HETVCW5GSRN3FH4X3YJ45IA6DNVSZTEOYDFGOCXQK4ZJG22JM',
};

const asked = process.argv[2];
if (!asked) {
  console.log(`usage: node tools/ready.mjs <${funds.map((fund) => fund.code).join(' | ')} | C... | CODE:G...>`);
  process.exit(1);
}
const classic = asked.match(/^(\w{1,12}):(G[A-Z2-7]{55})$/);
const contract = funds.find((fund) => fund.code === asked)?.contract
  ?? (classic ? new Asset(classic[1], classic[2]).contractId(Networks.PUBLIC) : asked);
if (!/^C[A-Z2-7]{55}$/.test(contract)) {
  console.error(`${asked} is not a tested fund, a contract or CODE:ISSUER`);
  process.exit(1);
}
const tried = funds.find((fund) => fund.contract === contract);

const name = await read(contract, 'name');
const symbol = await read(contract, 'symbol');
const decimals = await read(contract, 'decimals');
console.log(`${symbol}${name.startsWith(`${symbol}:`) ? '' : `, ${name}`}\n  ${contract}, ${decimals} decimals`);

const listed = name.match(/^(\w{1,12}):(G[A-Z2-7]{55})$/); // a classic asset's contract is named CODE:ISSUER

/** Whether a new holder needs the issuer's yes: from our test, or from the flags of a classic asset. */
async function asksApproval() {
  if (tried) return tried.asks_approval;
  if (!listed) return undefined;
  const res = await fetch(`https://horizon.stellar.org/accounts/${listed[2]}`);
  if (!res.ok) throw new Error(`Horizon answered ${res.status}`);
  return (await res.json()).flags.auth_required;
}

const asset = xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Stellar'), new Address(contract).toScVal()]);
const prices = [];
for (const [operator, feed] of Object.entries(FEEDS)) {
  const last = await read(feed, 'lastprice', asset).catch((err) => {
    if (!err.message.endsWith('did not answer')) throw err; // the network's fault, not the feed's answer
    return null; // some feeds fail on a token they do not know
  });
  if (!last) {
    console.log(`  ${operator.padEnd(9)} no price`);
    continue;
  }
  const price = Number(last.price) / 10 ** (await read(feed, 'decimals'));
  const hours = (Date.now() / 1000 - Number(last.timestamp)) / 3600;
  if (hours <= 24) prices.push(price);
  console.log(`  ${operator.padEnd(9)} $${price.toFixed(6)}, ${hours.toFixed(1)} hours old${hours > 24 ? ', too old for the guard' : ''}`);
}

const sellable = room(await buyers(contract, decimals, listed && { code: listed[1], issuer: listed[2] }), 0.05);
console.log(
  sellable
    ? `\nA lender could sell $${Math.round(sellable).toLocaleString('en-US')} of it now, at 95 cents on the dollar or better.`
    : '\nNobody on Stellar\'s exchanges buys it now: a lender who seized it could not sell it for USDC there.',
);

if (decimals > 18) console.log("\nThe vault's code does not take it: more than 18 decimals.");
else if (tried) console.log("\nThe vault's code takes it: it went through every step, on a copy of mainnet's ledger.");
else console.log("\nNot tried yet. contracts/clearexit_vault/tests/mainnet.rs has twenty examples to copy.");
console.log(`Before a vault with real money, it still needs:\n${missing(prices, await asksApproval()).map((line) => `  - ${line}`).join('\n')}`);
