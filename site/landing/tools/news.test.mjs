// node --test site/landing/tools/news.test.mjs: the news feed's checks (docs/adr/0104), and that the real source passes them.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { buildNews } from '../src/news.mjs';

const item = (o = {}) => ({ id: 'a-1.0', date: '2027-01-02', title: 'A title', summary: 'A line.', url: 'https://skyctl.app/install/', ...o });
const refuses = (items, re) => assert.throws(() => buildNews({ items }), re);

test('the real source builds, newest first, with only the schema fields', () => {
  const src = JSON.parse(fs.readFileSync(new URL('../src/data/news.json', import.meta.url), 'utf8'));
  const out = JSON.parse(buildNews(src));
  assert.equal(out.version, 1);
  assert.equal(out.updated, out.items[0].date);
  for (const it of out.items) assert.deepEqual(Object.keys(it).filter((k) => !['id', 'date', 'title', 'summary', 'url', 'min_app_version'].includes(k)), []);
});
test('markup and control characters are refused', () => { refuses([item({ title: '<b>x</b>' })], /markup/); refuses([item({ summary: 'a\u0007b' })], /control/); });
test('only https links to the three hosts', () => {
  refuses([item({ url: 'http://skyctl.app/' })], /https/);
  refuses([item({ url: 'https://evil.example/' })], /host/);
  refuses([item({ url: 'javascript:alert(1)' })], /https/);
});
test('ids are unique and plain, dates are newest first', () => {
  refuses([item(), item()], /twice/);
  refuses([item({ id: 'A B' })], /id/);
  refuses([item({ id: 'a', date: '2027-01-01' }), item({ id: 'b', date: '2027-01-02' })], /newest first/);
});
test('lengths, count and min_app_version', () => {
  refuses([item({ title: 'x'.repeat(81) })], /at most 80/);
  refuses([item({ summary: 'x'.repeat(281) })], /at most 280/);
  refuses(Array.from({ length: 21 }, (_, i) => item({ id: `n${i}` })), /at most 20/);
  refuses([item({ min_app_version: '1.0' })], /X.Y.Z/);
  assert.equal(JSON.parse(buildNews({ items: [item({ min_app_version: '0.2.0' })] })).items[0].min_app_version, '0.2.0');
});
