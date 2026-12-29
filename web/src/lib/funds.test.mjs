import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { unseen } from './funds.ts';

const { funds } = JSON.parse(readFileSync(new URL('../../../contracts/clearexit_vault/tests/funds.json', import.meta.url)));
const XLM = 'CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA';

test('only a token nobody has looked at counts as new', () => {
  const known = funds.map((fund) => ['Stellar', fund.contract]);
  assert.deepEqual(unseen([...known, ['Stellar', XLM], ['Other', 'EUR']], funds), []);
  assert.deepEqual(unseen([...known, ['Stellar', 'NEW'], ['Stellar', 'NEW']], funds), ['NEW']);
});
