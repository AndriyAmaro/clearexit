// ClearExit feed refresh for the independent (v2) deployment.
// Republishes the same prices with a current timestamp, restarting the 7-day
// freshness window. Signs with the project updater key, which lives OUTSIDE
// the repo (default ~/.clearexit-keys/testnet-v2.json, override with
// CLEAREXIT_KEYS). Never print or commit that file.
//
//   node tools/refresh_feeds.mjs
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const SDK=require(new URL('../web/node_modules/@stellar/stellar-sdk', import.meta.url).pathname);
const {Keypair,Account,Contract,Networks,TransactionBuilder,xdr,rpc,nativeToScVal,scValToNative}=SDK;
const {AssembledTransaction,basicNodeSigner}=SDK.contract;
const fs=require('fs');
const KEYS_PATH=process.env.CLEAREXIT_KEYS || (process.env.HOME+'/.clearexit-keys/testnet-v2.json');
const keys=JSON.parse(fs.readFileSync(KEYS_PATH,'utf8'));
const dep=JSON.parse(fs.readFileSync(new URL('../deployment/testnet-v2.json', import.meta.url),'utf8'));
const updater=Keypair.fromSecret(keys['clearexit-updater']);
const PASS=Networks.TESTNET;
const addr=(pk)=>nativeToScVal(pk,{type:'address'});
const i128=(v)=>nativeToScVal(BigInt(v),{type:'i128'});
const u64=(v)=>nativeToScVal(BigInt(v),{type:'u64'});
const assetOther=(s)=>xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Other'),xdr.ScVal.scvSymbol(s)]);
async function invoke(kp,cid,method,args,label){
 const tx=await AssembledTransaction.build({method,args,contractId:cid,networkPassphrase:PASS,rpcUrl:'https://soroban-testnet.stellar.org',signTransaction:basicNodeSigner(kp,PASS).signTransaction,signAuthEntry:basicNodeSigner(kp,PASS).signAuthEntry,publicKey:kp.publicKey(),fee:'100000',parseResultXdr:(s)=>scValToNative(s)});
 const sent=await tx.signAndSend(); console.log(label,'ok');
}
(async()=>{
 const ts=Math.floor(Date.now()/1000);
 const feeds=[[dep.contracts.feed_a.contract_id,'10425000'],[dep.contracts.feed_b.contract_id,'104251000'],[dep.contracts.feed_c.contract_id,'104249000000000']];
 for(const [id,price] of feeds) await invoke(updater,id,'set_price',[addr(updater.publicKey()),assetOther('tTBILL'),i128(price),u64(ts)],'refresh '+id.slice(0,8));
 // verify age via guard-safe read on main stack pattern: simulate get_safe_price on v2 guard
 const server=new rpc.Server('https://soroban-testnet.stellar.org');
 const a=new Account(updater.publicKey(),'0'); const c=new Contract(dep.contracts.oracle_guard.contract_id);
 const tx=new TransactionBuilder(a,{fee:'100',networkPassphrase:PASS}).addOperation(c.call('get_safe_price')).setTimeout(30).build();
 const s=await server.simulateTransaction(tx); const v=scValToNative(s.result.retval);
 console.log('v2 guard median',String(v.median_price),'spread',v.spread_bps,'fresh',v.fresh_feeds+'/'+v.total_feeds);
})().catch(e=>{console.error('FATAL',e.message); process.exit(1);});
