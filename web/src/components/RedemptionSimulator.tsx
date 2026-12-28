import { useEffect, useState } from 'react';
import { ArrowRightLeft, CheckCircle2, AlertTriangle, Loader2, Layers } from 'lucide-react';
import {
  formatUnits,
  simulatePreviewRedeem,
  type RedeemPreview,
  type VaultState,
} from '../lib/stellar';

interface Props {
  vaultState: VaultState | null;
}

const PRESETS = [1000, 3000, 5000, 25000];

// The pain this product cures, stated with today's calendar: the fund's own
// redemption window is T+1 on weekdays, so the earliest fund settlement moves
// with the day of the week. ClearExit settles in the next ledger, every day.
function fundWindowNote(now = new Date()): string {
  const day = now.getDay(); // 0 Sunday, 6 Saturday
  if (day === 6) return 'Today is Saturday: the fund window is closed until Monday, then T+1 from there.';
  if (day === 0) return 'Today is Sunday: the fund window opens Monday, then T+1 from there.';
  if (day === 5) return 'Today is Friday: a redemption after the fund cutoff settles Tuesday at the earliest (T+1 over the weekend).';
  return 'Today is a weekday: the fund window settles T+1, tomorrow at the earliest.';
}

const DAY_NAMES = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

// Earliest fund settlement for a redemption placed on a given weekday, under
// the fund-window model stated on screen: T+1 on business days, nothing moves
// on weekends. Returns how many calendar days the holder waits.
function fundWaitDays(fromDay: number): number {
  let day = fromDay;
  let waited = 0;
  let businessDaysCounted = 0;
  while (businessDaysCounted < 1) {
    day = (day + 1) % 7;
    waited += 1;
    if (day >= 1 && day <= 5) businessDaysCounted += 1;
  }
  return waited;
}

export function RedemptionSimulator({ vaultState }: Props) {
  const [callDay, setCallDay] = useState(() => new Date().getDay());
  const [amountInput, setAmountInput] = useState('3000');
  const [muxedIdInput, setMuxedIdInput] = useState('42001');
  const [preview, setPreview] = useState<RedeemPreview | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const runSimulation = async (valStr: string) => {
    const parsed = Number(valStr);
    if (!Number.isFinite(parsed) || parsed <= 0) {
      setError('Enter a positive tTBILL amount.');
      setPreview(null);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const res = await simulatePreviewRedeem(parsed);
      setPreview(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setPreview(null);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void runSimulation(amountInput);
  }, []);

  const postRedeemRatioPct = (() => {
    if (!preview || !vaultState || vaultState.actual_usdc === 0n) return null;
    const remaining = vaultState.actual_usdc - preview.net_usdc;
    if (remaining <= 0n) return 0;
    return Number((remaining * 10000n) / vaultState.actual_usdc) / 100;
  })();

  const minFloorPct = vaultState ? vaultState.min_liquidity_bps / 100 : 10;

  return (
    <section className="section">
      <div className="section-header">
        <div>
          <h2 className="section-title">
            <ArrowRightLeft size={18} color="#10b981" />
            Interactive 24/7 Redemption &amp; CAP-84 Muxed Simulator
          </h2>
          <p className="section-subtitle">
            Executes live <span className="mono">simulateTransaction</span> against{' '}
            <span className="mono">clearexit_vault::preview_redeem</span> on Stellar Testnet — zero wallet required.
          </p>
        </div>
        <span className="pill pill-sky mono">CAP-84 MuxedAddress</span>
      </div>

      <div className="sim-grid">
        <div className="card">
          <label className="field-label" htmlFor="rwa-amount">
            Redeem Amount (tTBILL)
          </label>
          <input
            id="rwa-amount"
            type="number"
            min="1"
            step="100"
            className="input mono"
            value={amountInput}
            onChange={(e) => setAmountInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') void runSimulation(amountInput);
            }}
          />
          <div className="preset-row">
            {PRESETS.map((p) => (
              <button
                key={p}
                type="button"
                className="btn btn-sm mono"
                onClick={() => {
                  setAmountInput(String(p));
                  void runSimulation(String(p));
                }}
              >
                {p.toLocaleString()} tTBILL
              </button>
            ))}
          </div>

          <div style={{ marginTop: 16 }}>
            <label className="field-label" htmlFor="muxed-id">
              CAP-84 Sub-Account Muxed ID (<span className="mono">u64</span>, optional)
            </label>
            <input
              id="muxed-id"
              type="text"
              className="input mono"
              value={muxedIdInput}
              onChange={(e) => setMuxedIdInput(e.target.value.replace(/[^0-9]/g, ''))}
              placeholder="e.g. 42001"
            />
          </div>

          <div style={{ marginTop: 16 }}>
            <button
              type="button"
              className="btn btn-primary"
              disabled={loading}
              onClick={() => void runSimulation(amountInput)}
              style={{ width: '100%', justifyContent: 'center' }}
            >
              {loading ? <Loader2 size={15} className="spin" /> : <ArrowRightLeft size={15} />}
              {loading ? 'Simulating on Soroban Testnet…' : 'Simulate Live On-Chain Quote'}
            </button>
          </div>

          <div
            style={{
              marginTop: 16,
              padding: 12,
              borderRadius: 8,
              background: 'var(--surface-elevated)',
              border: '1px solid var(--border)',
              fontSize: '0.78rem',
              color: 'var(--text-muted)',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, color: '#7dd3fc', fontWeight: 600 }}>
              <Layers size={14} />
              How CAP-84 <span className="mono">redeem_muxed</span> routes institutional exits
            </div>
            <p style={{ marginTop: 6 }}>
              Custodians pass a Protocol 30 <span className="mono">MuxedAddress</span> (M-account) encoding sub-account{' '}
              <span className="mono" style={{ color: 'var(--text)' }}>
                muxed_id={muxedIdInput || 'None'}
              </span>
              . The vault transfers net <span className="mono">tUSDC</span> directly to the base G-account and emits{' '}
              <span className="mono">Redeemed &#123; muxed_id: Some({muxedIdInput || '42001'}) &#125;</span> for automated back-office reconciliation without per-client gas accounts.
            </p>
          </div>
        </div>

        <div className="card">
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
            <span style={{ fontWeight: 600, fontSize: '0.92rem' }}>Live On-Chain Quote</span>
            {preview && (
              <span className={`pill ${preview.executable ? 'pill-emerald' : 'pill-amber'}`}>
                {preview.executable ? <CheckCircle2 size={13} /> : <AlertTriangle size={13} />}
                {preview.executable ? 'Executable Now' : 'Exceeds Liquidity Floor'}
              </span>
            )}
          </div>

          {error && (
            <div className="pill pill-rose" style={{ width: '100%', borderRadius: 8, padding: 10 }}>
              <AlertTriangle size={15} />
              <span>{error}</span>
            </div>
          )}

          {preview && !error && (
            <div>
              <div className="quote-row">
                <span style={{ color: 'var(--text-muted)' }}>tTBILL Input</span>
                <span className="mono" style={{ fontWeight: 600 }}>
                  {formatUnits(preview.rwa_in, 7, 2)} tTBILL
                </span>
              </div>
              <div className="quote-row">
                <span style={{ color: 'var(--text-muted)' }}>Live SEP-40 Median NAV</span>
                <span className="mono">{"$" + formatUnits(preview.oracle_price, 7, 4)}</span>
              </div>
              <div className="quote-row">
                <span style={{ color: 'var(--text-muted)' }}>Gross Settlement Value</span>
                <span className="mono">{formatUnits(preview.gross_usdc, 7, 5)} tUSDC</span>
              </div>
              <div className="quote-row">
                <span style={{ color: 'var(--text-muted)' }}>
                  Protocol Fee ({vaultState ? vaultState.fee_bps : 25} bps → LPs)
                </span>
                <span className="mono" style={{ color: '#fbbf24' }}>
                  -{formatUnits(preview.fee_usdc, 7, 5)} tUSDC
                </span>
              </div>
              <div className="quote-row">
                <span style={{ fontWeight: 600 }}>Net Instant Payout</span>
                <span className="mono" style={{ fontSize: '1.1rem', fontWeight: 700, color: '#34d399' }}>
                  {formatUnits(preview.net_usdc, 7, 5)} tUSDC
                </span>
              </div>
              <div className="quote-row">
                <span style={{ color: 'var(--text-muted)' }}>Max Executable Liquidity (above {minFloorPct.toFixed(0)}% floor)</span>
                <span className="mono">{formatUnits(preview.available_usdc, 7, 2)} tUSDC</span>
              </div>
              {postRedeemRatioPct !== null && (
                <div className="quote-row">
                  <span style={{ color: 'var(--text-muted)' }}>Post-Redemption Reserve Ratio</span>
                  <span
                    className="mono"
                    style={{
                      color: postRedeemRatioPct >= minFloorPct ? '#34d399' : '#fb7185',
                      fontWeight: 600,
                    }}
                  >
                    {postRedeemRatioPct.toFixed(2)}% (floor {minFloorPct.toFixed(2)}%)
                  </span>
                </div>
              )}
              <div className="quote-row">
                <span style={{ color: 'var(--text-muted)' }}>LP Fees Earned So Far (live on-chain)</span>
                <span className="mono" style={{ fontWeight: 600 }}>
                  {vaultState ? `${formatUnits(vaultState.total_fees_usdc, 7, 4)} tUSDC` : '…'}
                </span>
              </div>
              <div className="quote-row">
                <span style={{ color: 'var(--text-muted)' }}>Settlement Speed (the margin-call test)</span>
                <span style={{ textAlign: 'right', maxWidth: '62%' }}>
                  <span className="mono" style={{ color: '#34d399', fontWeight: 600 }}>
                    ClearExit: next ledger (~5 seconds), any day
                  </span>
                  <br />
                  <span style={{ fontSize: '0.76rem' }}>{fundWindowNote()}</span>
                </span>
              </div>
              <div className="quote-row">
                <span style={{ color: 'var(--text-muted)' }}>
                  Margin call lands on a
                  <span style={{ display: 'flex', gap: 4, marginTop: 6, flexWrap: 'wrap' }}>
                    {DAY_NAMES.map((name, i) => (
                      <button
                        key={name}
                        type="button"
                        className="btn btn-sm"
                        onClick={() => setCallDay(i)}
                        style={callDay === i ? { borderColor: 'var(--emerald)', color: '#4cc97f' } : undefined}
                      >
                        {name.slice(0, 3)}
                      </button>
                    ))}
                  </span>
                </span>
                <span style={{ textAlign: 'right', maxWidth: '52%' }}>
                  Fund window: earliest settlement in{' '}
                  <strong className="mono">
                    {fundWaitDays(callDay)} day{fundWaitDays(callDay) > 1 ? 's' : ''}
                  </strong>{' '}
                  ({DAY_NAMES[(callDay + fundWaitDays(callDay)) % 7]}), T+1 business days only.
                  <br />
                  <span className="mono" style={{ color: '#34d399', fontWeight: 600 }}>
                    ClearExit on {DAY_NAMES[callDay]}: ~5 seconds.
                  </span>
                </span>
              </div>
              <div className="quote-row">
                <span style={{ color: 'var(--text-muted)' }}>CAP-84 Settlement Tag</span>
                <span className="mono" style={{ color: '#7dd3fc' }}>
                  {muxedIdInput ? `muxed_id = ${muxedIdInput}` : 'Standard G-Account (None)'}
                </span>
              </div>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
