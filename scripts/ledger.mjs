// What every deployment script does to Testnet: encode arguments, send a transaction and keep its
// proof, read a contract, and record the error a call is refused with.
import { createRequire } from 'node:module';
import { patient } from '../web/src/lib/patient.ts';

export const sdk = createRequire(import.meta.url)('../web/node_modules/@stellar/stellar-sdk');
const { Account, BASE_FEE, Contract, Keypair, Networks, TransactionBuilder, nativeToScVal, rpc, scValToNative, xdr } = sdk;

export const RPC_URL = 'https://soroban-testnet.stellar.org';
export const EXPLORER = 'https://stellar.expert/explorer/testnet';
export const PASSPHRASE = Networks.TESTNET;
export const ONE = 10_000_000n;
const MAX_FEE = '1000000'; // a bid of 0.1 test XLM, so a busy Testnet does not stall the run

export const server = patient(new rpc.Server(RPC_URL));
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// --- argument encoding
export const addr = (a) => nativeToScVal(a, { type: 'address' });
export const i128 = (v) => nativeToScVal(BigInt(v), { type: 'i128' });
export const u64 = (v) => nativeToScVal(BigInt(v), { type: 'u64' });
export const u32 = (v) => nativeToScVal(v, { type: 'u32' });
export const bool = (v) => xdr.ScVal.scvBool(v);
export const vec = (v) => xdr.ScVal.scvVec(v);
export const other = (s) => vec([xdr.ScVal.scvSymbol('Other'), xdr.ScVal.scvSymbol(s)]);
export const muxed = (g, id) =>
  xdr.ScVal.scvAddress(
    xdr.ScAddress.scAddressTypeMuxedAccount(
      new xdr.MuxedEd25519Account({
        id: xdr.Uint64.fromString(String(id)),
        ed25519: Keypair.fromPublicKey(g).rawPublicKey(),
      }),
    ),
  );

export async function fund(kp) {
  for (let i = 0; i < 5; i++) {
    const res = await fetch(`https://friendbot.stellar.org/?addr=${kp.publicKey()}`).catch(() => null);
    if (res?.ok || res?.status === 400) return; // 400: already funded
    await sleep(2000 * (i + 1));
  }
  throw new Error(`friendbot did not fund ${kp.publicKey()}`);
}

export async function submit(label, signer, operation, note) {
  const source = await server.getAccount(signer.publicKey());
  const built = new TransactionBuilder(source, { fee: MAX_FEE, networkPassphrase: PASSPHRASE })
    .addOperation(operation)
    .setTimeout(120)
    .build();
  const contractCall = operation.body().switch().name === 'invokeHostFunction';
  const tx = contractCall ? await server.prepareTransaction(built) : built;
  tx.sign(signer);
  let sent = await server.sendTransaction(tx);
  for (let i = 0; i < 10 && sent.status === 'TRY_AGAIN_LATER'; i++) {
    await sleep(3000);
    sent = await server.sendTransaction(tx);
  }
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

export const call = (id, method, args) => new Contract(id).call(method, ...args);

async function view(id, method, args = []) {
  const account = new Account(Keypair.random().publicKey(), '0'); // only simulated, so anybody will do
  const tx = new TransactionBuilder(account, { fee: BASE_FEE, networkPassphrase: PASSPHRASE })
    .addOperation(call(id, method, args))
    .setTimeout(30)
    .build();
  return server.simulateTransaction(tx);
}

export async function read(id, method, args) {
  const sim = await view(id, method, args);
  if (rpc.Api.isSimulationError(sim)) throw new Error(`${method}: ${sim.error}`);
  return scValToNative(sim.result.retval);
}

/** Asks every few seconds, for up to an hour, until the network would accept the call. */
export async function untilAccepted(id, method, args, onRefusal = () => {}) {
  for (const start = Date.now(); Date.now() - start < 3_600_000; await sleep(4000)) {
    try {
      return await read(id, method, args);
    } catch (e) {
      onRefusal(/Error\(Contract, #\d+\)/.exec(e.message)?.[0] ?? e.message);
    }
  }
  throw new Error(`${method} was still refused after an hour`);
}

/** Blend's own request numbers, and the arguments of `submit` for an account acting for itself. */
export const BLEND_REQUEST = { supplyCollateral: 2, withdrawCollateral: 3, borrow: 4, repay: 5 };
export const blendSubmit = (who, requests) => [addr(who), addr(who), addr(who), vec(requests.map(([type, asset, amount]) =>
  nativeToScVal({ address: asset, amount, request_type: type }, {
    type: { address: ['symbol', 'address'], amount: ['symbol', 'i128'], request_type: ['symbol', 'u32'] },
  })))];

/** The contract error a call is refused with. Refused calls never reach the ledger. */
export async function refusal(id, method, args, expected) {
  const sim = await view(id, method, args);
  const error = /Error\(Contract, #\d+\)/.exec(sim.error ?? '')?.[0];
  if (error !== `Error(Contract, #${expected})`) {
    throw new Error(`${method} should fail with #${expected}, got ${sim.error ?? 'success'}`);
  }
  return `HostError: ${error}`;
}
