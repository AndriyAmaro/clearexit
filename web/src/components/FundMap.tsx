import { useEffect, useRef, useState } from 'react';
import { Landmark } from 'lucide-react';
import map from '../../../contracts/clearexit_vault/tests/funds.json';
import { readFunds, type Reading } from '../lib/funds';

type Fund = (typeof map.funds)[number];
const COMPANY: Record<string, string> = {
  BENJI: 'Franklin Templeton',
  USDY: 'Ondo',
  SWEEP: 'State Street, Galaxy',
  JQQQ: 'Janus Henderson',
  deJTRSY: 'Janus Henderson, Centrifuge',
  deJAAA: 'Janus Henderson, Centrifuge',
  SAFO: 'Amundi, Spiko',
  eurSAFO: 'Amundi, Spiko',
  gbpSAFO: 'Amundi, Spiko',
  SPKCC: 'Spiko',
  eurSPKCC: 'Spiko',
  USTBL: 'Spiko',
  EUTBL: 'Spiko',
  UKTBL: 'Spiko',
  USTRY: 'Etherfuse',
  CETES: 'Etherfuse',
  TESOURO: 'Etherfuse',
  EUROB: 'Etherfuse',
  GILTS: 'Etherfuse',
  KTB: 'Etherfuse',
};
const ORACLE: Record<string, string> = { redstone: 'RedStone', reflector: 'Reflector', xoxno: 'XOXNO' };
const worth = (fund: Fund) => fund.shares * fund.price;
const compact = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 });
const day = new Date(map.time * 1000).toLocaleDateString('en-US', { dateStyle: 'long', timeZone: 'UTC' });
const two = map.funds.filter((fund) => fund.priced_by.length > 1).length;
const FIRST = 10;

/** The figures of the test, replaced one by one by what mainnet says now. Asks once, when it comes into view. */
function useMainnetNow() {
  const section = useRef<HTMLElement>(null);
  const [readings, setReadings] = useState<Record<string, Reading>>({});
  const [added, setAdded] = useState<string[] | null>(null);
  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return;
      observer.disconnect();
      void readFunds(
        map.funds,
        (code, reading) => setReadings((all) => ({ ...all, [code]: { ...all[code], ...reading } })),
        setAdded,
      );
    }, { rootMargin: '200px' });
    if (section.current) observer.observe(section.current);
    return () => observer.disconnect();
  }, []);
  return { section, readings, added };
}

/** The table a test of the contract writes and checks: every row is a fund that went through the vault. */
export function FundMap() {
  const { section, readings, added } = useMainnetNow();
  const [all, setAll] = useState(false);
  const funds = map.funds.map((fund) => ({ ...fund, ...readings[fund.code] })).sort((a, b) => worth(b) - worth(a));
  const billions = funds.filter((fund) => fund.code !== 'JQQQ').reduce((sum, fund) => sum + worth(fund), 0) / 1e9;
  const live = Object.values(readings).filter((reading) => reading.shares).length;

  return (
    <section className="section" id="funds" ref={section}>
      <div className="card depth">
        <h2 style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: '0.9rem' }}>
          <Landmark size={16} color="#38bdf8" aria-hidden />
          Whose funds it can take: {funds.length} real ones, tried one by one
        </h2>
        <p className="depth-line">
          <strong className="mono">${(Math.floor(billions * 10) / 10).toFixed(1)}B</strong> of tokenized funds on Stellar mainnet, and the same vault exits every one.
        </p>
        <p className="section-subtitle">
          On a copy of mainnet&rsquo;s ledger, with each issuer&rsquo;s own contract: 500 shares redeemed at the oracle&rsquo;s price, the issuer uses
          every power it has against the vault, and the liquidity provider still leaves with all the cash and a claim on every share that is left.
          The test sends nothing to mainnet, and none of these companies takes part.
        </p>
        <table className="month-runs">
          <thead><tr><th>Fund</th><th>On Stellar</th><th>Who prices it on the ledger</th><th>Issuer has to approve the vault</th></tr></thead>
          <tbody>
            {funds.slice(0, all ? undefined : FIRST).map((fund) => (
              <tr key={fund.code}>
                <td>{fund.code}, {COMPANY[fund.code]}</td>
                <td>{fund.code === 'JQQQ' ? `${compact.format(fund.shares)} shares` : `$${compact.format(worth(fund))}`}</td>
                <td>{fund.priced_by.map((name) => ORACLE[name] ?? name).join(' and ') || 'nobody yet'}</td>
                <td>{fund.asks_approval ? 'yes' : 'no'}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <button type="button" className="btn btn-sm" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? 'Show the largest ten' : `Show all ${funds.length}`}
        </button>
        <p className="section-subtitle" role="status">
          {live
            ? `Sizes read from mainnet just now for ${live} of ${funds.length} funds. `
            : `Sizes from the day of the test, ${day}, until mainnet answers. `}
          {added?.length === 0 && 'No other fund has joined the two oracles that price them since the test.'}
          {!!added?.length && `New on the oracles that price them, and not tried here yet: ${added.join(', ')}.`}
        </p>
        <p className="section-subtitle">
          Tried on ledger {map.ledger.toLocaleString('en-US')}, {day}. BENJI is counted at its $1.00 share price; JQQQ publishes no price on the
          ledger, so it is not in the total. For real money a fund should have two independent prices: on that day {two} of them did.
        </p>
      </div>
    </section>
  );
}
