import assert from 'node:assert/strict';
import { test } from 'node:test';
import { sell } from './depth.ts';

const book = [
  { price: 2, usdc: 100 },
  { price: 1, usdc: 30 },
];

test('the best order pays first, and in full', () => {
  assert.equal(sell(book, 60), 60);
  assert.equal(sell(book, 100), 100);
});

test('the next order pays its own, lower price', () => {
  assert.equal(sell(book, 120), 110); // 60 tokens: 50 at $2, then 10 at $1
});

test('past the last order nothing more is paid', () => {
  assert.equal(sell(book, 1000), 130);
});

test('without an order nothing is sold', () => {
  assert.equal(sell([], 1000), 0);
});
