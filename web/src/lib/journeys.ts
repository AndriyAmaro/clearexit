// Real transactions from a page with no wallet: each run signs with a throwaway Testnet account
// that lives only in this tab. tools/heartbeat.mjs runs the same code from Node.
import {
  Account,
  Address,
  Asset,
  AuthClawbackEnabledFlag,
  AuthRequiredFlag,
  AuthRevocableFlag,
  BASE_FEE,
  Contract,
  Keypair,
  MuxedAccount,
  Operation,
  TransactionBuilder,
  nativeToScVal,
  rpc,
  scValToNative,
  xdr,
} from '@stellar/stellar-sdk';
import { CONTRACT_ERROR, DEPLOYMENT, NETWORK_PASSPHRASE, REPO, formatUnits, server, simulateCall, simulatePreviewRedeem } from './stellar.ts';

const ONE = 10_000_000n;
const VAULT = DEPLOYMENT.contracts.clearexit_vault.contract_id;
const TBILL = DEPLOYMENT.contracts.tTBILL.contract_id;
const TUSDC = DEPLOYMENT.contracts.tUSDC.contract_id;
const CUSTODIAN = DEPLOYMENT.accounts['clearexit-custodian'];
const TEST_ISSUER = DEPLOYMENT.contracts.test_issuer.contract_id;
// Bids above the base fee so a busy Testnet does not stall the run. Friendbot money.
const MAX_FEE = String(Number(BASE_FEE) * 10_000);

export interface Step {
  title: string;
  detail?: string;
  hash?: string;
  /** The step that proves the point of the journey. */
  highlight?: boolean;
}

/** Called with a title when a step starts, and with the finished step when it ends. */
export interface Progress {
  start: (title: string) => void;
  done: (step: Step) => void;
}

const address = (a: string) => nativeToScVal(a, { type: 'address' });
const i128 = (v: bigint) => nativeToScVal(v, { type: 'i128' });
const money = (v: bigint) => formatUnits(v, 7, 2);
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

function muxedAddress(account: string, id: number): xdr.ScVal {
  return xdr.ScVal.scvAddress(
    xdr.ScAddress.scAddressTypeMuxedAccount(
      new xdr.MuxedEd25519Account({
        id: xdr.Uint64.fromString(String(id)),
        ed25519: Keypair.fromPublicKey(account).rawPublicKey(),
      }),
    ),
  );
}

export async function throwawayAccount(): Promise<Keypair> {
  const account = Keypair.random();
  for (let attempt = 0; attempt < 4; attempt++) {
    const res = await fetch(`https://friendbot.stellar.org/?addr=${account.publicKey()}`).catch(() => null);
    if (res?.ok) return account;
    await wait(1500 * (attempt + 1));
  }
  throw new Error('Friendbot, the Testnet faucet, is not answering. Try again in a minute.');
}

export function invoke<T>(account: Keypair, contract: string, method: string, ...args: xdr.ScVal[]) {
  return send<T>(account, method, new Contract(contract).call(method, ...args));
}

type CreateContract = Parameters<typeof Operation.createCustomContract>[0];

async function deploy(account: Keypair, wasmHash: string, ...constructorArgs: xdr.ScVal[]) {
  const operation = Operation.createCustomContract({
    address: Address.fromString(account.publicKey()),
    wasmHash: Uint8Array.from(wasmHash.match(/../g)!, (byte) => parseInt(byte, 16)) as CreateContract['wasmHash'],
    constructorArgs,
  });
  return send<string>(account, 'deploy', operation);
}

/** Opens the account to each asset, with the issuer's approval, and pays the amount (zero is fine). */
function faucet(account: Keypair, ...grants: [asset: string, amount: bigint][]) {
  const list = xdr.ScVal.scvVec(grants.map(([asset, amount]) => xdr.ScVal.scvVec([address(asset), i128(amount)])));
  return invoke(account, TEST_ISSUER, 'faucet', address(account.publicKey()), list);
}

/** One contract call, or any number of classic operations. */
async function send<T>(account: Keypair, method: string, ...operations: xdr.Operation[]) {
  const source = await server.getAccount(account.publicKey());
  const builder = new TransactionBuilder(source, { fee: MAX_FEE, networkPassphrase: NETWORK_PASSPHRASE });
  for (const operation of operations) builder.addOperation(operation);
  const draft = builder.setTimeout(60).build();
  const isContractCall = operations[0].body().switch().name === 'invokeHostFunction';
  const tx = isContractCall ? await server.prepareTransaction(draft) : draft;
  tx.sign(account);

  const started = performance.now();
  let sent = await server.sendTransaction(tx);
  for (let i = 0; i < 5 && sent.status === 'TRY_AGAIN_LATER'; i++) {
    await wait(2000);
    sent = await server.sendTransaction(tx);
  }
  if (sent.status === 'ERROR') throw new Error(`The network refused ${method}`);
  for (let i = 0; i < 60; i++) {
    const got = await server.getTransaction(sent.hash);
    if (got.status === rpc.Api.GetTransactionStatus.SUCCESS) {
      return {
        hash: sent.hash,
        seconds: (performance.now() - started) / 1000,
        value: (got.returnValue ? scValToNative(got.returnValue) : undefined) as T,
      };
    }
    if (got.status === rpc.Api.GetTransactionStatus.FAILED) throw new Error(`${method} failed on the ledger`);
    await wait(700);
  }
  throw new Error(`${method} was sent but is not confirmed yet: ${sent.hash}`);
}

/** A custodian's client: get approved, receive tTBILL, redeem it into the custodian's account, then a desk refills the vault. */
export async function redeemJourney(units: number, muxedId: number, on: Progress): Promise<bigint> {
  const amount = BigInt(units) * ONE;

  on.start('Opening a throwaway account');
  const account = await throwawayAccount();
  const me = address(account.publicKey());
  on.done({ title: 'Throwaway account funded by Friendbot', detail: account.publicKey() });

  on.start(`Getting approved by the issuer and receiving ${units} tTBILL`);
  const grant = await faucet(account, [TBILL, amount]);
  on.done({
    title: `Approved by the issuer, holding ${units} tTBILL`,
    detail: 'a classic Stellar asset; the faucet stands in for the issuer KYC',
    hash: grant.hash,
  });

  // A desk buys tTBILL out of the vault, so every run leaves as much USDC as it found.
  const desk = async () => {
    const { oracle_price } = await simulatePreviewRedeem(units);
    const cost = (amount * oracle_price) / ONE + ONE;
    await faucet(account, [TUSDC, cost]);
    const { reward } = await simulateCall<{ reward: bigint }>(VAULT, 'preview_settle', [i128(amount)]);
    const refill = await invoke<bigint>(account, VAULT, 'settle_rwa', me, i128(amount), i128(cost));
    return { ...refill, detail: `${money(refill.value)} tUSDC in, after ${money(reward)} of reward paid by earlier fees` };
  };

  let quote = await simulatePreviewRedeem(units);
  if (quote.oracle_price === 0n) throw new Error('The oracle has no safe price right now, so the vault refuses to redeem.');
  const refillFirst = !quote.executable;
  if (refillFirst) {
    on.start('The vault is at its reserve floor: a desk refills it first');
    const refill = await desk();
    on.done({ title: 'Desk refilled the vault, and was paid to', detail: refill.detail, hash: refill.hash });
    quote = await simulatePreviewRedeem(units);
  }

  on.start(`Redeeming ${units} tTBILL for tUSDC`);
  const minimum = (quote.net_usdc * 995n) / 1000n;
  const redeemed = await invoke<bigint>(
    account, VAULT, 'redeem_muxed', me, muxedAddress(CUSTODIAN, muxedId), i128(amount), i128(minimum),
  );
  const client = new MuxedAccount(new Account(CUSTODIAN, '0'), String(muxedId)).accountId();
  on.done({
    title: `Paid ${money(redeemed.value)} tUSDC in ${redeemed.seconds.toFixed(1)} seconds`,
    detail: `to client ${muxedId} in a custodian's shared account, ${client.slice(0, 8)}…${client.slice(-6)}; the transfer carries the number`,
    hash: redeemed.hash,
    highlight: true,
  });

  if (!refillFirst) {
    on.start('A desk buys the tTBILL from the vault');
    const refill = await desk();
    on.done({ title: 'Desk refilled the vault, and was paid to', detail: refill.detail, hash: refill.hash });
  }
  return redeemed.value;
}

/** The LP the issuer never approved: it cannot receive tTBILL, and still leaves with its whole share. */
export async function unapprovedLpJourney(units: number, on: Progress): Promise<bigint> {
  const amount = BigInt(units) * ONE;

  on.start('Opening a throwaway account');
  const account = await throwawayAccount();
  const me = address(account.publicKey());
  on.done({ title: 'Throwaway account, never approved to hold tTBILL', detail: account.publicKey() });

  on.start(`Depositing ${units} tUSDC as an LP`);
  await faucet(account, [TUSDC, amount]);
  const deposit = await invoke<bigint>(account, VAULT, 'deposit_usdc', me, i128(amount));
  on.done({ title: `Deposited ${units} tUSDC`, detail: `${money(deposit.value)} shares`, hash: deposit.hash });

  on.start('Leaving with a share of a token it may not hold');
  const exit = await invoke<[bigint, bigint]>(account, VAULT, 'withdraw_pro_rata', me, i128(deposit.value));
  const claim = await simulateCall<bigint>(VAULT, 'claim_of', [me]);
  on.done({
    title: `Paid ${money(exit.value[0])} tUSDC at once`,
    detail: `the network refuses to pay it tTBILL, so ${money(claim)} tTBILL stays owed as a claim`,
    hash: exit.hash,
    highlight: true,
  });
  if (claim === 0n) return exit.value[0];

  on.start('Selling the claim to the vault');
  const sold = await invoke<bigint>(account, VAULT, 'redeem_claim', me, i128(0n));
  const total = exit.value[0] + sold.value;
  on.done({
    title: `Claim sold for ${money(sold.value)} tUSDC`,
    detail: `${units}.00 in, ${money(total)} out: the difference is the redemption fee on the claim`,
    hash: sold.hash,
    highlight: true,
  });
  return total;
}

const u32 = (v: number) => nativeToScVal(v, { type: 'u32' });
const u64 = (v: bigint) => nativeToScVal(v, { type: 'u64' });
const yes = xdr.ScVal.scvBool(true);
const no = xdr.ScVal.scvBool(false);

/**
 * Issues a classic Stellar asset with the flags of a regulated fund, gives 500 of it to an approved
 * holder, and opens an account to tUSDC for each of `dollars`.
 */
async function issueFund(issuer: Keypair, holder: Keypair, ...dollars: [account: Keypair, amount: bigint][]) {
  const asset = new Asset('yTBILL', issuer.publicKey());
  const issue = async () => {
    // The flags come first: a trustline keeps the clawback setting it was born with.
    await send(issuer, 'set_flags', Operation.setOptions({
      setFlags: (AuthRequiredFlag | AuthRevocableFlag | AuthClawbackEnabledFlag) as 1,
    }));
    const [sac] = await Promise.all([
      send(issuer, 'deploy_asset', Operation.createStellarAssetContract({ asset })),
      send(holder, 'trust', Operation.changeTrust({ asset })),
    ]);
    await send(issuer, 'issue',
      Operation.setTrustLineFlags({ trustor: holder.publicKey(), asset, flags: { authorized: true } }),
      Operation.payment({ destination: holder.publicKey(), asset, amount: '500' }),
    );
    return sac;
  };
  const [issued] = await Promise.all([issue(), ...dollars.map(([who, amount]) => faucet(who, [TUSDC, amount]))]);
  return { token: asset.contractId(NETWORK_PASSPHRASE), hash: issued.hash };
}

/** A vault for that fund, priced by the tTBILL feeds, approved by its issuer and with 1,000 tUSDC of an LP. */
async function openVault(issuer: Keypair, lp: Keypair, token: string) {
  const { clearexit_vault, oracle_guard } = DEPLOYMENT.contracts;
  const vault = await deploy(
    lp, clearexit_vault.wasm_hash, address(issuer.publicKey()), address(token), address(TUSDC),
    address(oracle_guard.contract_id), u32(25), u32(500), u32(1000), u64(86_400n),
  );
  await Promise.all([
    invoke(issuer, token, 'set_authorized', address(vault.value), yes),
    invoke(lp, vault.value, 'deposit_usdc', address(lp.publicKey()), i128(1000n * ONE)),
  ]);
  return vault;
}

/**
 * The issuer: a real one. The visitor issues a classic Stellar asset with clawback on and gets a
 * vault for it, priced by the tTBILL feeds, then takes 40% of the vault's tokens back and freezes
 * the rest. The LP was never approved, and the issuer is even the vault's admin: still, nothing it
 * can do keeps the cash from the LP.
 */
export async function issuerJourney(on: Progress): Promise<bigint> {
  on.start('Opening three accounts: you, the issuer; an LP; a holder');
  const [issuer, lp, holder] = await Promise.all([throwawayAccount(), throwawayAccount(), throwawayAccount()]);
  const [lpId, holderId] = [lp, holder].map((k) => address(k.publicKey()));
  on.done({ title: 'You are the issuer, with your own keys', detail: issuer.publicKey() });

  on.start('Issuing your own Stellar asset, with clawback on');
  const { token, hash } = await issueFund(issuer, holder, [lp, 1000n * ONE], [holder, 0n]);
  on.done({
    title: 'You issued yTBILL, a classic Stellar asset',
    detail: 'approval required, revocable, clawback enabled: the flags of a regulated fund',
    hash,
  });

  on.start('Deploying a vault for it, priced by the tTBILL feeds');
  const vault = await openVault(issuer, lp, token);
  const vaultId = address(vault.value);
  on.done({ title: 'Your vault is live, funded by an LP with 1,000 tUSDC', detail: `${vault.value}, priced by the tTBILL feeds`, hash: vault.hash });

  on.start('A holder redeems 500 of your tokens');
  const redeemed = await invoke<bigint>(holder, vault.value, 'redeem', holderId, i128(500n * ONE), i128(0n));
  on.done({ title: `Holder paid ${money(redeemed.value)} tUSDC`, detail: 'the vault now holds 500 of your tokens', hash: redeemed.hash });

  on.start('You claw 200 of them back');
  const clawback = await invoke(issuer, token, 'clawback', vaultId, i128(200n * ONE));
  on.done({ title: 'You took 200 tokens out of the vault', detail: 'nobody asked the vault', hash: clawback.hash });

  on.start('You freeze the vault');
  const freeze = await invoke(issuer, token, 'set_authorized', vaultId, no);
  on.done({ title: 'You froze the other 300', detail: 'your token can no longer leave the vault', hash: freeze.hash });

  on.start('The LP leaves anyway');
  const shares = await simulateCall<bigint>(vault.value, 'shares_of', [lpId]);
  const exit = await invoke<[bigint, bigint]>(lp, vault.value, 'withdraw_pro_rata', lpId, i128(shares));
  const claim = await simulateCall<bigint>(vault.value, 'claim_of', [lpId]);
  on.done({
    title: `The LP was paid ${money(exit.value[0])} tUSDC. You could not stop it`,
    detail: `that is all the cash; its ${money(claim)} frozen tokens stay in its name, and your clawback is booked as a loss`,
    hash: exit.hash,
    highlight: true,
  });
  return exit.value[0];
}

/** Runs a call the contract must refuse, and returns the number of its error. */
async function refusal(contract: string, method: string, ...args: xdr.ScVal[]): Promise<number> {
  const answer = await simulateCall<unknown>(contract, method, args).then(() => null, String);
  const code = answer && CONTRACT_ERROR.exec(answer)?.[1];
  if (!code) throw new Error(answer ?? `${method} went through: the guard believed the lie`);
  return Number(code);
}

/**
 * The insider: the visitor holds the keys of all three price providers and is the admin of the
 * guard and of the vault. Every feed then tells the same lie, so no median and no spread can
 * notice. Only the daily limit can, and no role can lift it.
 */
export async function insiderJourney(on: Progress): Promise<bigint> {
  const { clearexit_vault, live_guard, oracle_guard, feed_a } = DEPLOYMENT.contracts;
  const PRICE_MOVED_TOO_FAST = 10; // OracleError
  const ORACLE_UNAVAILABLE = 20; // VaultError
  const xlm = Asset.native().contractId(NETWORK_PASSPHRASE);
  const asset = xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Stellar'), address(xlm)]);
  const base = xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Stellar'), address(TUSDC)]);

  on.start('Opening your three price providers, and an LP');
  const [you, second, third, lp] = await Promise.all([1, 2, 3, 4].map(throwawayAccount));
  const [me, lpId] = [you, lp].map((k) => address(k.publicKey()));
  const live = await simulateCall<{ median_price: bigint }>(live_guard.contract_id, 'get_safe_price').catch(() => null);
  const honest = live?.median_price ?? 2_500_000n;
  const publish = async (operator: Keypair, feed: string, price: bigint) => {
    const { closeTime } = (await server.getLatestLedger()) as unknown as { closeTime: string };
    return invoke(operator, feed, 'set_price', address(operator.publicKey()), asset, i128(price), u64(BigInt(closeTime)));
  };
  const operators = [you, second, third];
  const [feeds] = await Promise.all([
    Promise.all(operators.map(async (operator) => {
      const id = address(operator.publicKey());
      const feed = await deploy(operator, feed_a.wasm_hash, id, id, u32(7), base);
      await publish(operator, feed.value, honest);
      return feed;
    })),
    faucet(lp, [TUSDC, 1000n * ONE]),
  ]);
  on.done({
    title: `Your three feeds agree: 1 XLM is $${formatUnits(honest, 7, 4)}`,
    detail: live ? 'the live price, from Reflector' : 'a round number: Reflector is not answering right now',
    hash: feeds[0].hash,
  });

  on.start('Deploying a guard and a vault, with you as the admin of both');
  const guard = await deploy(
    you, oracle_guard.wasm_hash, me, asset, xdr.ScVal.scvVec(feeds.map((f) => address(f.value))),
    u32(2), u64(3600n), u32(200), u32(2000),
  );
  const vault = await deploy(
    lp, clearexit_vault.wasm_hash, me, address(xlm), address(TUSDC), address(guard.value),
    u32(25), u32(500), u32(1000), u64(86_400n),
  );
  await invoke(lp, vault.value, 'deposit_usdc', lpId, i128(1000n * ONE));
  on.done({
    title: 'A vault for XLM is live, and an LP put 1,000 tUSDC in it',
    detail: `${vault.value}; its price may move 20% a day`,
    hash: vault.hash,
  });

  const everyFeedSays = (price: bigint) => Promise.all(operators.map((operator, i) => publish(operator, feeds[i].value, price)));
  const lot = 50n * ONE / honest; // about 50 dollars of XLM
  const small = i128(lot * ONE);
  await faucet(you, [TUSDC, 100n * ONE]); // cash of your own, to buy back with
  on.start(`A small lie first: every feed 15% up, and you sell ${lot} XLM`);
  await everyFeedSays((honest * 115n) / 100n);
  const sold = await invoke<bigint>(you, vault.value, 'redeem', me, small, i128(0n));
  on.start('Every feed 15% down, and you buy them back');
  await everyFeedSays((honest * 85n) / 100n);
  const back = await invoke<bigint>(you, vault.value, 'settle_rwa', me, small, i128(sold.value * 2n));
  if (back.value <= sold.value) throw new Error('Going up and down with the feeds paid');
  on.done({
    title: `You sold high, bought back low, and lost ${formatUnits(back.value - sold.value, 7, 4)} tUSDC`,
    detail: 'inside a day the vault buys at the lower and sells at the higher of your price and the one the day started with',
    hash: back.hash,
  });

  const lie = honest * 10n;
  on.start('A big one: all three of your feeds say ten times the price');
  const [told] = await everyFeedSays(lie);
  on.done({
    title: `Your three feeds now say $${formatUnits(lie, 7, 4)}, ten times more`,
    detail: 'they agree perfectly, so a median and a spread check both pass',
    hash: told.hash,
  });

  const xlms = 880n * ONE / lie; // worth 880 at the false price: nearly all the vault may pay out
  on.start(`Selling the vault ${xlms} XLM at your price`);
  const byVault = await refusal(vault.value, 'redeem', me, i128(xlms * ONE), i128(0n));
  const byGuard = await refusal(guard.value, 'get_safe_price');
  if (byVault !== ORACLE_UNAVAILABLE || byGuard !== PRICE_MOVED_TOO_FAST) {
    throw new Error(`Refused, but for another reason: vault error ${byVault}, guard error ${byGuard}`);
  }
  on.done({
    title: 'Refused: PriceMovedTooFast',
    detail: `you wanted ${money(xlms * lie)} tUSDC for XLM worth ${money(xlms * honest)}`,
    highlight: true,
  });

  on.start('Overruling the guard, as its admin');
  const trip = await invoke(lp, guard.value, 'evaluate_and_trip');
  const reset = await refusal(guard.value, 'reset_circuit_breaker');
  if (reset !== PRICE_MOVED_TOO_FAST) throw new Error(`The reset was refused for another reason: guard error ${reset}`);
  on.done({
    title: 'The LP trips the breaker, and you cannot reset it',
    detail: 'anyone may trip it on a bad price; the admin can reset it only on a good one',
    hash: trip.hash,
  });

  on.start('The LP leaves');
  const shares = await simulateCall<bigint>(vault.value, 'shares_of', [lpId]);
  const exit = await invoke<[bigint, bigint]>(lp, vault.value, 'withdraw_pro_rata', lpId, i128(shares));
  on.done({
    title: `The LP was paid ${money(exit.value[0])} tUSDC. Your lie earned nothing`,
    detail: 'leaving never asks for a price, so no feed can stop it',
    hash: exit.hash,
    highlight: true,
  });
  return exit.value[0];
}

/**
 * The lender of a repo whose borrower disappears. The fund's issuer approves the borrower and its
 * repo account, and never hears of the lender, who is paid in dollars all the same.
 */
export async function lenderJourney(on: Progress): Promise<bigint> {
  const NOT_DUE_YET = 8; // RepoError
  const SECONDS = 20n;

  on.start('Opening four accounts: you, the lender; a borrower; an issuer; an LP');
  const [you, borrower, issuer, lp] = await Promise.all([1, 2, 3, 4].map(throwawayAccount));
  const [me, borrowerId] = [you, borrower].map((k) => address(k.publicKey()));
  on.done({ title: 'You are the lender, with cash and no approval from any issuer', detail: you.publicKey() });

  on.start('An issuer creates a fund, and gives 500 shares to the borrower');
  const cash = 500n * ONE;
  const { token, hash } = await issueFund(issuer, borrower, [you, cash], [borrower, 0n], [lp, 1000n * ONE]);
  on.done({
    title: 'The borrower holds 500 yTBILL, a fund only approved accounts may hold',
    detail: 'approval required, revocable, clawback enabled',
    hash,
  });

  on.start('Opening a vault for the fund, and the borrower’s repo account');
  const vault = await openVault(issuer, lp, token);
  const repo = await deploy(borrower, REPO.contracts.repo.wasm_hash, borrowerId, address(vault.value));
  await invoke(issuer, token, 'set_authorized', address(repo.value), yes);
  on.done({
    title: 'The repo account is open, and approved by the issuer',
    detail: `${repo.value}: one more account of a client the issuer already knows`,
    hash: repo.hash,
  });

  on.start('The borrower offers 500 yTBILL for 500 tUSDC');
  const owed = cash + ONE / 50n;
  const terms = nativeToScVal({ collateral: 500n * ONE, cash, repurchase: owed, term: SECONDS }, {
    type: {
      collateral: ['symbol', 'i128'], cash: ['symbol', 'i128'], repurchase: ['symbol', 'i128'], term: ['symbol', 'u64'],
    },
  });
  const offer = await invoke(borrower, repo.value, 'offer', terms);
  on.done({ title: `On offer: 500 yTBILL for 500 tUSDC, ${money(owed)} back in ${SECONDS} seconds`, hash: offer.hash });

  on.start('You lend');
  const lent = await invoke<bigint>(you, repo.value, 'lend', me, terms);
  on.done({
    title: 'Your 500 tUSDC went straight to the borrower',
    detail: 'you signed these exact terms: with any other the call fails',
    hash: lent.hash,
  });

  on.start(`Nobody repays. Waiting for the ${SECONDS} seconds to pass`);
  const settle = [i128(500n * ONE), i128(owed)];
  for (let i = 0; ; i++) {
    const early = await simulateCall<unknown>(repo.value, 'settle', settle).then(() => null, String);
    if (!early) break;
    if (Number(CONTRACT_ERROR.exec(early)?.[1]) !== NOT_DUE_YET || i === 40) throw new Error(early);
    await wait(2000);
  }
  on.start('You ask for your money');
  const paid = await invoke<bigint>(you, repo.value, 'settle', ...settle);
  on.done({
    title: `You were paid ${money(paid.value)} tUSDC, and never touched a share`,
    detail: 'the shares went to the vault, the dollars to you, and what was left over to the borrower, in one transaction',
    hash: paid.hash,
    highlight: true,
  });
  return paid.value;
}
