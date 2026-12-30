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
  BLEND,
  DEPLOYMENT,
  REPO,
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
  description: string;
  transactions: TxItem[];
  rejected?: { title: string; error: string; meaning: string };
}

const S = DEPLOYMENT.scenarios;

function scenario(num: string, title: string, meta: { description: string; transactions: TxItem[] }, rejected?: ScenarioMeta['rejected']): ScenarioMeta {
  return { id: num, num, title, description: meta.description, transactions: meta.transactions, rejected };
}

const SCENARIOS: ScenarioMeta[] = [
  scenario('1', 'LPs fund the vault', S.scenario_1_lp_liquidity_deposit),
  scenario('2', 'Instant redemption', S.scenario_2_instant_redemption_cap84_muxed),
  scenario('3', 'Manipulated feed', S.scenario_3_oracle_manipulation_circuit_breaker, {
    title: 'A redemption while the breaker is tripped',
    error: S.scenario_3_oracle_manipulation_circuit_breaker.rejected_redemption.error,
    meaning: S.scenario_3_oracle_manipulation_circuit_breaker.rejected_redemption.error_meaning,
  }),
  scenario('4', 'Issuer clawback', S.scenario_4_issuer_clawback_reconciliation_lp_exit, {
    title: 'A redemption while the vault is quarantined',
    error: S.scenario_4_issuer_clawback_reconciliation_lp_exit.redeem_while_quarantined_simulation.error,
    meaning: S.scenario_4_issuer_clawback_reconciliation_lp_exit.redeem_while_quarantined_simulation.error_meaning,
  }),
  scenario('5', 'Issuer freeze', S.scenario_5_issuer_freeze_lp_exit),
  scenario('6', 'Desk refill', S.scenario_6_desk_refills_the_vault),
  scenario('7', 'Every feed lies', S.scenario_7_every_feed_lies_together, {
    title: 'The admin resetting the breaker while the feeds still lie',
    error: S.scenario_7_every_feed_lies_together.refused_simulation.reset_by_admin,
    meaning: S.scenario_7_every_feed_lies_together.refused_simulation.error_meaning,
  }),
  scenario('8', 'Real XLM and Reflector', S.live_stack_real_sac_real_oracle),
  scenario('9', 'Blend liquidation', BLEND.scenarios.scenario_9_blend_liquidation, {
    title: 'The same liquidation, too early in the auction to pay',
    error: BLEND.scenarios.scenario_9_blend_liquidation.too_early_simulation.error,
    meaning: BLEND.scenarios.scenario_9_blend_liquidation.too_early_simulation.error_meaning,
  }),
  scenario('10', 'Repo, and nobody repays', REPO.scenarios.scenario_10_repo, {
    title: 'The lender selling the shares before the deal is due',
    error: REPO.scenarios.scenario_10_repo.too_early_simulation.error,
    meaning: REPO.scenarios.scenario_10_repo.too_early_simulation.error_meaning,
  }),
];

export function ProofExplorer() {
  const [activeId, setActiveId] = useState('10');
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
    <section className="section" id="ledger">
      <div className="section-header">
        <div>
          <h2 className="section-title">
            <ShieldCheck size={18} color="#10b981" />
            What happened on the ledger
          </h2>
          <p className="section-subtitle">
            Ten recorded scenarios on Stellar Testnet. Open any transaction on Stellar Expert, or have this page read it from Horizon.
          </p>
        </div>
        <button type="button" className="btn btn-sm" onClick={() => void verifyAllInScenario()}>
          <SearchCheck size={14} />
          Verify all of scenario {active.num}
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
            <div className="tab-num">Scenario {s.num}</div>
            <div className="tab-title">{s.title}</div>
          </button>
        ))}
      </div>

      <div className="card">
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 12, flexWrap: 'wrap' }}>
          <p style={{ fontSize: '0.88rem', color: 'var(--text-muted)', maxWidth: 820 }}>{active.description}</p>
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
                    <span>{tx.note ?? tx.label}</span>
                    <span className="pill mono" style={{ padding: '2px 8px', fontSize: '0.72rem' }}>
                      ledger {tx.ledger}
                    </span>
                    {proof && (
                      <span className="pill pill-emerald" style={{ padding: '2px 8px', fontSize: '0.72rem' }}>
                        <CheckCircle2 size={12} />
                        Confirmed {proof.createdAt.slice(0, 19).replace('T', ' ')}Z · {proof.feeCharged} stroops
                      </span>
                    )}
                    {err && (
                      <span className="pill pill-rose" style={{ padding: '2px 8px', fontSize: '0.72rem' }}>
                        {err}
                      </span>
                    )}
                  </div>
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
                    {proof ? 'Re-verify' : 'Verify'}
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

          {active.rejected && (
            <div className="tx-item">
              <div className="tx-info">
                <div className="tx-label" style={{ color: '#f0837d' }}>
                  <ShieldAlert size={15} />
                  {active.rejected.title}
                </div>
                <div className="tx-note">
                  Refused in simulation, so there is no transaction:{' '}
                  <span className="mono">{active.rejected.error}</span>, {active.rejected.meaning}
                </div>
              </div>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
