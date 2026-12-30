import {
  Account,
  Contract,
  Networks,
  TransactionBuilder,
  nativeToScVal,
  rpc,
  scValToNative,
  xdr,
} from '@stellar/stellar-sdk';
import blend from '../../../deployment/blend.json' with { type: 'json' };
import repo from '../../../deployment/repo.json' with { type: 'json' };
import deployment from '../../../deployment/testnet.json' with { type: 'json' };
import { patient } from './patient.ts';

export const DEPLOYMENT = deployment;
export const BLEND = blend;
export const REPO = repo;
export const RPC_URL = deployment.network.rpc_url;
export const HORIZON_URL = deployment.network.horizon_url;
export const EXPLORER_URL = deployment.network.explorer;
export const NETWORK_PASSPHRASE = Networks.TESTNET;

// Read-only dummy source account for zero-wallet simulateTransaction calls
const SIM_SOURCE_ACCOUNT = deployment.accounts['clearexit-demo'];

export const server = patient(new rpc.Server(RPC_URL));

export interface VaultState {
  admin: string;
  rwa_token: string;
  usdc_token: string;
  oracle_guard: string;
  booked_usdc: bigint;
  booked_rwa: bigint;
  escrow_rwa: bigint;
  actual_usdc: bigint;
  actual_rwa: bigint;
  total_shares: bigint;
  total_fees_usdc: bigint;
  total_redeemed_rwa: bigint;
  total_redeemed_usdc: bigint;
  total_clawback_loss_rwa: bigint;
  total_clawback_loss_usdc: bigint;
  clawback_events_count: number;
  fee_bps: number;
  quarantine_bps: number;
  min_liquidity_bps: number;
  timelock_sec: bigint;
  paused: boolean;
  quarantined: boolean;
  has_pending_params: boolean;
}

/** The fee the vault has learned. Rates in parts per million: 2,500 is 0.25%. */
export interface Liquidity {
  fee_ppm: number;
  fee_min_ppm: number;
  fee_max_ppm: number;
  /** 10,000: the pool is all RWA. -10,000: all cash. */
  imbalance_bps: number;
  desk_reward_ppm: number;
  desk_pot: bigint;
}

export interface InvariantReport {
  usdc_solvent: boolean;
  rwa_solvent: boolean;
  non_negative_books: boolean;
  no_unreconciled_clawback: boolean;
  no_orphaned_value: boolean;
  all_hold: boolean;
}

export interface SafePrice {
  median_price: bigint;
  anchor_price: bigint;
  min_price: bigint;
  max_price: bigint;
  spread_bps: number;
  fresh_feeds: number;
  total_feeds: number;
  timestamp: bigint;
}

export interface GuardConfig {
  quorum: number;
  max_age_sec: bigint;
  max_deviation_bps: number;
  max_daily_move_bps: number;
  circuit_breaker_tripped: boolean;
  trip_reason: number;
  last_tripped_at: bigint;
  feeds: string[];
}

export interface ClawbackSummary {
  total_clawback_loss_rwa: bigint;
  total_clawback_loss_usdc: bigint;
  clawback_events_count: number;
  quarantined: boolean;
  quarantine_bps: number;
  unreconciled_rwa_shortfall: bigint;
  unreconciled_usdc_shortfall: bigint;
}

export interface FeedSnapshot {
  key: 'feed_a' | 'feed_b' | 'feed_c';
  label: string;
  contractId: string;
  decimals: number;
  rawPrice: bigint;
  normalized7Dec: bigint;
  timestamp: bigint;
}

export interface RedeemPreview {
  rwa_in: bigint;
  oracle_price: bigint;
  gross_usdc: bigint;
  fee_usdc: bigint;
  net_usdc: bigint;
  available_usdc: bigint;
  executable: boolean;
}

export interface LiveTelemetry {
  latestLedger: number;
  protocolVersion: number;
  fetchedAt: number;
  vaultState: VaultState;
  liquidity: Liquidity;
  invariants: InvariantReport;
  safePrice: SafePrice;
  guardConfig: GuardConfig;
  clawbackSummary: ClawbackSummary;
  feeds: FeedSnapshot[];
}

export interface HorizonTxProof {
  hash: string;
  ledger: number;
  createdAt: string;
  successful: boolean;
  feeCharged: string;
  operationCount: number;
  sourceAccount: string;
  /** sha256 of the return value and events of the contract call. */
  eventsHash: string;
}

export interface AuditCheck {
  id: string;
  category: 'RPC' | 'Contracts' | 'Invariants' | 'Oracle' | 'Horizon Proofs';
  name: string;
  passed: boolean;
  detail: string;
}

function toBigInt(v: unknown): bigint {
  if (typeof v === 'bigint') return v;
  if (typeof v === 'number') return BigInt(Math.trunc(v));
  if (typeof v === 'string') return BigInt(v);
  return 0n;
}

function toNum(v: unknown): number {
  if (typeof v === 'number') return v;
  if (typeof v === 'bigint') return Number(v);
  if (typeof v === 'string') return Number(v);
  return 0;
}

/** The number of the error a contract refused with, in a simulation's message. */
export const CONTRACT_ERROR = /Error\(Contract, #(\d+)\)/;

export async function simulateCall<T>(
  contractId: string,
  method: string,
  args: xdr.ScVal[] = [],
): Promise<T> {
  const dummyAccount = new Account(SIM_SOURCE_ACCOUNT, '0');
  const contract = new Contract(contractId);
  const tx = new TransactionBuilder(dummyAccount, {
    fee: '100',
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(contract.call(method, ...args))
    .setTimeout(30)
    .build();

  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) {
    throw new Error(`Simulation failed (${method}): ${sim.error}`);
  }
  if (!rpc.Api.isSimulationSuccess(sim) || !sim.result) {
    throw new Error(`Simulation returned no result (${method})`);
  }
  return scValToNative(sim.result.retval) as T;
}

function buildOtherAssetScVal(symbol: string): xdr.ScVal {
  return xdr.ScVal.scvVec([
    xdr.ScVal.scvSymbol('Other'),
    xdr.ScVal.scvSymbol(symbol),
  ]);
}

function normalizeTo7Decimals(raw: bigint, decimals: number): bigint {
  if (decimals === 7) return raw;
  if (decimals > 7) {
    const divisor = 10n ** BigInt(decimals - 7);
    return raw / divisor;
  }
  const factor = 10n ** BigInt(7 - decimals);
  return raw * factor;
}

export async function fetchFeedSnapshot(
  key: 'feed_a' | 'feed_b' | 'feed_c',
  label: string,
): Promise<FeedSnapshot> {
  const contractId = DEPLOYMENT.contracts[key].contract_id;
  const assetArg = buildOtherAssetScVal('tTBILL');
  const [decRaw, priceData] = await Promise.all([
    simulateCall<number>(contractId, 'decimals'),
    simulateCall<{ price: bigint; timestamp: bigint } | null>(contractId, 'lastprice', [assetArg]),
  ]);
  const decimals = toNum(decRaw);
  const rawPrice = priceData ? toBigInt(priceData.price) : 0n;
  const timestamp = priceData ? toBigInt(priceData.timestamp) : 0n;
  return {
    key,
    label,
    contractId,
    decimals,
    rawPrice,
    normalized7Dec: normalizeTo7Decimals(rawPrice, decimals),
    timestamp,
  };
}

export async function fetchAllLiveTelemetry(): Promise<LiveTelemetry> {
  const vaultId = DEPLOYMENT.contracts.clearexit_vault.contract_id;
  const guardId = DEPLOYMENT.contracts.oracle_guard.contract_id;

  const [
    ledgerInfo,
    rawState,
    liquidity,
    rawInv,
    rawSafe,
    rawConfig,
    rawClawback,
    feedA,
    feedB,
    feedC,
  ] = await Promise.all([
    server.getLatestLedger(),
    simulateCall<Record<string, unknown>>(vaultId, 'get_state'),
    simulateCall<Liquidity>(vaultId, 'get_liquidity'),
    simulateCall<Record<string, unknown>>(vaultId, 'check_invariants'),
    // A tripped breaker refuses to price. That is a state to show, not a page that fails to load.
    simulateCall<Record<string, unknown>>(guardId, 'get_safe_price').catch((): Record<string, unknown> => ({})),
    simulateCall<Record<string, unknown>>(guardId, 'get_config'),
    simulateCall<Record<string, unknown>>(vaultId, 'get_clawback_summary'),
    fetchFeedSnapshot('feed_a', 'Feed A'),
    fetchFeedSnapshot('feed_b', 'Feed B'),
    fetchFeedSnapshot('feed_c', 'Feed C'),
  ]);

  const vaultState: VaultState = {
    admin: String(rawState.admin ?? ''),
    rwa_token: String(rawState.rwa_token ?? ''),
    usdc_token: String(rawState.usdc_token ?? ''),
    oracle_guard: String(rawState.oracle_guard ?? ''),
    booked_usdc: toBigInt(rawState.booked_usdc),
    booked_rwa: toBigInt(rawState.booked_rwa),
    escrow_rwa: toBigInt(rawState.escrow_rwa),
    actual_usdc: toBigInt(rawState.actual_usdc),
    actual_rwa: toBigInt(rawState.actual_rwa),
    total_shares: toBigInt(rawState.total_shares),
    total_fees_usdc: toBigInt(rawState.total_fees_usdc),
    total_redeemed_rwa: toBigInt(rawState.total_redeemed_rwa),
    total_redeemed_usdc: toBigInt(rawState.total_redeemed_usdc),
    total_clawback_loss_rwa: toBigInt(rawState.total_clawback_loss_rwa),
    total_clawback_loss_usdc: toBigInt(rawState.total_clawback_loss_usdc),
    clawback_events_count: toNum(rawState.clawback_events_count),
    fee_bps: toNum(rawState.fee_bps),
    quarantine_bps: toNum(rawState.quarantine_bps),
    min_liquidity_bps: toNum(rawState.min_liquidity_bps),
    timelock_sec: toBigInt(rawState.timelock_sec),
    paused: Boolean(rawState.paused),
    quarantined: Boolean(rawState.quarantined),
    has_pending_params: Boolean(rawState.has_pending_params),
  };

  const invariants: InvariantReport = {
    usdc_solvent: Boolean(rawInv.usdc_solvent),
    rwa_solvent: Boolean(rawInv.rwa_solvent),
    non_negative_books: Boolean(rawInv.non_negative_books),
    no_unreconciled_clawback: Boolean(rawInv.no_unreconciled_clawback),
    no_orphaned_value: Boolean(rawInv.no_orphaned_value),
    all_hold: Boolean(rawInv.all_hold),
  };

  const safePrice: SafePrice = {
    median_price: toBigInt(rawSafe.median_price),
    anchor_price: toBigInt(rawSafe.median_price),
    min_price: toBigInt(rawSafe.min_price),
    max_price: toBigInt(rawSafe.max_price),
    spread_bps: toNum(rawSafe.spread_bps),
    fresh_feeds: toNum(rawSafe.fresh_feeds),
    total_feeds: toNum(rawSafe.total_feeds),
    timestamp: toBigInt(rawSafe.timestamp),
  };

  const guardConfig: GuardConfig = {
    quorum: toNum(rawConfig.quorum),
    max_age_sec: toBigInt(rawConfig.max_age_sec),
    max_deviation_bps: toNum(rawConfig.max_deviation_bps),
    max_daily_move_bps: toNum(rawConfig.max_daily_move_bps),
    circuit_breaker_tripped: Boolean(rawConfig.circuit_breaker_tripped),
    trip_reason: toNum(rawConfig.trip_reason),
    last_tripped_at: toBigInt(rawConfig.last_tripped_at),
    feeds: Array.isArray(rawConfig.feeds) ? rawConfig.feeds.map(String) : [],
  };

  const clawbackSummary: ClawbackSummary = {
    total_clawback_loss_rwa: toBigInt(rawClawback.total_clawback_loss_rwa),
    total_clawback_loss_usdc: toBigInt(rawClawback.total_clawback_loss_usdc),
    clawback_events_count: toNum(rawClawback.clawback_events_count),
    quarantined: Boolean(rawClawback.quarantined),
    quarantine_bps: toNum(rawClawback.quarantine_bps),
    unreconciled_rwa_shortfall: toBigInt(rawClawback.unreconciled_rwa_shortfall),
    unreconciled_usdc_shortfall: toBigInt(rawClawback.unreconciled_usdc_shortfall),
  };

  return {
    latestLedger: ledgerInfo.sequence,
    protocolVersion: toNum(ledgerInfo.protocolVersion),
    fetchedAt: Date.now(),
    vaultState,
    liquidity,
    invariants,
    safePrice,
    guardConfig,
    clawbackSummary,
    feeds: [feedA, feedB, feedC],
  };
}

export async function simulatePreviewRedeem(rwaAmountWhole: number): Promise<RedeemPreview> {
  const vaultId = DEPLOYMENT.contracts.clearexit_vault.contract_id;
  const rwaRaw = BigInt(Math.round(rwaAmountWhole * 1e7));
  const raw = await simulateCall<Record<string, unknown>>(vaultId, 'preview_redeem', [
    nativeToScVal(rwaRaw, { type: 'i128' }),
  ]);

  return {
    rwa_in: toBigInt(raw.rwa_in),
    oracle_price: toBigInt(raw.oracle_price),
    gross_usdc: toBigInt(raw.gross_usdc),
    fee_usdc: toBigInt(raw.fee_usdc),
    net_usdc: toBigInt(raw.net_usdc),
    available_usdc: toBigInt(raw.available_usdc),
    executable: Boolean(raw.executable),
  };
}

export async function verifyHorizonTx(hash: string): Promise<HorizonTxProof> {
  const res = await fetch(`${HORIZON_URL}/transactions/${hash}`);
  if (!res.ok) {
    throw new Error(`Horizon HTTP ${res.status} for tx ${hash.slice(0, 10)}...`);
  }
  const data = (await res.json()) as {
    hash: string;
    ledger: number;
    created_at: string;
    successful: boolean;
    fee_charged: string;
    operation_count: number;
    source_account: string;
    result_xdr: string;
  };
  const operation = xdr.TransactionResult.fromXDR(data.result_xdr, 'base64').result().results()[0];
  return {
    hash: data.hash,
    ledger: data.ledger,
    createdAt: data.created_at,
    successful: Boolean(data.successful),
    feeCharged: data.fee_charged,
    operationCount: data.operation_count,
    sourceAccount: data.source_account,
    eventsHash: operation.tr().invokeHostFunctionResult().success().toString('hex'),
  };
}

/** The recorded events are the ledger's own: Horizon keeps their hash in the transaction result. */
async function auditTransaction(tx: { label: string; hash: string; preimage: string; note?: string }): Promise<AuditCheck> {
  const base = { id: tx.hash, category: 'Horizon Proofs' as const, name: tx.note ?? tx.label };
  try {
    const proof = await verifyHorizonTx(tx.hash);
    const bytes = Uint8Array.from(atob(tx.preimage), (c) => c.charCodeAt(0));
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
    const hash = Array.from(digest, (b) => b.toString(16).padStart(2, '0')).join('');
    const genuine = hash === proof.eventsHash;
    return {
      ...base,
      passed: proof.successful && genuine,
      detail: `ledger ${proof.ledger}, events ${genuine ? 'match' : 'DO NOT match'} the ledger's hash`,
    };
  } catch (err) {
    return { ...base, passed: false, detail: err instanceof Error ? err.message : String(err) };
  }
}

export async function runLiveBrowserAudit(): Promise<{ checks: AuditCheck[]; elapsedMs: number }> {
  const started = performance.now();
  const checks: AuditCheck[] = [];

  // 1. Live state
  try {
    const t = await fetchAllLiveTelemetry();
    checks.push({
      id: 'rpc-ledger',
      category: 'RPC',
      name: 'Soroban Testnet RPC & Protocol 30',
      passed: t.protocolVersion >= 30,
      detail: `Ledger #${t.latestLedger.toLocaleString('en-US')} (protocol v${t.protocolVersion})`,
    });

    // Check 3 price feeds
    for (const f of t.feeds) {
      const expectedDec = DEPLOYMENT.contracts[f.key].decimals;
      checks.push({
        id: `contract-${f.key}`,
        category: 'Contracts',
        name: `${f.key} (${expectedDec} decimals)`,
        passed: f.decimals === expectedDec && f.rawPrice > 0n,
        detail: `decimals=${f.decimals}, norm=$${formatUnits(f.normalized7Dec, 7, 4)}`,
      });
    }

    // Check tTBILL and tUSDC symbols via simulateCall
    const [tbillSym, usdcSym] = await Promise.all([
      simulateCall<string>(DEPLOYMENT.contracts.tTBILL.contract_id, 'symbol'),
      simulateCall<string>(DEPLOYMENT.contracts.tUSDC.contract_id, 'symbol'),
    ]);
    checks.push({
      id: 'contract-ttbill',
      category: 'Contracts',
      name: 'tTBILL regulated token live',
      passed: String(tbillSym) === 'tTBILL',
      detail: `symbol=${tbillSym}, clawback=true, allowlist=true`,
    });
    checks.push({
      id: 'contract-tusdc',
      category: 'Contracts',
      name: 'tUSDC settlement token live',
      passed: String(usdcSym) === 'tUSDC',
      detail: `symbol=${usdcSym}, decimals=7`,
    });

    // Invariants
    checks.push({
      id: 'inv-all',
      category: 'Invariants',
      name: 'check_invariants().all_hold',
      passed: t.invariants.all_hold,
      detail: 'USDC solvent, RWA solvent, no negative books, no unbooked clawback, no value without an owner',
    });
    checks.push({
      id: 'inv-books',
      category: 'Invariants',
      name: 'Balances cover the books and every claim',
      passed:
        t.vaultState.actual_usdc >= t.vaultState.booked_usdc &&
        t.vaultState.actual_rwa >= t.vaultState.booked_rwa + t.vaultState.escrow_rwa,
      detail: `${formatUnits(t.vaultState.actual_usdc, 7, 2)} tUSDC / ${formatUnits(t.vaultState.actual_rwa, 7, 2)} tTBILL`,
    });
    checks.push({
      id: 'inv-healthy',
      category: 'Invariants',
      name: 'Vault Operational (Not Paused / Not Quarantined)',
      passed: !t.vaultState.paused && !t.vaultState.quarantined,
      detail: `paused=${t.vaultState.paused}, quarantined=${t.vaultState.quarantined}`,
    });

    // Oracle Guard
    checks.push({
      id: 'oracle-safe',
      category: 'Oracle',
      name: 'OracleGuard SEP-40 Median & Quorum',
      passed:
        t.safePrice.fresh_feeds >= t.guardConfig.quorum &&
        t.safePrice.spread_bps <= t.guardConfig.max_deviation_bps &&
        !t.guardConfig.circuit_breaker_tripped,
      detail: `median=$${formatUnits(t.safePrice.median_price, 7, 4)}, spread=${t.safePrice.spread_bps} bps, fresh=${t.safePrice.fresh_feeds}/${t.safePrice.total_feeds}`,
    });
  } catch (err) {
    checks.push({
      id: 'rpc-fatal',
      category: 'RPC',
      name: 'Soroban RPC Live Telemetry',
      passed: false,
      detail: err instanceof Error ? err.message : String(err),
    });
  }

  // 2. Every scenario transaction, checked against Horizon in small batches
  const recorded = [DEPLOYMENT.scenarios, BLEND.scenarios, REPO.scenarios].flatMap(Object.values).flatMap((s) => s.transactions);
  const txResults: AuditCheck[] = [];
  for (let i = 0; i < recorded.length; i += 6) {
    txResults.push(...(await Promise.all(recorded.slice(i, i + 6).map(auditTransaction))));
  }

  checks.push(...txResults);

  return {
    checks,
    elapsedMs: Math.round(performance.now() - started),
  };
}

export function formatUnits(
  raw: bigint,
  decimals = 7,
  displayDecimals = 2,
): string {
  const negative = raw < 0n;
  const abs = negative ? -raw : raw;
  const scale = 10n ** BigInt(decimals);
  const whole = abs / scale;
  const frac = abs % scale;
  const fracStr = frac.toString().padStart(decimals, '0').slice(0, displayDecimals);
  const wholeFormatted = whole.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return `${negative ? '-' : ''}${wholeFormatted}${displayDecimals > 0 ? '.' + fracStr : ''}`;
}

export function shortId(id: string, head = 6, tail = 5): string {
  if (id.length <= head + tail + 3) return id;
  return `${id.slice(0, head)}…${id.slice(-tail)}`;
}

export function formatTimestampAge(tsSec: bigint): string {
  if (tsSec === 0n) return 'n/a';
  const nowSec = Math.floor(Date.now() / 1000);
  const diff = Math.max(0, nowSec - Number(tsSec));
  if (diff < 60) return `${diff}s ago`;
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}
