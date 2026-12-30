import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parseLog, poolBids, room, sell } from './depth.ts';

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

test('a pool cut into small orders pays what the pool itself would', () => {
  // Aquarius, USDY, 30 December 2026: the contract quoted $90,991 for 86,321.3 tokens
  const [tokens, usdc, fee] = [884_458, 1_024_229, 0.001];
  const orders = poolBids(tokens, usdc, fee);
  const net = 86_321.3 * (1 - fee);
  const exact = (usdc * net) / (tokens + net);
  assert.ok(Math.abs(sell(orders, 86_321.3 * orders[0].price) - exact) < exact * 0.001);
  assert.ok(Math.abs(exact - 90_991) < 100);
});

test('the room is the largest sale within the loss', () => {
  assert.equal(Math.round(room(book, 0.05)), 111); // 100 at $2, then 11.11 at half: 105.56 of 111.11
  assert.ok(sell(book, room(book, 0.05)) >= room(book, 0.05) * 0.95);
  assert.equal(room([], 0.05), 0);
});

test('the log is read in order, and a broken line does not hide the others', () => {
  const log = ['{"at":"2026-12-30T23:00:00Z","sellable":2}', '{"at":"2026-12-30T22:00:00Z","sellable":1}', '{"at":"2026', '{"at":"2026-12-30T21:00:00Z"}', ''];
  assert.deepEqual(parseLog(log.join('\n')).map((row) => row.sellable), [1, 2]);
});
