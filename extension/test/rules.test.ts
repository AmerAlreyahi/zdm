import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isOff, isWeb, normalizeSite, PostSeen, shouldCatch, type Item, type Ctx, referrerFor } from '../src/rules.ts';

const now = Date.parse('2026-01-01T12:00:00Z');
const item = (o: Partial<Item> = {}): Item => ({
  id: 1, url: 'https://files.example.com/a.zip', finalUrl: 'https://files.example.com/a.zip',
  referrer: 'https://www.example.com/page', totalBytes: 50e6, incognito: false,
  state: 'in_progress', startTime: '2026-01-01T11:59:59Z', ...o,
});
const ctx = (o: Partial<Ctx> = {}): Ctx => ({
  enabled: true, minBytes: 5e6, off: [], incognito: false, selfId: 'me', posted: () => false, now, ...o,
});
const caught = (i: Partial<Item> = {}, c: Partial<Ctx> = {}) => shouldCatch(item(i), ctx(c));

test('Z-13.2 a big web download is caught', () => {
  assert.equal(caught(), true);
  assert.equal(caught({ totalBytes: -1 }), true, 'a size the browser does not know yet');
});

test('Z-13.2 only http and https addresses are caught', () => {
  for (const url of ['blob:https://example.com/1', 'data:text/plain,x', 'file:///tmp/a', 'chrome-extension://abc/a', 'moz-extension://abc/a', 'ftp://example.com/a', 'nonsense']) {
    assert.equal(isWeb(url), false, url);
    assert.equal(caught({ url, finalUrl: url }), false, url);
    assert.equal(caught({ finalUrl: url }), false, `redirect to ${url}`);
  }
});

test('Z-13.2 private windows only when the person allowed it', () => {
  assert.equal(caught({ incognito: true }), false);
  assert.equal(caught({ incognito: true }, { incognito: true }), true);
});

test('Z-13.2 a download made by a form is left alone', () => {
  const url = 'https://files.example.com/export';
  const seen = new PostSeen();
  seen.add(url, now);
  const posted = (u: string) => seen.has(u, now);
  assert.equal(caught({ url, finalUrl: url }, { posted }), false);
  assert.equal(caught({ url, finalUrl: 'https://files.example.com/a.zip' }, { posted }), false, 'form, then redirect');
  assert.equal(caught({}, { posted }), true);
});

test('Z-13.2 form addresses survive a restart and are bounded', () => {
  const seen = new PostSeen();
  for (let i = 0; i < 80; i++) seen.add(`https://a.example/${i}`, now);
  const again = new PostSeen(seen.entries());
  assert.equal(again.entries().length, 50);
  assert.equal(again.has('https://a.example/79', now), true);
  assert.equal(again.has('https://a.example/79', now + 11 * 60_000), false);
});

test('Z-13.2 small files, our own, old and finished downloads are left alone', () => {
  assert.equal(caught({ totalBytes: 1000 }), false);
  assert.equal(caught({ byExtensionId: 'me' }), false);
  assert.equal(caught({ byExtensionId: 'other' }), true);
  assert.equal(caught({ startTime: '2025-12-31T11:00:00Z' }), false);
  assert.equal(caught({ state: 'complete' }), false);
  assert.equal(caught({}, { enabled: false }), false);
});

test('Z-13.6 a site that is off covers its subdomains, by page or by file', () => {
  assert.equal(isOff('a.example.com', ['example.com']), true);
  assert.equal(isOff('badexample.com', ['example.com']), false);
  assert.equal(caught({}, { off: ['www.example.com'] }), false, 'the page');
  assert.equal(caught({}, { off: ['files.example.com'] }), false, 'the file');
  assert.equal(caught({}, { off: ['other.org'] }), true);
});

test('Z-13.6 a typed site becomes a host name', () => {
  assert.equal(normalizeSite(' https://Mail.Example.com/inbox?x=1 '), 'mail.example.com');
  assert.equal(normalizeSite('example.com'), 'example.com');
  for (const bad of ['', '  ', 'two words', 'http://', 'file:///etc']) assert.equal(normalizeSite(bad), null, bad);
});

test('another site only learns where the person came from, not the whole address', () => {
  const page = 'https://u:p@mail.example/inbox?token=1#x';
  assert.equal(referrerFor(page, 'https://files.example/a.zip'), 'https://mail.example/');
  assert.equal(referrerFor(page, 'https://mail.example/a.zip'), 'https://mail.example/inbox?token=1');
  assert.equal(referrerFor(page, 'http://mail.example/a.zip'), '');
  assert.equal(referrerFor('about:blank', 'https://a.example/'), '');
});
