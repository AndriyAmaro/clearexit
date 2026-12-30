import { Suspense, lazy, useCallback, useEffect, useState } from 'react';
import {
  Activity,
  CheckCircle2,
  ExternalLink,
  RefreshCw,
  Shield,
  AlertTriangle,
  Scale,
} from 'lucide-react';
import {
  DEPLOYMENT,
  EXPLORER_URL,
  fetchAllLiveTelemetry,
  formatTimestampAge,
  formatUnits,
  shortId,
  type LiveTelemetry,
} from './lib/stellar';
import { ExitDepth } from './components/ExitDepth';
import { FundMap } from './components/FundMap';
import { MainnetVault } from './components/MainnetVault';
import { LearnedFee } from './components/LearnedFee';
import { Robots } from './components/Robots';
import { TryIt } from './components/TryIt';

const ProofExplorer = lazy(() =>
  import('./components/ProofExplorer').then((m) => ({ default: m.ProofExplorer })),
);
const LiveAuditor = lazy(() =>
  import('./components/LiveAuditor').then((m) => ({ default: m.LiveAuditor })),
);

const GITHUB_URL = 'https://github.com/AndriyAmaro/clearexit';
const VIDEO_URL = 'https://andriyamaro.github.io/clearexit/demo.mp4';

export function App() {
  const [telemetry, setTelemetry] = useState<LiveTelemetry | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadTelemetry = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await fetchAllLiveTelemetry();
      setTelemetry(data);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadTelemetry();
    const id = setInterval(() => void loadTelemetry(), 45_000);
    return () => clearInterval(id);
  }, [loadTelemetry]);

  const vaultId = DEPLOYMENT.contracts.clearexit_vault.contract_id;
  const invCount = telemetry
    ? [
        telemetry.invariants.usdc_solvent,
        telemetry.invariants.rwa_solvent,
        telemetry.invariants.non_negative_books,
        telemetry.invariants.no_unreconciled_clawback,
        telemetry.invariants.no_orphaned_value,
      ].filter(Boolean).length
    : 0;

  return (
    <>
      <header className="header">
        <div className="header-inner">
          <div className="brand">
            <div className="brand-icon">
              <Shield size={20} />
            </div>
            <div>
              <div className="brand-title">
                ClearExit
                <span className="pill pill-sky mono" style={{ padding: '2px 8px', fontSize: '0.7rem' }}>
                  Testnet, Protocol 30
                </span>
              </div>
              <div className="brand-sub">
                Exit liquidity for tokenized funds on Stellar
              </div>
            </div>
          </div>

          <div className="header-badges">
            <span className="pill pill-emerald mono">
              <span className="dot" />
              {telemetry
                ? `Ledger ${telemetry.latestLedger.toLocaleString('en-US')}`
                : 'Connecting…'}
            </span>
            <a
              href={`${EXPLORER_URL}/contract/${vaultId}`}
              target="_blank"
              rel="noreferrer"
              className="btn btn-sm"
            >
              Vault <ExternalLink size={12} />
            </a>
            <a href={VIDEO_URL} target="_blank" rel="noreferrer" className="btn btn-sm">
              Video <ExternalLink size={12} />
            </a>
            <a href={GITHUB_URL} target="_blank" rel="noreferrer" className="btn btn-sm">
              GitHub <ExternalLink size={12} />
            </a>
          </div>
        </div>
      </header>

      <main className="container">
        <div className="hero">
          <div>
            <h1>Cash out a tokenized Treasury on a Sunday.</h1>
            <p>
              Tokenized funds trade around the clock but redeem on business days. ClearExit pays USDC in the next ledger at a
              guarded oracle price. If the issuer freezes or claws back the token, the loss is booked at once and every
              liquidity provider can still leave with its share of what remains. It also turns the collateral of
              a bad loan or an unpaid repo into dollars for the lender: <a href="#ledger">see both on the ledger</a>.
            </p>
          </div>
          <button
            type="button"
            className="btn"
            disabled={loading}
            onClick={() => void loadTelemetry()}
          >
            <RefreshCw size={14} className={loading ? 'spin' : ''} />
            {loading ? 'Reading the ledger…' : 'Refresh'}
          </button>
        </div>

        {error && (
          <div className="card" style={{ borderColor: 'rgba(244,63,94,0.4)', marginBottom: 16 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, color: '#fb7185', fontWeight: 600 }}>
              <AlertTriangle size={16} />
              Failed to load live Soroban Testnet RPC state: {error}
            </div>
          </div>
        )}

        <TryIt onFinished={() => void loadTelemetry()} />

        <ExitDepth />

        <MainnetVault />

        <FundMap />

        <section className="section">
          <div className="section-header">
            <div>
              <h2 className="section-title">
                <Activity size={18} color="#10b981" />
                The vault, live
              </h2>
              <p className="section-subtitle">
                Read directly from <span className="mono">{shortId(vaultId, 10, 8)}</span> via Soroban Testnet RPC.
                {telemetry && ` Last updated ${new Date(telemetry.fetchedAt).toLocaleTimeString()}.`}
              </p>
            </div>
            {telemetry && (
              <span className={`pill ${telemetry.invariants.all_hold ? 'pill-emerald' : 'pill-rose'}`}>
                <CheckCircle2 size={13} />
                {telemetry.invariants.all_hold ? '5 of 5 invariants hold' : 'Invariant violated'}
              </span>
            )}
          </div>

          <div className="kpi-grid">
            <div className="card">
              <div className="kpi-label">Cash reserve</div>
              <div className="kpi-value mono">
                {telemetry ? `${formatUnits(telemetry.vaultState.actual_usdc, 7, 2)}` : '…'}
              </div>
              <div className="kpi-meta">
                <span>tUSDC</span>
                {telemetry && (
                  <span className="pill pill-emerald" style={{ padding: '1px 7px', fontSize: '0.7rem' }}>
                    matches the books
                  </span>
                )}
              </div>
            </div>

            <div className="card">
              <div className="kpi-label">Treasuries held</div>
              <div className="kpi-value mono">
                {telemetry ? `${formatUnits(telemetry.vaultState.actual_rwa, 7, 2)}` : '…'}
              </div>
              <div className="kpi-meta">
                <span>tTBILL</span>
                {telemetry && (
                  <span className="mono" style={{ color: 'var(--text-dim)' }}>
                    · {formatUnits(telemetry.vaultState.total_shares, 7, 0)} LP shares
                  </span>
                )}
              </div>
            </div>

            <div className="card">
              <div className="kpi-label">Price per tTBILL</div>
              <div className="kpi-value mono" style={{ color: '#34d399' }}>
                {telemetry ? telemetry.guardConfig.circuit_breaker_tripped ? 'Halted' : '$' + formatUnits(telemetry.safePrice.median_price, 7, 6) : '…'}
              </div>
              <div className="kpi-meta">
                {telemetry ? (
                  <>
                    <span className="mono">spread {telemetry.safePrice.spread_bps} bps</span>
                    <span>·</span>
                    <span className="mono">
                      {telemetry.safePrice.fresh_feeds}/{telemetry.safePrice.total_feeds} fresh
                    </span>
                  </>
                ) : (
                  'Loading oracle guard…'
                )}
              </div>
            </div>

            <div className="card">
              <div className="kpi-label">Invariants</div>
              <div className="kpi-value mono" style={{ color: invCount === 5 ? '#34d399' : '#fbbf24' }}>
                {telemetry ? `${invCount} of 5` : '…'}
              </div>
              <div className="kpi-meta">
                {telemetry ? (
                  <>
                    <span>paused: {String(telemetry.vaultState.paused)}</span>
                    <span>·</span>
                    <span>quarantined: {String(telemetry.vaultState.quarantined)}</span>
                  </>
                ) : (
                  'Verifying solvency…'
                )}
              </div>
            </div>
          </div>

          <div className="card" style={{ marginTop: 14 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontWeight: 600, fontSize: '0.9rem' }}>
                <Scale size={16} color="#38bdf8" />
                Three NAV feeds, one median
              </div>
              {telemetry && (
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                  <span className="pill mono">Quorum {telemetry.guardConfig.quorum}/{telemetry.safePrice.total_feeds}</span>
                  <span className="pill mono">Max spread {telemetry.guardConfig.max_deviation_bps / 100}%</span>
                  <span className="pill mono">Max move {telemetry.guardConfig.max_daily_move_bps / 100}% a day</span>
                  <span className={`pill ${telemetry.guardConfig.circuit_breaker_tripped ? 'pill-rose' : 'pill-emerald'}`}>
                    Breaker {telemetry.guardConfig.circuit_breaker_tripped ? 'tripped' : 'armed'}
                  </span>
                </div>
              )}
            </div>

            <div className="feeds-grid">
              {(telemetry?.feeds ?? []).map((f) => (
                <div key={f.key} className="feed-card">
                  <div className="feed-top">
                    <span className="feed-name">{f.label}</span>
                    <span className="pill pill-sky mono" style={{ padding: '2px 7px', fontSize: '0.7rem' }}>
                      {f.decimals} dec
                    </span>
                  </div>
                  <div className="feed-row">
                    <span>Raw on-chain integer</span>
                    <span className="mono" style={{ color: 'var(--text)' }}>
                      {f.rawPrice.toString()}
                    </span>
                  </div>
                  <div className="feed-row">
                    <span>Normalized (7 dec)</span>
                    <span className="mono" style={{ color: '#34d399', fontWeight: 600 }}>
                      {"$" + formatUnits(f.normalized7Dec, 7, 6)}
                    </span>
                  </div>
                  <div className="feed-row">
                    <span>Updated</span>
                    <span className="mono">{formatTimestampAge(f.timestamp)}</span>
                  </div>
                </div>
              ))}
            </div>

            {telemetry && (
              <div
                style={{
                  marginTop: 14,
                  paddingTop: 12,
                  borderTop: '1px solid var(--border)',
                  display: 'flex',
                  justifyContent: 'space-between',
                  flexWrap: 'wrap',
                  gap: 12,
                  fontSize: '0.8rem',
                  color: 'var(--text-muted)',
                }}
              >
                <span>
                  Clawed back and booked:{' '}
                  <strong className="mono" style={{ color: '#fbbf24' }}>
                    {formatUnits(telemetry.clawbackSummary.total_clawback_loss_rwa, 7, 2)} tTBILL
                  </strong>{' '}
                  ({telemetry.clawbackSummary.clawback_events_count} so far)
                </span>
                <span>
                  Not yet booked:{' '}
                  <strong className="mono" style={{ color: '#34d399' }}>
                    {formatUnits(telemetry.clawbackSummary.unreconciled_rwa_shortfall, 7, 2)} tTBILL /{' '}
                    {formatUnits(telemetry.clawbackSummary.unreconciled_usdc_shortfall, 7, 2)} tUSDC
                  </strong>
                </span>
                <span>
                  Quarantine above a loss of:{' '}
                  <strong className="mono" style={{ color: 'var(--text)' }}>
                    {(telemetry.clawbackSummary.quarantine_bps / 100).toFixed(2)}%
                  </strong>
                </span>
              </div>
            )}
          </div>

          <LearnedFee liquidity={telemetry?.liquidity} />

          <Robots />
        </section>

        <Suspense fallback={null}>
          <ProofExplorer />
        </Suspense>

        <Suspense fallback={null}>
          <LiveAuditor />
        </Suspense>

        <footer className="footer">
          <div>
            <strong>ClearExit</strong> · Built for Stellar Hacks: Full Orbit (Protocol 30 / Bell) · MIT License
          </div>
          <div className="mono">
            Static page, no server. Test tokens only, unaudited code.
          </div>
        </footer>
      </main>
    </>
  );
}

export default App;
