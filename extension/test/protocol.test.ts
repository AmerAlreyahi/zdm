import { test } from 'node:test';
import assert from 'node:assert/strict';
import { HOST, parseReply, request, send, status } from '../src/protocol.ts';

test('Z-13.3 messages carry v 1 and their own id', () => {
  const a = request({ type: 'hello', browser: 'Chrome', version: '1' });
  const b = request({ type: 'open', what: 'app' });
  assert.equal(HOST, 'io.github.ameralreyahi.zdm');
  assert.equal(a.v, 1);
  assert.notEqual(a.id, b.id);
});

test('Z-13.3 a good answer is read, extra fields are dropped', () => {
  assert.deepEqual(parseReply('add', 'x', { v: 1, id: 'x', ok: true, download: 7, extra: '<b>' }), { ok: true, download: 7 });
  assert.deepEqual(parseReply('hello', 'x', { v: 1, id: 'x', ok: true, app: '1.0.0' }), { ok: true, app: '1.0.0' });
  assert.deepEqual(parseReply('addMany', 'x', { v: 1, id: 'x', ok: true, count: 3 }), { ok: true, count: 3 });
  assert.deepEqual(parseReply('add', 'x', { v: 1, id: 'x', ok: false, reason: 'no-space', message: 'Disk full' }), { ok: false, reason: 'no-space', message: 'Disk full' });
});

test('Z-13.3 anything else is not an answer', () => {
  const bad: unknown[] = [null, 'ok', 3, [], {},
    { v: 2, id: 'x', ok: true, download: 1 },
    { v: 1, id: 'y', ok: true, download: 1 },
    { v: 1, id: 'x', ok: 'true', download: 1 },
    { v: 1, id: 'x', ok: true },
    { v: 1, id: 'x', ok: true, download: {} },
    { v: 1, id: 'x', ok: true, download: -1 },
    { v: 1, id: 'x', ok: false },
    { v: 1, id: 'x', ok: false, reason: 'r', message: 'm'.repeat(2000) },
  ];
  for (const b of bad) assert.equal(parseReply('add', 'x', b), null, JSON.stringify(b));
});

const ask = (answer: (m: { id: string }) => Promise<unknown>) =>
  send(request({ type: 'add', url: 'https://a.example/f' }), (_h, m) => answer(m as { id: string }), 20);

test('Z-13.1 no answer in time is a refusal', async () => {
  const r = await ask(() => new Promise(() => {}));
  assert.equal(r.ok, false);
  assert.equal(!r.ok && r.reason, 'timeout');
});

test('Z-13.1 an error and a broken answer are refusals', async () => {
  for (const [f, reason] of [
    [() => Promise.reject(new Error('Specified native messaging host not found.')), 'not-installed'],
    [() => Promise.reject(new Error('No such native application io.github.ameralreyahi.zdm')), 'not-installed'],
    [() => Promise.reject(new Error('Native host has exited.')), 'not-running'],
    [() => Promise.resolve({ ok: true }), 'bad-reply'],
    [() => { throw new Error('boom'); }, 'not-running'],
  ] as const) {
    const r = await ask(f as () => Promise<unknown>);
    assert.equal(!r.ok && r.reason, reason);
  }
});

test('Z-13.5 the window knows connected, not running and not installed', () => {
  assert.equal(status({ ok: true, app: '1' }), 'connected');
  assert.equal(status({ ok: false, reason: 'not-installed', message: '' }), 'not-installed');
  assert.equal(status({ ok: false, reason: 'not-running', message: '' }), 'not-running');
  assert.equal(status({ ok: false, reason: 'timeout', message: '' }), 'not-running');
});
