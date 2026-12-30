import assert from 'node:assert/strict';
import { test } from 'node:test';
import { rpc } from '@stellar/stellar-sdk';
import { patient, patientJson } from './patient.ts';

/** A server whose answers to one method are given in advance; an Error is thrown. */
function scripted(answers) {
  const server = new rpc.Server('https://rpc.test');
  const asked = {};
  for (const [method, list] of Object.entries(answers)) {
    server[method] = async () => {
      const answer = list[Math.min(asked[method] ?? 0, list.length - 1)];
      asked[method] = (asked[method] ?? 0) + 1;
      if (answer.code) throw answer;
      return answer;
    };
  }
  return { server: patient(server, 0), asked };
}
const busy = { code: -32004, message: 'preflight queue full; retry later' };

test('a busy server is asked again', async () => {
  const { server, asked } = scripted({ simulateTransaction: [busy, busy, { latestLedger: 5 }] });
  assert.equal((await server.simulateTransaction()).latestLedger, 5);
  assert.equal(asked.simulateTransaction, 3);
});

test('a server that never answers is reported, with its reason', async () => {
  const { server } = scripted({ simulateTransaction: [busy] });
  await assert.rejects(server.simulateTransaction(), /not answering \(simulateTransaction\): preflight queue full/);
});

test('a contract that refuses is not asked twice', async () => {
  const { server, asked } = scripted({ simulateTransaction: [{ error: 'Error(Contract, #3)', latestLedger: 5 }] });
  await server.simulateTransaction();
  assert.equal(asked.simulateTransaction, 1);
});

test('after a confirmed transaction, an older ledger is not believed', async () => {
  const { server, asked } = scripted({
    getTransaction: [{ status: 'SUCCESS', ledger: 10, latestLedger: 10 }],
    simulateTransaction: [{ latestLedger: 9 }, { latestLedger: 10 }],
    _getLedgerEntries: [{ latestLedger: 8, entries: [] }, { latestLedger: 11, entries: [] }],
  });
  assert.equal((await server.simulateTransaction()).latestLedger, 9);
  await server.getTransaction();
  asked.simulateTransaction = 0;
  assert.equal((await server.simulateTransaction()).latestLedger, 10);
  assert.equal((await server.getLedgerEntries()).latestLedger, 11);
});

test('a busy web server is asked again, and one that says no is not', async (t) => {
  const answers = [new Response('', { status: 429 }), new Response('', { status: 503 }), Response.json({ ok: 1 }), new Response('', { status: 404 })];
  const asked = t.mock.method(globalThis, 'fetch', async () => answers.shift());
  assert.deepEqual(await patientJson('https://example.org/a', undefined, 0), { ok: 1 });
  assert.equal(asked.mock.callCount(), 3);
  await assert.rejects(patientJson('https://example.org/a', undefined, 0), /example.org answered 404/);
  assert.equal(asked.mock.callCount(), 4);
});
