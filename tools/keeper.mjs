// ClearExit keeper: watches feed freshness and contract TTL, and acts where
// the project holds the keys (the independent v2 stack). The official v1
// stack is monitored read-only and reported, never acted on.
//
//   node tools/keeper.mjs            # one pass: report + act where needed
//   KEEPER_INTERVAL_MIN=60 node tools/keeper.mjs --loop
//
// Thresholds: refresh v2 feeds when the oldest price is over 6 days old
// (window is 7); extend v2 instance TTL when headroom drops under 20 days
// (cap is ~31). Keys live outside the repo; nothing secret is printed.
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const SDK = require(new URL('../web/node_modules/@stellar/stellar-sdk', import.meta.url).pathname);
const { Keypair, Account, Contract, Networks, TransactionBuilder, xdr, rpc, Address, nativeToScVal, scValToNative } = SDK;
const { AssembledTransaction, basicNodeSigner } = SDK.contract;
import { readFileSync } from 'node:fs';

const PASS = Networks.TESTNET;
const RPC_URL = 'https://soroban-testnet.stellar.org';
const server = new rpc.Server(RPC_URL);
const FEED_MAX_AGE_DAYS = 6;
const TTL_MIN_HEADROOM_DAYS = 20;
const EXTEND_TO = 535000;

const v1 = JSON.parse(readFileSync(new URL('../deployment/testnet.json', import.meta.url), 'utf8'));
const v2 = JSON.parse(readFileSync(new URL('../deployment/testnet-v2.json', import.meta.url), 'utf8'));
const KEYS_PATH = process.env.CLEAREXIT_KEYS || `${process.env.HOME}/.clearexit-keys/testnet-v2.json`;

const log = (msg) => console.log(`[keeper ${new Date().toISOString()}] ${msg}`);
const addr = (pk) => nativeToScVal(pk, { type: 'address' });
const i128 = (v) => nativeToScVal(BigInt(v), { type: 'i128' });
const u64 = (v) => nativeToScVal(BigInt(v), { type: 'u64' });
const assetOther = (s) => xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Other'), xdr.ScVal.scvSymbol(s)]);

async function sim(sourceG, cid, method, args = []) {
  const a = new Account(sourceG, '0');
  const c = new Contract(cid);
  const tx = new TransactionBuilder(a, { fee: '100', networkPassphrase: PASS })
    .addOperation(c.call(method, ...args)).setTimeout(30).build();
  const s = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(s)) throw new Error(`${method}: ${s.error}`);
  return scValToNative(s.result.retval);
}

async function feedAgeHours(sourceG, feedId) {
  const p = await sim(sourceG, feedId, 'lastprice', [assetOther('tTBILL')]);
  return (Date.now() / 1000 - Number(p.timestamp)) / 3600;
}

async function ttlHeadroomDays(contractId) {
  const key = xdr.LedgerKey.contractData(new xdr.LedgerKeyContractData({
    contract: Address.fromString(contractId).toScAddress(),
    key: xdr.ScVal.scvLedgerKeyContractInstance(),
    durability: xdr.ContractDataDurability.persistent(),
  }));
  const res = await server.getLedgerEntries(key);
  const latest = await server.getLatestLedger();
  const liveUntil = res.entries[0].liveUntilLedgerSeq;
  return ((liveUntil - latest.sequence) * 5) / 86400;
}

async function invoke(kp, cid, method, args) {
  const tx = await AssembledTransaction.build({
    method, args, contractId: cid, networkPassphrase: PASS, rpcUrl: RPC_URL,
    signTransaction: basicNodeSigner(kp, PASS).signTransaction,
    signAuthEntry: basicNodeSigner(kp, PASS).signAuthEntry,
    publicKey: kp.publicKey(), fee: '100000',
    parseResultXdr: (s) => scValToNative(s),
  });
  await tx.signAndSend();
}

async function extendInstance(kp, contractId) {
  const a = Address.fromString(contractId);
  const ik = xdr.LedgerKey.contractData(new xdr.LedgerKeyContractData({
    contract: a.toScAddress(), key: xdr.ScVal.scvLedgerKeyContractInstance(),
    durability: xdr.ContractDataDurability.persistent(),
  }));
  const data = await server.getContractData(contractId, xdr.ScVal.scvLedgerKeyContractInstance());
  const codeHash = data.val.contractData().val().instance().executable().wasmHash();
  const ck = xdr.LedgerKey.contractCode(new xdr.LedgerKeyContractCode({ hash: codeHash }));
  const mk = (rf) => new xdr.SorobanTransactionData({
    ext: new xdr.SorobanTransactionDataExt(0),
    resources: new xdr.SorobanResources({
      footprint: new xdr.LedgerFootprint({ readOnly: [ik, ck], readWrite: [] }),
      instructions: 0, diskReadBytes: 0, writeBytes: 0,
    }),
    resourceFee: xdr.Int64.fromString(rf),
  });
  const tx0 = new TransactionBuilder(await server.getAccount(kp.publicKey()), { fee: '100', networkPassphrase: PASS })
    .addOperation(SDK.Operation.extendFootprintTtl({ extendTo: EXTEND_TO })).setSorobanData(mk('0')).setTimeout(120).build();
  const simRes = await server.simulateTransaction(tx0);
  const sd = simRes.transactionData.build();
  const fee = (100 + Number(simRes.minResourceFee)).toString();
  const tx = new TransactionBuilder(await server.getAccount(kp.publicKey()), { fee, networkPassphrase: PASS })
    .addOperation(SDK.Operation.extendFootprintTtl({ extendTo: EXTEND_TO })).setSorobanData(sd).setTimeout(120).build();
  tx.sign(kp);
  const sent = await server.sendTransaction(tx);
  if (sent.status === 'ERROR') throw new Error('extend send ERROR');
}

async function pass() {
  // v1: monitor only (keys held by the deployer).
  try {
    const src = v1.accounts['clearexit-demo'];
    const age = await feedAgeHours(src, v1.contracts.feed_a.contract_id);
    const head = await ttlHeadroomDays(v1.contracts.clearexit_vault.contract_id);
    log(`v1 official: feed_a age ${age.toFixed(1)}h, vault TTL headroom ${head.toFixed(1)}d (monitor only)`);
    if (age / 24 > FEED_MAX_AGE_DAYS) log('v1 ACTION NEEDED: feeds older than threshold, deployer refresh required');
    if (head < TTL_MIN_HEADROOM_DAYS) log('v1 ACTION NEEDED: TTL headroom low, deployer extension required');
  } catch (e) { log(`v1 monitor failed: ${e.message}`); }

  // v2: monitor + act (project keys).
  let keys;
  try { keys = JSON.parse(readFileSync(KEYS_PATH, 'utf8')); }
  catch { log('v2: keys file not found, monitor only'); return; }
  const updater = Keypair.fromSecret(keys['clearexit-updater']);
  const admin = Keypair.fromSecret(keys['clearexit-admin']);
  const src = v2.accounts['clearexit-demo'];
  const feeds = [
    [v2.contracts.feed_a.contract_id, '10425000'],
    [v2.contracts.feed_b.contract_id, '104251000'],
    [v2.contracts.feed_c.contract_id, '104249000000000'],
  ];
  let oldest = 0;
  for (const [id] of feeds) oldest = Math.max(oldest, await feedAgeHours(src, id));
  log(`v2: oldest feed age ${oldest.toFixed(1)}h`);
  if (oldest / 24 > FEED_MAX_AGE_DAYS) {
    const ts = Math.floor(Date.now() / 1000);
    for (const [id, price] of feeds) {
      await invoke(updater, id, 'set_price', [addr(updater.publicKey()), assetOther('tTBILL'), i128(price), u64(ts)]);
    }
    log('v2: feeds refreshed');
  }
  const head2 = await ttlHeadroomDays(v2.contracts.clearexit_vault.contract_id);
  log(`v2: vault TTL headroom ${head2.toFixed(1)}d`);
  if (head2 < TTL_MIN_HEADROOM_DAYS) {
    for (const c of Object.values(v2.contracts)) await extendInstance(admin, c.contract_id);
    log('v2: TTL extended for all contracts');
  }
  log('pass complete');
}

await pass();
if (process.argv.includes('--loop')) {
  const min = Number(process.env.KEEPER_INTERVAL_MIN || 60);
  log(`looping every ${min} minutes`);
  setInterval(() => { pass().catch((e) => log(`pass failed: ${e.message}`)); }, min * 60 * 1000);
}
