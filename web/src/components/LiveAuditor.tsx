import { useEffect, useRef, useState } from 'react';
import {
  CheckCircle2,
  XCircle,
  Play,
  Loader2,
  ExternalLink,
  Terminal,
} from 'lucide-react';
import {
  DEPLOYMENT,
  EXPLORER_URL,
  runLiveBrowserAudit,
  shortId,
  type AuditCheck,
} from '../lib/stellar';

const ROLES: Record<keyof typeof DEPLOYMENT.contracts, string> = {
  clearexit_vault: 'Redemption vault for tTBILL',
  oracle_guard: 'Median of three SEP-40 feeds, with a circuit breaker',
  feed_a: 'SEP-40 NAV feed, 7 decimals',
  feed_b: 'SEP-40 NAV feed, 8 decimals',
  feed_c: 'SEP-40 NAV feed, 14 decimals',
  test_issuer: 'Administers both test assets: faucet, approval, clawback',
  tTBILL: 'Classic Stellar asset: approval required, revocable, clawback on',
  tUSDC: 'Classic Stellar asset, the test dollar',
  live_vault: 'Same vault WASM, redeeming the real XLM asset contract',
  live_guard: 'Same guard WASM, priced only by the real Reflector feed',
};
const CONTRACT_ROWS = (Object.keys(ROLES) as (keyof typeof ROLES)[]).map((key) => ({
  key,
  role: ROLES[key],
  id: DEPLOYMENT.contracts[key].contract_id,
  ledger: DEPLOYMENT.contracts[key].deploy_tx.ledger,
}));

export function LiveAuditor() {
  const [checks, setChecks] = useState<AuditCheck[] | null>(null);
  const [elapsedMs, setElapsedMs] = useState<number | null>(null);
  const [running, setRunning] = useState(false);

  const handleRun = async () => {
    setRunning(true);
    try {
      const res = await runLiveBrowserAudit();
      setChecks(res.checks);
      setElapsedMs(res.elapsedMs);
    } finally {
      setRunning(false);
    }
  };

  // Run once on open: a judge who never clicks still sees live proof, not a button.
  const autoRan = useRef(false);
  useEffect(() => {
    if (autoRan.current) return;
    autoRan.current = true;
    void handleRun();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const passedCount = checks ? checks.filter((c) => c.passed).length : 0;

  return (
    <>
      <section className="section">
        <div className="section-header">
          <div>
            <h2 className="section-title">
              <Terminal size={18} color="#10b981" />
              Live audit, run by your browser
            </h2>
            <p className="section-subtitle">
              Reads Soroban RPC and Horizon directly: vault solvency, oracle quorum, and every scenario transaction against
              the hash the ledger keeps of its events. <span className="mono">python3 tools/check.py</span> runs the full version.
            </p>
          </div>
          <button
            type="button"
            className="btn"
            disabled={running}
            onClick={() => void handleRun()}
          >
            {running ? <Loader2 size={15} className="spin" /> : <Play size={15} />}
            {running ? 'Auditing Stellar Testnet…' : 'Run again'}
          </button>
        </div>

        <div className="card">
          {running && (
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, color: 'var(--text-muted)', fontSize: '0.88rem' }}>
              <Loader2 size={16} className="spin" color="#10b981" />
              Querying Soroban Testnet RPC and Horizon in parallel…
            </div>
          )}

          {checks && !running && (
            <>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
                <span className={`pill ${passedCount === checks.length ? 'pill-emerald' : 'pill-rose'}`}>
                  {passedCount === checks.length ? <CheckCircle2 size={14} /> : <XCircle size={14} />}
                  {passedCount}/{checks.length} Checks Passed
                </span>
                {elapsedMs !== null && (
                  <span className="mono" style={{ fontSize: '0.78rem', color: 'var(--text-muted)' }}>
                    Completed in {(elapsedMs / 1000).toFixed(2)}s via public Testnet RPC + Horizon
                  </span>
                )}
              </div>

              {/* Open by itself only when something needs reading. */}
              <details className="audit-details" open={passedCount !== checks.length}>
              <summary>Show every check</summary>
              <div className="audit-grid">
                {checks.map((c) => (
                  <div key={c.id} className="audit-row">
                    {c.passed ? (
                      <CheckCircle2 size={16} color="#10b981" style={{ flexShrink: 0, marginTop: 2 }} />
                    ) : (
                      <XCircle size={16} color="#f43f5e" style={{ flexShrink: 0, marginTop: 2 }} />
                    )}
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontWeight: 600 }}>
                        <span style={{ color: 'var(--text-dim)', marginRight: 6 }}>[{c.category}]</span>
                        {c.name}
                      </div>
                      <div className="mono" style={{ fontSize: '0.74rem', color: 'var(--text-muted)', marginTop: 2, wordBreak: 'break-word' }}>
                        {c.detail}
                      </div>
                    </div>
                  </div>
                ))}
              </div>
              </details>
            </>
          )}
        </div>
      </section>

      <section className="section">
        <div className="section-header">
          <div>
            <h2 className="section-title">Contracts on Stellar Testnet</h2>
            <p className="section-subtitle">{CONTRACT_ROWS.length} contracts: two assets run the network&rsquo;s own code, the others come from 4 WASMs, compiled to <span className="mono">wasm32v1-none</span> with <span className="mono">soroban-sdk 30.1.0</span> (pinned in Cargo.lock).</p>
          </div>
        </div>
        <div className="card" style={{ overflowX: 'auto', padding: 0 }}>
          <table className="contracts-table">
            <thead>
              <tr>
                <th>Contract</th>
                <th>Role</th>
                <th>Contract ID</th>
                <th>Deploy Ledger</th>
                <th>Explorer</th>
              </tr>
            </thead>
            <tbody>
              {CONTRACT_ROWS.map((r) => (
                <tr key={r.key}>
                  <td className="mono" style={{ fontWeight: 600 }}>{r.key}</td>
                  <td style={{ color: 'var(--text-muted)' }}>{r.role}</td>
                  <td className="mono">{shortId(r.id, 10, 8)}</td>
                  <td className="mono">#{r.ledger}</td>
                  <td>
                    <a
                      href={`${EXPLORER_URL}/contract/${r.id}`}
                      target="_blank"
                      rel="noreferrer"
                      style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}
                    >
                      Inspect <ExternalLink size={12} />
                    </a>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </>
  );
}
