// Redeem a tokenized fund from your own app. The client is built from the contract on the ledger, so
// there is nothing to generate and no ABI to copy.
//
//   npm ci --prefix web && node examples/redeem.mjs
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { patient } from '../web/src/lib/patient.ts';

const { Account, Keypair, MuxedAccount, contract, rpc } = createRequire(import.meta.url)('../web/node_modules/@stellar/stellar-sdk');
const { contracts, accounts, network } = JSON.parse(readFileSync(new URL('../deployment/testnet.json', import.meta.url)));
const ONE = 10_000_000n;

// A throwaway account stands in for your user. Yours signs with a wallet instead.
const user = Keypair.random();
const from = user.publicKey();
for (let i = 0; i < 5 && !(await fetch(`https://friendbot.stellar.org/?addr=${from}`).catch(() => null))?.ok; i++);

const server = patient(new rpc.Server(network.rpc_url)); // the public one is busy at times: ask again

const connect = (name) => contract.Client.from({
  contractId: contracts[name].contract_id,
  rpcUrl: network.rpc_url,
  server,
  networkPassphrase: network.network_passphrase,
  publicKey: from,
  ...contract.basicNodeSigner(user, network.network_passphrase),
});
const [vault, issuer] = await Promise.all([connect('clearexit_vault'), connect('test_issuer')]);

const rwa_amount = 10n * ONE;
await (await issuer.faucet({ to: from, grants: [[contracts.tTBILL.contract_id, rwa_amount]] })).signAndSend();

const quote = (await vault.preview_redeem({ rwa_amount })).result.unwrap();
if (!quote.executable) throw new Error('the vault would refuse this now: too little cash, or no safe price');

// Client 42001 of a custodian. Any G… or C… address works too, with vault.redeem.
const to = new MuxedAccount(new Account(accounts['clearexit-custodian'], '0'), '42001').accountId();
const redemption = await vault.redeem_muxed({ from, to, rwa_amount, min_usdc_out: (quote.net_usdc * 995n) / 1000n });
const sent = await redemption.signAndSend();
console.log(`${Number(sent.result.unwrap()) / 1e7} tUSDC paid: ${network.explorer}/tx/${sent.getTransactionResponse.txHash}`);
