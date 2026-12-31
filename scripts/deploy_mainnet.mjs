// ClearExit on Stellar mainnet: the bytes Testnet runs, with Circle's USDC and Etherfuse's USTRY,
// priced by RedStone and Reflector. Small amounts of your own money, and unaudited code.
//
//   node scripts/deploy_mainnet.mjs G...            shows the plan and what it costs. Sends nothing
//   node scripts/deploy_mainnet.mjs --send          does it, signing with CLEAREXIT_SECRET
//   node scripts/deploy_mainnet.mjs --withdraw      takes the liquidity back out of the vault
//   node scripts/deploy_mainnet.mjs --withdraw 20   takes 20% of it
//   add --testnet to any of them to rehearse with test assets
//
// Use an account made for this, with little in it. Each step is recorded as soon as it is on the
// ledger, so running it again after a failure goes on from there and pays for nothing twice.
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { patient } from '../web/src/lib/patient.ts';

const root = new URL('..', import.meta.url).pathname;
const { Account, Address, Asset, Contract, Keypair, Networks, Operation, TransactionBuilder, nativeToScVal, rpc, scValToNative, xdr } =
  createRequire(import.meta.url)(`${root}web/node_modules/@stellar/stellar-sdk`);

const args = process.argv.slice(2);
const rehearsal = args.includes('--testnet');
const tested = JSON.parse(readFileSync(`${root}deployment/testnet.json`));
const testId = (name) => tested.contracts[name].contract_id;
const testnet = patient(new rpc.Server('https://soroban-testnet.stellar.org'));

const NET = rehearsal
  ? {
      name: 'testnet',
      passphrase: Networks.TESTNET,
      server: testnet,
      horizon: 'https://horizon-testnet.stellar.org',
      usdc: testId('tUSDC'),
      rwa: tested.external.native_xlm_sac, // like USTRY, it needs no approval from an issuer
      feeds: [tested.external.reflector_feed],
      priced: ['Other', 'XLM'],
    }
  : {
      name: 'mainnet',
      passphrase: Networks.PUBLIC,
      server: patient(new rpc.Server('https://mainnet.sorobanrpc.com')),
      horizon: 'https://horizon.stellar.org',
      // The issuers named in the stellar.toml of circle.com and etherfuse.com.
      cash: new Asset('USDC', 'GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN'),
      fund: new Asset('USTRY', 'GCRYUGD5NVARGXT56XEZI5CIFCQETYHAPQQTHO2O3IQZTHDH4LATMYWC'),
      feeds: [
        'CBMGLKUQZVSAIL5CPDDAWSUY7MAKXISHMOZEVLMBUWBMFGHRJSR4WYRF', // RedStone
        'CALI2BYU2JE6WVRUFYTS6MSBNEHGJ35P4AVCZYF3B6QOE3QKOB2PLE6M', // Reflector, Stellar DEX prices
      ],
    };
if (!rehearsal) {
  NET.usdc = NET.cash.contractId(NET.passphrase);
  NET.rwa = NET.fund.contractId(NET.passphrase);
  NET.priced = ['Stellar', NET.rwa];
}

const ONE = 10_000_000n;
const DEPOSIT = 5n * ONE; // USDC
const REDEEM = 2n * ONE; // fund shares
const RESTOCK = 1n * ONE;
const SPARE_XLM = 6; // reserves, rent and network fees of everything but the two uploads
const BID = '100000'; // 0.01 XLM

const OUT = process.env.OUT || `${root}deployment/${rehearsal ? 'rehearsal' : 'mainnet'}.json`;
const record = existsSync(OUT)
  ? JSON.parse(readFileSync(OUT))
  : { network: NET.name, network_passphrase: NET.passphrase, horizon_url: NET.horizon, contracts: {}, transactions: [] };
const save = () => writeFileSync(OUT, JSON.stringify(record, null, 2) + '\n');
const finished = (label) => record.transactions.find((t) => t.label === label);

const addr = (a) => nativeToScVal(a, { type: 'address' });
const i128 = (v) => nativeToScVal(BigInt(v), { type: 'i128' });
const u32 = (v) => nativeToScVal(v, { type: 'u32' });
const u64 = (v) => nativeToScVal(BigInt(v), { type: 'u64' });
const pricedAsset = xdr.ScVal.scvVec([
  xdr.ScVal.scvSymbol(NET.priced[0]),
  NET.priced[0] === 'Other' ? xdr.ScVal.scvSymbol(NET.priced[1]) : addr(NET.priced[1]),
]);
const fmt = (v) => (Number(v) / 1e7).toLocaleString('en-US', { maximumFractionDigits: 7 });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function draft(source, operations) {
  const builder = new TransactionBuilder(source, { fee: BID, networkPassphrase: NET.passphrase });
  for (const operation of operations) builder.addOperation(operation);
  return builder.setTimeout(180).build();
}

async function simulate(...operations) {
  const sim = await NET.server.simulateTransaction(draft(new Account(owner, '0'), operations));
  if (rpc.Api.isSimulationError(sim)) throw new Error(sim.error);
  return sim;
}
const read = async (id, method, ...a) => scValToNative((await simulate(new Contract(id).call(method, ...a))).result.retval);

async function send(label, operations, note) {
  const before = finished(label);
  if (before) return console.log(`  ${label.padEnd(16)} already done, ${before.hash}`);
  const built = draft(await NET.server.getAccount(owner), operations);
  const isCall = operations[0].body().switch().name === 'invokeHostFunction';
  const tx = isCall ? await NET.server.prepareTransaction(built) : built;
  tx.sign(signer);
  let sent = await NET.server.sendTransaction(tx);
  for (let i = 0; i < 10 && sent.status === 'TRY_AGAIN_LATER'; i++) {
    await sleep(3000);
    sent = await NET.server.sendTransaction(tx); // the same signed transaction cannot run twice
  }
  if (sent.status === 'ERROR') throw new Error(`${label}: ${JSON.stringify(sent.errorResult)}`);
  let got = { status: 'NOT_FOUND' };
  for (let i = 0; i < 120 && got.status === 'NOT_FOUND'; i++) {
    await sleep(1500);
    got = await NET.server.getTransaction(sent.hash);
  }
  if (got.status !== 'SUCCESS') throw new Error(`${label}: ${got.status}. Look at ${sent.hash} before running this again`);
  const value = got.returnValue && scValToNative(got.returnValue);
  // RPC forgets events after 7 days; the ledger keeps the hash of this for good, so tools/check.py can prove it.
  const preimage = isCall
    ? new xdr.InvokeHostFunctionSuccessPreImage({ returnValue: got.returnValue, events: got.events.contractEventsXdr.flat() }).toXDR('base64')
    : undefined;
  record.transactions.push({ label, hash: sent.hash, ledger: got.ledger, note: note?.(value), preimage });
  if (label.startsWith('deploy_')) record.contracts[label.slice(7)] = value;
  save();
  console.log(`  ${label.padEnd(16)} ${sent.hash} ${note?.(value) ?? ''}`);
}

/** What it takes to end up with `amount` of an asset, paying in XLM at the market. */
async function purchase(asset, amount) {
  const query = new URLSearchParams({
    source_assets: 'native',
    destination_asset_type: asset.getAssetType(),
    destination_asset_code: asset.code,
    destination_asset_issuer: asset.issuer,
    destination_amount: fmt(amount),
  });
  const { _embedded } = await (await fetch(`${NET.horizon}/paths/strict-receive?${query}`)).json();
  const best = _embedded?.records?.[0];
  if (!best) throw new Error(`nobody sells ${fmt(amount)} ${asset.code} for XLM right now`);
  return {
    cost: Number(best.source_amount),
    operations: [
      Operation.changeTrust({ asset }),
      Operation.pathPaymentStrictReceive({
        sendAsset: Asset.native(),
        sendMax: (Number(best.source_amount) * 1.02).toFixed(7),
        destination: owner,
        destAsset: asset,
        destAmount: fmt(amount),
        path: best.path.map((p) => (p.asset_type === 'native' ? Asset.native() : new Asset(p.asset_code, p.asset_issuer))),
      }),
    ],
  };
}

const act = args.includes('--send') || args.includes('--withdraw');
if (act && !process.env.CLEAREXIT_SECRET) throw new Error('set CLEAREXIT_SECRET to the secret key of the account that pays');
const signer = act ? Keypair.fromSecret(process.env.CLEAREXIT_SECRET) : null;
const owner = signer?.publicKey() ?? args.find((a) => /^G[A-Z2-7]{55}$/.test(a)) ?? tested.accounts['clearexit-admin'];
const call = (id, method, ...a) => new Contract(id).call(method, ...a);

if (args.includes('--withdraw')) {
  const vault = record.contracts.vault;
  const asked = args[args.indexOf('--withdraw') + 1];
  const percent = !asked || asked.startsWith('--') ? 100 : Number(asked);
  if (!Number.isInteger(percent) || percent < 1 || percent > 100) throw new Error('--withdraw takes a whole percentage, from 1 to 100');
  const shares = ((await read(vault, 'shares_of', addr(owner))) * BigInt(percent)) / 100n;
  await send(`withdraw_${Date.now()}`, [call(vault, 'withdraw_pro_rata', addr(owner), i128(shares))],
    ([usdc, fund]) => `${fmt(usdc)} USDC and ${fmt(fund)} fund shares back`);
  process.exit(0);
}

console.log(`ClearExit on ${NET.name}, account ${owner}\n`);
const codes = {};
let uploads = 0;
for (const [name, wasm] of [['guard', 'oracle_guard'], ['vault', 'clearexit_vault']]) {
  const bytes = await testnet.getContractWasmByContractId(testId(wasm));
  const hash = createHash('sha256').update(bytes).digest('hex');
  if (hash !== tested.contracts[wasm].wasm_hash) throw new Error(`${wasm}: these are not the bytes in deployment/testnet.json`);
  const key = xdr.LedgerKey.contractCode(new xdr.LedgerKeyContractCode({ hash: Buffer.from(hash, 'hex') }));
  const stored = (await NET.server.getLedgerEntries(key)).entries.length > 0;
  const operation = Operation.uploadContractWasm({ wasm: bytes });
  const cost = stored ? 0 : Number((await simulate(operation)).minResourceFee) / 1e7;
  codes[name] = { hash, stored, operation };
  uploads += cost;
  console.log(`  store the ${name}'s code: ${stored ? 'already on the ledger' : `${cost.toFixed(1)} XLM`}`);
}

// Look at the prices before paying for anything: a guard with a silent feed would never redeem.
const { closeTime } = await NET.server.getLatestLedger();
const prices = await Promise.all(NET.feeds.map(async (feed) => {
  const [last, decimals] = await Promise.all([read(feed, 'lastprice', pricedAsset), read(feed, 'decimals')]);
  const hours = last ? (Number(closeTime) - Number(last.timestamp)) / 3600 : Infinity;
  if (hours > 20) throw new Error(`feed ${feed} has no price from the last 20 hours`);
  const price = Number(last.price) / 10 ** decimals;
  console.log(`  feed ${feed.slice(0, 6)}: $${price.toFixed(6)}, ${hours.toFixed(1)} hours old`);
  return price;
}));
if (Math.max(...prices) > Math.min(...prices) * 1.015) throw new Error('the feeds are more than 1.5% apart');

const money = rehearsal
  ? [{ cost: 0, operations: [call(testId('test_issuer'), 'faucet', addr(owner), xdr.ScVal.scvVec([
      xdr.ScVal.scvVec([addr(NET.usdc), i128(DEPOSIT)])]))] }]
  : finished('get_assets') ? [] : await Promise.all([purchase(NET.cash, DEPOSIT), purchase(NET.fund, REDEEM)]);
const assets = money.reduce((sum, m) => sum + m.cost, 0);
const need = uploads + assets * 1.02 + SPARE_XLM;
// The redemption pays the USDC that the restocking needs, so this is enough.
console.log(`  ${fmt(DEPOSIT)} USDC and ${fmt(REDEEM)} fund shares: ${assets.toFixed(1)} XLM. They stay yours: --withdraw brings back what is in the vault`);
console.log(`  reserves, rent and fees: up to ${SPARE_XLM} XLM\n  total: about ${Math.ceil(need)} XLM\n`);
if (!act) {
  console.log('Nothing was sent.');
  process.exit(0);
}

const { balances } = await (await fetch(`${NET.horizon}/accounts/${owner}`)).json();
const has = Number(balances?.find((b) => b.asset_type === 'native')?.balance ?? 0);
if (has < need) throw new Error(`${owner} has ${has} XLM and needs about ${Math.ceil(need)}`);

await send('get_assets', money.flatMap((m) => m.operations), () => `${fmt(DEPOSIT)} USDC and ${fmt(REDEEM)} fund shares`);
for (const [name, { stored, operation }] of Object.entries(codes)) if (!stored) await send(`upload_${name}`, [operation]);
const deploy = (name, ...constructorArgs) =>
  send(`deploy_${name}`, [Operation.createCustomContract({
    address: Address.fromString(owner),
    wasmHash: Buffer.from(codes[name].hash, 'hex'),
    constructorArgs,
  })], (id) => id);
// Every feed must answer, within 2% of each other. The price may move 1% a day.
await deploy('guard', addr(owner), pricedAsset, xdr.ScVal.scvVec(NET.feeds.map(addr)), u32(NET.feeds.length), u64(86_400), u32(200), u32(100));
const { guard } = record.contracts;
await deploy('vault', addr(owner), addr(NET.rwa), addr(NET.usdc), addr(guard), u32(25), u32(500), u32(1000), u64(86_400));
const { vault } = record.contracts;

const price = await read(guard, 'get_safe_price');
console.log(`  price ${fmt(price.median_price)}, from ${fmt(price.min_price)} to ${fmt(price.max_price)}`);
await send('deposit', [call(vault, 'deposit_usdc', addr(owner), i128(DEPOSIT))], () => `${fmt(DEPOSIT)} USDC in`);
const quote = await read(vault, 'preview_redeem', i128(REDEEM));
await send('redeem', [call(vault, 'redeem', addr(owner), i128(REDEEM), i128((quote.net_usdc * 995n) / 1000n))],
  (paid) => `${fmt(REDEEM)} fund shares redeemed for ${fmt(paid)} USDC`);
const settle = await read(vault, 'preview_settle', i128(RESTOCK));
await send('restock', [call(vault, 'settle_rwa', addr(owner), i128(RESTOCK), i128((settle.usdc_in * 1005n) / 1000n))],
  (paid) => `${fmt(RESTOCK)} fund shares bought back for ${fmt(paid)} USDC, ${fmt(settle.reward)} of reward`);
const { all_hold } = await read(vault, 'check_invariants');
if (!all_hold) throw new Error('an invariant is broken');
console.log(`\nDone, invariants hold. Recorded in ${OUT}`);
