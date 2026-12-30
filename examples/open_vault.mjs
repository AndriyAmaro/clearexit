// Open a ClearExit vault for your own token, on Testnet. The vault and the guard are already on the
// ledger, so there is nothing to compile and no Rust to install: edit VAULT, run it, and the
// contracts are yours. What each number means: docs/ADOPT.md
//
//   npm ci --prefix web && node examples/open_vault.mjs
import { readFileSync } from 'node:fs';
import { addr, fund, newKeys, other, read, sdk, submit, u32, u64, vec } from '../scripts/ledger.mjs';

const { Address, Asset, Networks, Operation, scValToNative, xdr } = sdk;
const testnet = JSON.parse(readFileSync(new URL('../deployment/testnet.json', import.meta.url)));

const VAULT = {
  token: 'native', //                              what holders redeem: a contract C..., or CODE:G... of a classic asset
  cash: testnet.contracts.tUSDC.contract_id, //    what they are paid in. It must have 7 decimals, like USDC
  feeds: [testnet.external.reflector_feed], //     every SEP-40 oracle that prices the token, each from another operator
  pricedAs: 'XLM', //                              the symbol the oracles know it by. Leave it out if they use the token's contract
  quorum: 1, //                                    how many of them have to answer. With real money: 2 or more
  maxPriceAge: 3_600, //                           seconds
  maxSpread: 2, //                                 % between the highest and the lowest price
  maxDailyMove: 20, //                             % the price may move in a day. Nobody can lift it later
  fee: 0.25, //                                    % to start from. It then learns, between half of this and four times this
  quarantineAfter: 5, //                           % of the tokens clawed back, and redemptions stop for a review
  cashReserve: 10, //                              % of the pool that redemptions leave for liquidity providers
  notice: 86_400, //                               seconds between announcing new fees or limits and applying them
};

const token = /^C[A-Z2-7]{55}$/.test(VAULT.token)
  ? VAULT.token
  : (VAULT.token === 'native' ? Asset.native() : new Asset(...VAULT.token.split(':'))).contractId(Networks.TESTNET);
const asset = VAULT.pricedAs ? other(VAULT.pricedAs) : vec([xdr.ScVal.scvSymbol('Stellar'), addr(token)]);
const percent = (value) => u32(Math.round(value * 100));

console.log(`${await read(token, 'symbol')}, ${await read(token, 'decimals')} decimals, ${token}`);
for (const feed of VAULT.feeds) {
  const last = await read(feed, 'lastprice', [asset]);
  if (!last) throw new Error(`${feed} has no price for it. Does it know it by another name (pricedAs)?`);
  const minutes = Math.round((Date.now() / 1000 - Number(last.timestamp)) / 60);
  console.log(`  ${feed}: $${Number(last.price) / 10 ** (await read(feed, 'decimals'))}, ${minutes} minutes old`);
}

const { admin } = newKeys('vault', ['admin']); // its key is saved in ~/.clearexit-keys. Yours should be a multisig account
await fund(admin);
const deploy = async (name, ...constructorArgs) => {
  const { value } = await submit(`deploy ${name}`, admin, Operation.createCustomContract({
    address: Address.fromString(admin.publicKey()),
    wasmHash: Buffer.from(testnet.contracts[name].wasm_hash, 'hex'),
    constructorArgs,
  }));
  return scValToNative(value);
};
// The guard takes its first price here, so this fails if the oracles are silent or do not agree.
const guard = await deploy('oracle_guard', addr(admin.publicKey()), asset, vec(VAULT.feeds.map(addr)), u32(VAULT.quorum),
  u64(VAULT.maxPriceAge), percent(VAULT.maxSpread), percent(VAULT.maxDailyMove));
const vault = await deploy('clearexit_vault', addr(admin.publicKey()), addr(token), addr(VAULT.cash), addr(guard),
  percent(VAULT.fee), percent(VAULT.quarantineAfter), percent(VAULT.cashReserve), u64(VAULT.notice));

const { all_hold } = await read(vault, 'check_invariants');
if (!all_hold) throw new Error('an invariant is broken');
console.log(`
Your vault  ${vault}
Its guard   ${guard}
Admin       ${admin.publicKey()}

What is left:
  1. If your token asks for approval, approve the vault as you would approve any holder.
  2. Somebody calls deposit_usdc, and holders can redeem.
  3. node tools/watch.mjs ${vault}   looks after it. No key needed`);
