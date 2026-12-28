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
import { DEPLOYMENT, NETWORK_PASSPHRASE, formatUnits, server, simulateCall, simulatePreviewRedeem } from './stellar.ts';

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

function invoke<T>(account: Keypair, contract: string, method: string, ...args: xdr.ScVal[]) {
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
    return invoke<bigint>(account, VAULT, 'settle_rwa', me, i128(amount), i128(cost));
  };

  let quote = await simulatePreviewRedeem(units);
  if (quote.oracle_price === 0n) throw new Error('The oracle has no safe price right now, so the vault refuses to redeem.');
  const refillFirst = !quote.executable;
  if (refillFirst) {
    on.start('The vault is at its reserve floor: a desk refills it first');
    const refill = await desk();
    on.done({ title: 'Desk refilled the vault', detail: `${money(refill.value)} tUSDC in`, hash: refill.hash });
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
    on.done({ title: 'Desk refilled the vault', detail: `${money(refill.value)} tUSDC in`, hash: refill.hash });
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
    detail: `${units}.00 in, ${money(total)} out: the difference is the 0.25% redemption fee on the claim`,
    hash: sold.hash,
    highlight: true,
  });
  return total;
}

/**
 * The issuer: a real one. The visitor issues a classic Stellar asset with clawback on and gets a
 * vault for it, priced by the tTBILL feeds, then takes 40% of the vault's tokens back and freezes
 * the rest. The LP was never approved, and the issuer is even the vault's admin: still, nothing it
 * can do keeps the cash from the LP.
 */
export async function issuerJourney(on: Progress): Promise<bigint> {
  const { clearexit_vault, oracle_guard } = DEPLOYMENT.contracts;
  const u32 = (v: number) => nativeToScVal(v, { type: 'u32' });
  const yes = xdr.ScVal.scvBool(true);
  const no = xdr.ScVal.scvBool(false);

  on.start('Opening three accounts: you, the issuer; an LP; a holder');
  const [issuer, lp, holder] = await Promise.all([throwawayAccount(), throwawayAccount(), throwawayAccount()]);
  const [issuerId, lpId, holderId] = [issuer, lp, holder].map((k) => address(k.publicKey()));
  on.done({ title: 'You are the issuer, with your own keys', detail: issuer.publicKey() });

  on.start('Issuing your own Stellar asset, with clawback on');
  const asset = new Asset('yTBILL', issuer.publicKey());
  const token = asset.contractId(NETWORK_PASSPHRASE);
  const [issued] = await Promise.all([
    (async () => {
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
    })(),
    faucet(lp, [TUSDC, 1000n * ONE]),
  ]);
  on.done({
    title: 'You issued yTBILL, a classic Stellar asset',
    detail: 'approval required, revocable, clawback enabled: the flags of a regulated fund',
    hash: issued.hash,
  });

  on.start('Deploying a vault for it, priced by the tTBILL feeds');
  const vault = await deploy(
    lp, clearexit_vault.wasm_hash, issuerId, address(token), address(TUSDC), address(oracle_guard.contract_id),
    u32(25), u32(500), u32(1000), nativeToScVal(86_400n, { type: 'u64' }),
  );
  const vaultId = address(vault.value);
  await Promise.all([
    invoke(issuer, token, 'set_authorized', vaultId, yes),
    invoke(lp, vault.value, 'deposit_usdc', lpId, i128(1000n * ONE)),
    faucet(holder, [TUSDC, 0n]),
  ]);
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
