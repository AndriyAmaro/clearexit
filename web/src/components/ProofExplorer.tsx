import { useState } from 'react';
import {
  CheckCircle2,
  ExternalLink,
  Loader2,
  ShieldAlert,
  ShieldCheck,
  SearchCheck,
} from 'lucide-react';
import {
  DEPLOYMENT,
  shortId,
  verifyHorizonTx,
  type HorizonTxProof,
} from '../lib/stellar';

interface TxItem {
  label: string;
  hash: string;
  ledger: number;
  explorer: string;
  note?: string;
}

interface ScenarioMeta {
  id: string;
  num: string;
  title: string;
  badge: string;
  badgeClass: string;
  description: string;
  transactions: TxItem[];
  simulationRejection?: {
    title: string;
    call: string;
    error: string;
    meaning: string;
  };
}

const SCENARIOS: ScenarioMeta[] = [
  {
    id: 's1',
    num: 'Scenario 1',
    title: 'LP Liquidity Provision',
    badge: '50,000 tUSDC Seeded',
    badgeClass: 'pill-emerald',
    description: DEPLOYMENT.scenarios.scenario_1_lp_liquidity_deposit.description,
    transactions: DEPLOYMENT.scenarios.scenario_1_lp_liquidity_deposit.transactions.filter((t) =>
      ['s1_deposit_lp1', 's1_deposit_lp2', 's1_mint_usdc_lp1', 's1_mint_usdc_lp2'].includes(t.label),
    ),
  },
  {
    id: 's2',
    num: 'Scenario 2',
    title: '24/7 Redeem + CAP-84 Muxed',
    badge: 'muxed_id = 42001',
    badgeClass: 'pill-sky',
    description: DEPLOYMENT.scenarios.scenario_2_instant_redemption_cap84_muxed.description,
    transactions: DEPLOYMENT.scenarios.scenario_2_instant_redemption_cap84_muxed.transactions,
  },
  {
    id: 's3',
    num: 'Scenario 3',
    title: 'Oracle Attack & Circuit Breaker',
    badge: '+15% Blocked (1500 bps)',
    badgeClass: 'pill-rose',
    description: DEPLOYMENT.scenarios.scenario_3_oracle_manipulation_circuit_breaker.description,
    transactions: DEPLOYMENT.scenarios.scenario_3_oracle_manipulation_circuit_breaker.transactions,
    simulationRejection: {
      title: 'Host-Rejected Redemption While Breaker Tripped',
      call: DEPLOYMENT.scenarios.scenario_3_oracle_manipulation_circuit_breaker.rejected_redemption.call,
      error: DEPLOYMENT.scenarios.scenario_3_oracle_manipulation_circuit_breaker.rejected_redemption.error,
      meaning: DEPLOYMENT.scenarios.scenario_3_oracle_manipulation_circuit_breaker.rejected_redemption.error_meaning,
    },
  },
  {
    id: 's4',
    num: 'Scenario 4',
    title: 'Issuer Clawback & LP Exit',
    badge: 'Non-Brickable Exit',
    badgeClass: 'pill-amber',
    description: DEPLOYMENT.scenarios.scenario_4_issuer_clawback_reconciliation_lp_exit.description,
    transactions: DEPLOYMENT.scenarios.scenario_4_issuer_clawback_reconciliation_lp_exit.transactions.slice(0, 4),
    simulationRejection: {
      title: 'Redemption Blocked During Quarantine (While LP2 Exited Pro-Rata)',
      call: 'clearexit_vault::redeem(holder, ...)',
      error: DEPLOYMENT.scenarios.scenario_4_issuer_clawback_reconciliation_lp_exit.redeem_while_quarantined_simulation.error,
      meaning: DEPLOYMENT.scenarios.scenario_4_issuer_clawback_reconciliation_lp_exit.redeem_while_quarantined_simulation.error_meaning,
    },
  },
];

export function ProofExplorer() {
  const [activeId, setActiveId] = useState('s4');
  const [verifiedMap, setVerifiedMap] = useState<Record<string, HorizonTxProof>>({});
  const [loadingMap, setLoadingMap] = useState<Record<string, boolean>>({});
  const [errorMap, setErrorMap] = useState<Record<string, string>>({});

  const active = SCENARIOS.find((s) => s.id === activeId) ?? SCENARIOS[0];

  const verifyOne = async (hash: string) => {
    setLoadingMap((m) => ({ ...m, [hash]: true }));
    setErrorMap((m) => {
      const next = { ...m };
      delete next[hash];
      return next;
    });
    try {
      const proof = await verifyHorizonTx(hash);
      setVerifiedMap((m) => ({ ...m, [hash]: proof }));
    } catch (err) {
      setErrorMap((m) => ({
        ...m,
        [hash]: err instanceof Error ? err.message : String(err),
      }));
    } finally {
      setLoadingMap((m) => ({ ...m, [hash]: false }));
    }
  };

  const verifyAllInScenario = async () => {
    await Promise.all(active.transactions.map((tx) => verifyOne(tx.hash)));
  };

  return (
    <section className="section">
      <div className="section-header">
        <div>
          <h2 className="section-title">
            <ShieldCheck size={18} color="#10b981" />
            1-Click Judge Proof Explorer (4 Verified Testnet Scenarios)
          </h2>
          <p className="section-subtitle">
            Every transaction below is live on Stellar Testnet. Click &ldquo;Verify Live on Horizon&rdquo; to confirm ledger finality directly from{' '}
            <span className="mono">horizon-testnet.stellar.org</span>.
          </p>
        </div>
        <button type="button" className="btn btn-sm" onClick={() => void verifyAllInScenario()}>
          <SearchCheck size={14} />
          Verify All in {active.num}
        </button>
      </div>

      <div className="tabs">
        {SCENARIOS.map((s) => (
          <button
            key={s.id}
            type="button"
            className={`tab ${s.id === activeId ? 'tab-active' : ''}`}
            onClick={() => setActiveId(s.id)}
          >
            <div className="tab-num">{s.num}</div>
            <div className="tab-title">{s.title}</div>
          </button>
        ))}
      </div>

      <div className="card">
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 12, flexWrap: 'wrap' }}>
          <p style={{ fontSize: '0.88rem', color: 'var(--text-muted)', maxWidth: 820 }}>{active.description}</p>
          <span className={`pill ${active.badgeClass}`}>{active.badge}</span>
        </div>

        <div className="tx-list">
          {active.transactions.map((tx) => {
            const proof = verifiedMap[tx.hash];
            const isLoading = loadingMap[tx.hash];
            const err = errorMap[tx.hash];
            return (
              <div key={tx.hash} className="tx-item">
                <div className="tx-info">
                  <div className="tx-label">
                    <span className="mono">{tx.label}</span>
                    <span className="pill mono" style={{ padding: '2px 8px', fontSize: '0.72rem' }}>
                      Ledger #{tx.ledger}
                    </span>
                    {proof && (
                      <span className="pill pill-emerald" style={{ padding: '2px 8px', fontSize: '0.72rem' }}>
                        <CheckCircle2 size={12} />
                        Horizon Confirmed · {proof.createdAt.slice(0, 19).replace('T', ' ')}Z · {proof.feeCharged} stroops
                      </span>
                    )}
                    {err && (
                      <span className="pill pill-rose" style={{ padding: '2px 8px', fontSize: '0.72rem' }}>
                        {err}
                      </span>
                    )}
                  </div>
                  {tx.note && <div className="tx-note">{tx.note}</div>}
                  <div className="mono" style={{ fontSize: '0.74rem', color: 'var(--text-dim)', marginTop: 4 }}>
                    {shortId(tx.hash, 14, 12)}
                  </div>
                </div>

                <div className="tx-actions">
                  <button
                    type="button"
                    className="btn btn-sm"
                    disabled={isLoading}
                    onClick={() => void verifyOne(tx.hash)}
                  >
                    {isLoading ? <Loader2 size={13} className="spin" /> : <SearchCheck size={13} />}
                    {proof ? 'Re-verify' : 'Verify Live on Horizon'}
                  </button>
                  <a
                    href={tx.explorer}
                    target="_blank"
                    rel="noreferrer"
                    className="btn btn-sm"
                  >
                    Stellar Expert <ExternalLink size={12} />
                  </a>
                </div>
              </div>
            );
          })}

          {active.simulationRejection && (
            <div
              className="tx-item"
              style={{
                borderColor: 'rgba(244, 63, 94, 0.35)',
                background: 'rgba(244, 63, 94, 0.06)',
              }}
            >
              <div className="tx-info">
                <div className="tx-label" style={{ color: '#fb7185' }}>
                  <ShieldAlert size={15} />
                  {active.simulationRejection.title}
                </div>
                <div className="tx-note">
                  <span className="mono" style={{ color: 'var(--text)' }}>
                    {active.simulationRejection.call}
                  </span>{' '}
                  →{' '}
                  <span className="mono" style={{ color: '#fb7185' }}>
                    {active.simulationRejection.error}
                  </span>
                </div>
                <div className="tx-note">{active.simulationRejection.meaning}</div>
              </div>
              <span className="pill pill-rose">Rejected Pre-Submit</span>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
