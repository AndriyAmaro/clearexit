// ClearExit: deploy the whole system to Stellar Testnet, run every scenario for real and record
// it in deployment/testnet.json. Needs Node 20+, web/node_modules (npm ci) and the four WASMs.
//
//   node scripts/deploy_testnet.mjs
//
// WASM_DIR defaults to target/wasm32v1-none/release. Every run generates new test accounts, funded
// by friendbot; their keys go to ~/.clearexit-keys (mode 0600), never to the repository.
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { patient } from '../web/src/lib/patient.ts';

const root = new URL('..', import.meta.url).pathname;
const {
  Account, Address, Asset, AuthClawbackEnabledFlag, AuthRequiredFlag, AuthRevocableFlag, BASE_FEE, Contract, Keypair, MuxedAccount, Networks, Operation,
  TransactionBuilder, nativeToScVal, rpc, scValToNative, xdr,
} = createRequire(import.meta.url)(join(root, 'web/node_modules/@stellar/stellar-sdk'));

const RPC_URL = 'https://soroban-testnet.stellar.org';
const EXPLORER = 'https://stellar.expert/explorer/testnet';
const PASSPHRASE = Networks.TESTNET;
const WASM_DIR = process.env.WASM_DIR || join(root, 'target/wasm32v1-none/release');
const KEYS = join(homedir(), `.clearexit-keys/testnet-${Date.now()}.json`);
const REFLECTOR = 'CCYOZJCOPG34LLQQ7N24YXBM7LL62R7ONMZ3G6WZAAYPB5OYKOMJRN63';
const ONE = 10_000_000n;
const DAY = 86_400;
const MAX_FEE = '1000000'; // a bid of 0.1 test XLM, so a busy Testnet does not stall the run
const MUXED_ID = 42001;
const FEEDS = ['feed_a', 'feed_b', 'feed_c'];
// Nobody has two jobs: the vault's admin, the issuer and each feed operator have their own key.
const ROLES = ['admin', 'issuer', 'usd_issuer', ...FEEDS, 'lp1', 'lp2', 'holder', 'demo', 'custodian'];

const server = patient(new rpc.Server(RPC_URL));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// --- argument encoding
const addr = (a) => nativeToScVal(a, { type: 'address' });
const i128 = (v) => nativeToScVal(BigInt(v), { type: 'i128' });
const u64 = (v) => nativeToScVal(BigInt(v), { type: 'u64' });
const u32 = (v) => nativeToScVal(v, { type: 'u32' });
const bool = (v) => xdr.ScVal.scvBool(v);
const vec = (v) => xdr.ScVal.scvVec(v);
const other = (s) => vec([xdr.ScVal.scvSymbol('Other'), xdr.ScVal.scvSymbol(s)]);
const muxed = (g, id) =>
  xdr.ScVal.scvAddress(
    xdr.ScAddress.scAddressTypeMuxedAccount(
      new xdr.MuxedEd25519Account({
        id: xdr.Uint64.fromString(String(id)),
        ed25519: Keypair.fromPublicKey(g).rawPublicKey(),
      }),
    ),
  );

function createKeys() {
  const pairs = Object.fromEntries(ROLES.map((r) => [r, Keypair.random()]));
  mkdirSync(dirname(KEYS), { recursive: true, mode: 0o700 });
  const secrets = ROLES.map((r) => [`clearexit-${r}`, pairs[r].secret()]);
  writeFileSync(KEYS, JSON.stringify(Object.fromEntries(secrets), null, 2), { mode: 0o600 });
  return pairs;
}

async function fund(kp) {
  for (let i = 0; i < 5; i++) {
    const res = await fetch(`https://friendbot.stellar.org/?addr=${kp.publicKey()}`);
    if (res.ok || res.status === 400) return; // 400: already funded
    await sleep(2000 * (i + 1));
  }
  throw new Error(`friendbot did not fund ${kp.publicKey()}`);
}

async function submit(label, signer, operation, note) {
  const source = await server.getAccount(signer.publicKey());
  const built = new TransactionBuilder(source, { fee: MAX_FEE, networkPassphrase: PASSPHRASE })
    .addOperation(operation)
    .setTimeout(120)
    .build();
  const contractCall = operation.body().switch().name === 'invokeHostFunction';
  const tx = contractCall ? await server.prepareTransaction(built) : built;
  tx.sign(signer);
  const sent = await server.sendTransaction(tx);
  if (sent.status === 'ERROR') throw new Error(`${label}: ${JSON.stringify(sent.errorResult)}`);
  let got;
  for (let i = 0; i < 40; i++) {
    await sleep(1500);
    got = await server.getTransaction(sent.hash);
    if (got.status !== 'NOT_FOUND') break;
  }
  if (got.status !== 'SUCCESS') throw new Error(`${label}: ${got.status} ${sent.hash}`);
  console.log(`  ${label.padEnd(34)} ${sent.hash} ledger ${got.ledger}`);
  if (!contractCall) return { hash: sent.hash };
  return {
    tx: {
      label,
      hash: sent.hash,
      ledger: got.ledger,
      successful: true,
      explorer: `${EXPLORER}/tx/${sent.hash}`,
      ...(note && { note }),
      // Return value and events. The ledger keeps only their hash, in the transaction result,
      // and RPC forgets events after 7 days: with this, the proof can be checked forever.
      preimage: new xdr.InvokeHostFunctionSuccessPreImage({
        returnValue: got.returnValue,
        events: got.events.contractEventsXdr.flat(),
      }).toXDR('base64'),
    },
    value: got.returnValue,
  };
}

const call = (id, method, args) => new Contract(id).call(method, ...args);

async function view(id, method, args = []) {
  const account = new Account(keys.admin.publicKey(), '0');
  const tx = new TransactionBuilder(account, { fee: BASE_FEE, networkPassphrase: PASSPHRASE })
    .addOperation(call(id, method, args))
    .setTimeout(30)
    .build();
  return server.simulateTransaction(tx);
}

async function read(id, method, args) {
  const sim = await view(id, method, args);
  if (rpc.Api.isSimulationError(sim)) throw new Error(`${method}: ${sim.error}`);
  return scValToNative(sim.result.retval);
}

/** The contract error a call is refused with. Refused calls never reach the ledger. */
async function refusal(id, method, args, expected) {
  const sim = await view(id, method, args);
  const error = /Error\(Contract, #\d+\)/.exec(sim.error ?? '')?.[0];
  if (error !== `Error(Contract, #${expected})`) {
    throw new Error(`${method} should fail with #${expected}, got ${sim.error ?? 'success'}`);
  }
  return `HostError: ${error}`;
}

const keys = createKeys();
const G = Object.fromEntries(ROLES.map((r) => [r, keys[r].publicKey()]));
console.log('== Accounts');
await Promise.all(Object.values(keys).map(fund));

console.log('== Contracts');
const uploads = {};
async function upload(wasm) {
  const bytes = readFileSync(join(WASM_DIR, `${wasm}.wasm`));
  const hash = createHash('sha256').update(bytes).digest('hex');
  const { tx } = await submit(`upload_${wasm}`, keys.admin, Operation.uploadContractWasm({ wasm: bytes }));
  uploads[wasm] = { hash, tx };
}
for (const w of ['clearexit_price_feed', 'clearexit_test_issuer', 'clearexit_oracle_guard', 'clearexit_vault']) {
  await upload(w);
}
const contracts = {};
const C = {};
async function deploy(name, wasm, args, facts) {
  const { tx, value } = await submit(`deploy_${name}`, keys.admin, Operation.createCustomContract({
    address: Address.fromString(G.admin),
    wasmHash: Buffer.from(uploads[wasm].hash, 'hex'),
    constructorArgs: args,
  }));
  C[name] = scValToNative(value);
  contracts[name] = {
    contract_id: C[name],
    wasm,
    wasm_hash: uploads[wasm].hash,
    ...facts,
    wasm_upload_tx: uploads[wasm].tx,
    deploy_tx: tx,
  };
}
const setup = [];
const run = async (list, label, who, id, method, args, note) => {
  const { tx, value } = await submit(label, keys[who], call(id, method, args), note);
  list.push(tx);
  return value === undefined ? undefined : scValToNative(value);
};

console.log('== Assets: classic Stellar assets, moved by the network\'s own asset contract');
await submit('issuer_flags', keys.issuer, Operation.setOptions({
  setFlags: AuthRequiredFlag | AuthRevocableFlag | AuthClawbackEnabledFlag,
}));
await deploy('test_issuer', 'clearexit_test_issuer', [addr(G.issuer), i128(100_000n * ONE)]);
for (const [code, issuer] of [['tTBILL', 'issuer'], ['tUSDC', 'usd_issuer']]) {
  const asset = new Asset(code, G[issuer]);
  const { tx, value } = await submit(`deploy_${code}`, keys.admin, Operation.createStellarAssetContract({ asset }));
  C[code] = scValToNative(value);
  contracts[code] = { contract_id: C[code], asset: `${code}:${G[issuer]}`, decimals: 7, deploy_tx: tx };
  await run(setup, `${code}_set_admin`, issuer, C[code], 'set_admin', [addr(C.test_issuer)], `${code} is administered by the test issuer`);
}

console.log('== Feeds, guards and vaults');
const validUntil = Math.floor(Date.now() / 1000) + 45 * DAY - 600;
const attest = (list, label, feed, nav, note) =>
  run(list, label, feed, C[feed], 'attest_nav',
    [addr(G[feed]), other('tTBILL'), i128(nav), u32(420), u64(validUntil)], note);
const NAV = { feed_a: 10_425_000n, feed_b: 104_251_000n, feed_c: 104_249_000_000_000n };
for (const [feed, decimals] of [['feed_a', 7], ['feed_b', 8], ['feed_c', 14]]) {
  await deploy(feed, 'clearexit_price_feed', [addr(G[feed]), addr(G[feed]), u32(decimals), other('USD')],
    { decimals, initial_price: String(NAV[feed]) });
  await attest(setup, `attest_${feed}`, feed, NAV[feed], 'NAV accruing 4.20% a year, valid for 45 days');
}
const deployGuard = (name, asset, feeds, quorum, dailyMove) =>
  deploy(name, 'clearexit_oracle_guard',
    [addr(G.admin), other(asset), vec(feeds.map(addr)), u32(quorum), u64(3600), u32(200), u32(dailyMove)],
    { quorum, max_age_sec: 3600, max_deviation_bps: 200, max_daily_move_bps: dailyMove });
const deployVault = (name, rwa, guard) =>
  deploy(name, 'clearexit_vault',
    [addr(G.admin), addr(rwa), addr(C.tUSDC), addr(guard), u32(25), u32(500), u32(1000), u64(DAY)],
    { fee_bps: 25, quarantine_threshold_bps: 500, min_liquidity_bps: 1000, timelock_sec: DAY });
const XLM_SAC = Asset.native().contractId(PASSPHRASE);
await deployGuard('oracle_guard', 'tTBILL', FEEDS.map((f) => C[f]), 2, 50);
await deployVault('clearexit_vault', C.tTBILL, C.oracle_guard);
await deployGuard('live_guard', 'XLM', [REFLECTOR], 1, 2000);
await deployVault('live_vault', XLM_SAC, C.live_guard);

/** Trustline, approval and tokens in one call. Zero only opens the account to the asset. */
const faucet = (list, who, grants, note) =>
  run(list, `faucet_${who}`, who, C.test_issuer, 'faucet',
    [addr(G[who]), vec(Object.entries(grants).map(([asset, n]) => vec([addr(C[asset]), i128(n * ONE)])))], note);
const authorize = (list, label, holder, yes, note) =>
  run(list, label, 'issuer', C.test_issuer, 'set_authorized', [addr(C.tTBILL), addr(holder), bool(yes)], note);
await authorize(setup, 'issuer_approves_vault', C.clearexit_vault, true, 'the issuer approves the vault as a holder of tTBILL');
await faucet(setup, 'lp1', { tUSDC: 30_000n, tTBILL: 0n }, 'lp1 gets 30,000 tUSDC and is approved to hold tTBILL');
await faucet(setup, 'lp2', { tUSDC: 20_000n }, 'lp2 gets 20,000 tUSDC; it has no tTBILL trustline and no approval');
await faucet(setup, 'holder', { tTBILL: 20_000n, tUSDC: 0n }, 'the holder gets 20,000 tTBILL');
await faucet(setup, 'custodian', { tUSDC: 100_000n, tTBILL: 0n }, 'the custodian desk gets 100,000 tUSDC and is approved to hold tTBILL');
await faucet(setup, 'demo', { tUSDC: 100_000n }, 'the LP of the live vault gets 100,000 tUSDC');

const V = C.clearexit_vault;
const redeemArgs = (n) => [addr(G.holder), i128(n * ONE), i128(0)];
const fmt = (v) => (Number(v) / 1e7).toLocaleString('en-US', { maximumFractionDigits: 7 });

console.log('== Scenario 1: LPs fund the vault');
const s1 = [];
for (const [lp, amount] of [['lp1', 30_000n], ['lp2', 20_000n]]) {
  await run(s1, `s1_deposit_${lp}`, lp, V, 'deposit_usdc', [addr(G[lp]), i128(amount * ONE)], `${lp} deposits ${fmt(amount * ONE)} tUSDC`);
}

console.log('== Scenario 2: 24/7 redemption, CAP-84 omnibus settlement');
const s2 = [];
const paid = await run(s2, 's2_redeem', 'holder', V, 'redeem', redeemArgs(5_000n));
s2.at(-1).note = `5,000 tTBILL redeemed for ${fmt(paid)} tUSDC`;
const paidMuxed = await run(s2, 's2_redeem_muxed', 'holder', V, 'redeem_muxed',
  [addr(G.holder), muxed(G.custodian, MUXED_ID), i128(3_000n * ONE), i128(0)]);
s2.at(-1).note = `3,000 tTBILL redeemed for ${fmt(paidMuxed)} tUSDC, paid to client ${MUXED_ID} in the custodian's account`;

console.log('== Scenario 3: one feed is manipulated');
const s3 = [];
await attest(s3, 's3_push_manipulated_feed_a', 'feed_a', 11_988_750, 'feed_a pushed 15% up');
await run(s3, 's3_evaluate_and_trip', 'demo', C.oracle_guard, 'evaluate_and_trip', [], 'anyone can trip the breaker');
const breakerError = await refusal(V, 'redeem', redeemArgs(1_000n), 20);
await attest(s3, 's3_restore_feed_a', 'feed_a', 10_425_000, 'feed_a restored');
await run(s3, 's3_reset_circuit_breaker', 'admin', C.oracle_guard, 'reset_circuit_breaker', [], 'reset is refused unless the feeds agree again');

console.log('== Scenario 4: the issuer claws back 20%, an LP leaves whole');
const s4 = [];
await run(s4, 's4_clawback_vault', 'issuer', C.test_issuer, 'clawback', [addr(C.tTBILL), addr(V), i128(1_600n * ONE)], 'issuer claws back 1,600 of the 8,000 tTBILL in the vault');
await run(s4, 's4_reconcile_clawback', 'demo', V, 'reconcile_clawback', [], 'permissionless: books the loss, quarantines the vault');
const quarantineError = await refusal(V, 'redeem', redeemArgs(1_000n), 7);
const cash = await run(s4, 's4_lp2_withdraw_while_quarantined', 'lp2', V, 'withdraw_pro_rata', [addr(G.lp2), i128(20_000n * ONE)]);
const owed = await read(V, 'claim_of', [addr(G.lp2)]);
s4.at(-1).note = `lp2 may not hold tTBILL: paid ${fmt(cash[0])} tUSDC now, ${fmt(owed)} tTBILL kept as its claim`;
await run(s4, 's4_clear_quarantine', 'admin', V, 'clear_quarantine', [], 'governance reviewed the event');
const sold = await run(s4, 's4_lp2_redeem_claim', 'lp2', V, 'redeem_claim', [addr(G.lp2), i128(0)]);
s4.at(-1).note = `lp2 sells its claim for ${fmt(sold)} tUSDC`;

console.log('== Scenario 5: the issuer freezes the vault, an LP still leaves');
const s5 = [];
await authorize(s5, 's5_freeze_vault', V, false, 'the issuer freezes the vault');
const frozenExit = await run(s5, 's5_lp1_withdraw_while_frozen', 'lp1', V, 'withdraw_pro_rata', [addr(G.lp1), i128(5_000n * ONE)]);
const frozenOwed = await read(V, 'claim_of', [addr(G.lp1)]);
s5.at(-1).note = `tTBILL cannot move: ${fmt(frozenExit[0])} tUSDC paid, ${fmt(frozenOwed)} tTBILL kept as a claim`;
await authorize(s5, 's5_unfreeze_vault', V, true, 'the issuer lifts the freeze');
await run(s5, 's5_lp1_claim_to_custodian', 'lp1', V, 'claim_rwa', [addr(G.lp1), addr(G.custodian)], `${fmt(frozenOwed)} tTBILL delivered to lp1's approved custodian`);

console.log('== Scenario 6: a desk refills the vault');
const s6 = [];
const refill = await run(s6, 's6_desk_settles_rwa', 'custodian', V, 'settle_rwa', [addr(G.custodian), i128(2_000n * ONE), i128(100_000n * ONE)]);
const { reward } = scValToNative(xdr.InvokeHostFunctionSuccessPreImage.fromXDR(s6.at(-1).preimage, 'base64')
  .events().at(-1).body().v0().data());
s6.at(-1).note = `desk takes 2,000 tTBILL and puts ${fmt(refill)} tUSDC back into the vault, ${fmt(reward)} below the price: its reward, paid by earlier fees`;

console.log('== Scenario 7: all three feeds lie together');
const s7 = [];
for (const feed of FEEDS) {
  await attest(s7, `s7_${feed}_up_5_percent`, feed, (NAV[feed] * 105n) / 100n, `${feed} published 5% up`);
}
const jumpError = await refusal(C.oracle_guard, 'get_safe_price', [], 10);
await run(s7, 's7_evaluate_and_trip', 'demo', C.oracle_guard, 'evaluate_and_trip', [], 'the feeds agree with each other, and the guard still refuses: 5% in a day is over its limit of 0.5%');
const resetError = await refusal(C.oracle_guard, 'reset_circuit_breaker', [], 10);
for (const feed of FEEDS) await attest(s7, `s7_${feed}_restored`, feed, NAV[feed], `${feed} restored`);
await run(s7, 's7_reset_circuit_breaker', 'admin', C.oracle_guard, 'reset_circuit_breaker', [], 'the admin can reset only now');

console.log('== Live stack: real XLM Stellar Asset Contract, real Reflector price');
const live = [];
await run(live, 'live_deposit', 'demo', C.live_vault, 'deposit_usdc', [addr(G.demo), i128(50_000n * ONE)], 'LP deposits 50,000 tUSDC');
const reflected = await run(live, 'live_redeem_xlm', 'holder', C.live_vault, 'redeem', redeemArgs(1_000n));
const xlmPrice = await read(C.live_guard, 'get_safe_price', []);
live.at(-1).note = `1,000 XLM redeemed for ${fmt(reflected)} tUSDC at Reflector's price`;

const state = await read(V, 'get_state', []);
const price = await read(C.oracle_guard, 'get_safe_price', []);
const inv = await read(V, 'check_invariants', []);
if (!inv.all_hold) throw new Error('invariants do not hold after the scenarios');

const manifest = {
  project: 'ClearExit',
  protocol: 30,
  network: {
    name: 'testnet',
    network_passphrase: PASSPHRASE,
    rpc_url: RPC_URL,
    horizon_url: 'https://horizon-testnet.stellar.org',
    explorer: EXPLORER,
  },
  accounts: Object.fromEntries(ROLES.map((r) => [`clearexit-${r}`, G[r]])),
  external: { reflector_feed: REFLECTOR, native_xlm_sac: XLM_SAC },
  nav_attestation: { yield_bps: 420, valid_until: validUntil },
  contracts,
  setup_transactions: setup,
  scenarios: {
    scenario_1_lp_liquidity_deposit: {
      description: 'Two LPs fund the vault with 50,000 tUSDC. The issuer never approved lp2 to hold tTBILL.',
      transactions: s1,
    },
    scenario_2_instant_redemption_cap84_muxed: {
      description: 'A holder redeems 5,000 tTBILL to its own account, then 3,000 tTBILL to a CAP-84 muxed address: the custodian\'s shared account, client 42001. The USDC transfer itself carries the number.',
      muxed_address: new MuxedAccount(new Account(G.custodian, '0'), String(MUXED_ID)).accountId(),
      muxed_id: MUXED_ID,
      muxed_base_account: G.custodian,
      transactions: s2,
    },
    scenario_3_oracle_manipulation_circuit_breaker: {
      description: 'One of three feeds is pushed 15% up. Anyone can trip the breaker, redemptions stop, and the breaker resets only once the feeds agree.',
      transactions: s3,
      rejected_redemption: {
        submitted_on_chain: false,
        call: 'clearexit_vault::redeem(holder, 10000000000, 0)',
        error: breakerError,
        error_meaning: 'VaultError::OracleUnavailable',
      },
    },
    scenario_4_issuer_clawback_reconciliation_lp_exit: {
      description: 'The issuer claws back 20% of the tTBILL in the vault. The loss is booked, the vault is quarantined, and an LP that may not hold tTBILL still leaves with its whole share: cash now, the rest as a claim it then sells.',
      transactions: s4,
      redeem_while_quarantined_simulation: {
        submitted_on_chain: false,
        error: quarantineError,
        error_meaning: 'VaultError::VaultQuarantined',
      },
    },
    scenario_5_issuer_freeze_lp_exit: {
      description: 'The issuer freezes the vault, so tTBILL cannot move at all. An LP still leaves: USDC is paid at once and its tTBILL waits as a claim, delivered to its custodian after the freeze.',
      transactions: s5,
    },
    scenario_6_desk_refills_the_vault: {
      description: 'A desk buys tTBILL out of the vault at the guarded price, turning inventory back into USDC for the next redemption. Half of every fee so far was set aside to pay it for coming.',
      transactions: s6,
    },
    scenario_7_every_feed_lies_together: {
      description: 'All three operators publish the same price, 5% too high. They agree, so a median would accept it. The guard refuses: the price may move 0.5% a day, and not even the admin can lift that.',
      transactions: s7,
      refused_simulation: {
        submitted_on_chain: false,
        price: jumpError,
        reset_by_admin: resetError,
        error_meaning: 'OracleError::PriceMovedTooFast',
      },
    },
    live_stack_real_sac_real_oracle: {
      description: 'The same vault WASM with nothing of ours on the redeemed side: the native XLM Stellar Asset Contract, priced by the live Reflector feed.',
      transactions: live,
    },
  },
  final_state: {
    booked_usdc: state.booked_usdc.toString(),
    booked_rwa: state.booked_rwa.toString(),
    desk_pot: state.desk_pot.toString(),
    total_shares: state.total_shares.toString(),
    median_price: price.median_price.toString(),
    live_xlm_price: xlmPrice.median_price.toString(),
  },
};
writeFileSync(join(root, 'deployment/testnet.json'), JSON.stringify(manifest, null, 2) + '\n');
console.log('== deployment/testnet.json written. Now: python3 tools/check.py');
