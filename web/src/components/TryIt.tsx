import { useEffect, useState } from 'react';
import { ArrowRight, Check, ExternalLink, Loader2, RotateCcw } from 'lucide-react';
import { insiderJourney, issuerJourney, lenderJourney, redeemJourney, unapprovedLpJourney, type Progress, type Step } from '../lib/journeys.ts';
import { EXPLORER_URL, formatUnits, simulatePreviewRedeem, type RedeemPreview } from '../lib/stellar';

const JOURNEYS = {
  holder: {
    tab: 'I hold a tokenized Treasury',
    pitch: 'Redeem tTBILL for tUSDC right now, whatever the day. You get approved, receive tTBILL and redeem it into a custodian’s shared account, where the payment names you by number.',
    button: (n: number) => `Redeem ${n} tTBILL for real`,
  },
  lp: {
    tab: 'I am an LP the issuer never approved',
    pitch: 'Fund the vault, then leave. The network refuses to pay you your share of tTBILL, so the vault keeps it in your name and buys it from you.',
    button: (n: number) => `Deposit ${n} tUSDC and leave`,
  },
  lender: {
    tab: 'I lent against a fund, and nobody paid me back',
    pitch: 'Lend 500 tUSDC on a repo backed by a fund you are not allowed to hold. The borrower disappears. See how you get your dollars back, on whatever day it is.',
    button: () => 'Lend 500 tUSDC to somebody who will not repay',
  },
  issuer: {
    tab: 'I am the issuer, and I want my tokens back',
    pitch: 'Issue your own Stellar asset with clawback on, and get a vault for it. Claw back 200 tokens, freeze the rest, and see whether you can trap the LP.',
    button: () => 'Claw back, freeze, and try to trap the LP',
  },
  insider: {
    tab: 'I control every price feed, and I lie',
    pitch: 'Take the keys of all three price providers and the admin role. Push the price up to sell and down to buy back, then make every feed say ten times the real price, and try to empty the vault with it.',
    button: () => 'Lie on all three feeds and try to cash out',
  },
};
type JourneyId = keyof typeof JOURNEYS;
const AMOUNTS = [100, 500, 1000];

/** The page opened at #issuer starts on the issuer's tab. */
const linked = (Object.keys(JOURNEYS) as JourneyId[]).find((id) => window.location.hash === `#${id}`);

export function TryIt({ onFinished }: { onFinished: () => void }) {
  const [journey, setJourney] = useState<JourneyId>(linked ?? 'holder');
  const [amount, setAmount] = useState(100);
  const [clientId, setClientId] = useState('42001');
  const [quote, setQuote] = useState<RedeemPreview | null>(null);
  const [steps, setSteps] = useState<Step[]>([]);
  const [current, setCurrent] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let stale = false;
    setQuote(null);
    simulatePreviewRedeem(amount)
      .then((q) => !stale && setQuote(q))
      .catch(() => undefined); // the quote is a preview: the run reports its own errors
    return () => {
      stale = true;
    };
  }, [amount]);

  const running = current !== null;
  const clientIdValid = /^\d{1,15}$/.test(clientId);

  const run = async () => {
    setSteps([]);
    setError(null);
    const on: Progress = {
      start: setCurrent,
      done: (step) => setSteps((s) => [...s, step]),
    };
    try {
      if (journey === 'holder') await redeemJourney(amount, Number(clientId), on);
      else if (journey === 'lp') await unapprovedLpJourney(amount, on);
      else if (journey === 'lender') await lenderJourney(on);
      else if (journey === 'issuer') await issuerJourney(on);
      else await insiderJourney(on);
      onFinished();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setCurrent(null);
    }
  };

  const choose = (id: JourneyId) => {
    setJourney(id);
    setSteps([]);
    setError(null);
  };

  return (
    <section className="tryit" aria-labelledby="tryit-title">
      <h2 id="tryit-title" className="tryit-title">
        Try it: real transactions, no wallet
      </h2>
      <div className="tryit-tabs" role="tablist" aria-label="Who are you?">
        {(Object.keys(JOURNEYS) as JourneyId[]).map((id) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={id === journey}
            className={`tryit-tab ${id === journey ? 'tryit-tab-active' : ''}`}
            disabled={running}
            onClick={() => choose(id)}
          >
            {JOURNEYS[id].tab}
          </button>
        ))}
      </div>

      <div className="tryit-grid">
        <div>
          <p className="tryit-pitch">{JOURNEYS[journey].pitch}</p>
          {(journey === 'holder' || journey === 'lp') && (
            <>
            <span className="field-label" id="amount-label">
              Amount ({journey === 'holder' ? 'tTBILL' : 'tUSDC'})
            </span>
            <div className="preset-row" role="group" aria-labelledby="amount-label">
              {AMOUNTS.map((n) => (
                <button
                  key={n}
                  type="button"
                  className={`btn mono ${n === amount ? 'btn-selected' : ''}`}
                  aria-pressed={n === amount}
                  disabled={running}
                  onClick={() => setAmount(n)}
                >
                  {n.toLocaleString('en-US')}
                </button>
              ))}
            </div>
            </>
          )}

          {journey === 'holder' && (
            <>
              <label className="field-label tryit-client" htmlFor="client-id">
                Pay to client number (CAP-84 muxed ID)
              </label>
              <input
                id="client-id"
                className="input mono"
                inputMode="numeric"
                value={clientId}
                disabled={running}
                aria-invalid={!clientIdValid}
                onChange={(e) => setClientId(e.target.value)}
              />
              <p className="tryit-quote mono" aria-live="polite">
                {quote?.oracle_price === 0n
                  ? 'The oracle has no safe price right now, so the vault refuses to redeem.'
                  : quote
                  ? `Quote: ${formatUnits(quote.net_usdc, 7, 2)} tUSDC after a ${formatUnits(quote.fee_usdc, 7, 2)} fee`
                  : 'Reading the live quote…'}
              </p>
            </>
          )}

          <button
            type="button"
            className="btn btn-primary tryit-go"
            disabled={running || (journey === 'holder' && !clientIdValid)}
            onClick={() => void run()}
          >
            {running ? <Loader2 size={16} className="spin" /> : steps.length ? <RotateCcw size={16} /> : <ArrowRight size={16} />}
            {running ? 'Running on Testnet…' : JOURNEYS[journey].button(amount)}
          </button>
        </div>

        <ol className="steps" aria-live="polite">
          {steps.length === 0 && !running && !error && (
            <li className="steps-empty">
              Each step will appear here with its transaction on Stellar Expert. Takes about a minute.
            </li>
          )}
          {steps.map((s) => (
            <li key={s.title} className={s.highlight ? 'step step-highlight' : 'step'}>
              <Check size={16} aria-hidden />
              <div>
                <div className="step-title">{s.title}</div>
                {s.detail && <div className="step-detail">{s.detail}</div>}
              </div>
              {s.hash && (
                <a href={`${EXPLORER_URL}/tx/${s.hash}`} target="_blank" rel="noreferrer" aria-label={`Transaction: ${s.title}`}>
                  tx <ExternalLink size={12} aria-hidden />
                </a>
              )}
            </li>
          ))}
          {current && (
            <li className="step step-current">
              <Loader2 size={16} className="spin" aria-hidden />
              <div className="step-title">{current}</div>
            </li>
          )}
          {error && (
            <li className="step step-error" role="alert">
              <div>
                <div className="step-title">Stopped: {error.split('\n')[0]}</div>
                <div className="step-detail">Only Testnet money was involved. Run it again to start with a new account.</div>
              </div>
            </li>
          )}
        </ol>
      </div>
    </section>
  );
}
