import { test } from 'node:test';
import assert from 'node:assert/strict';
import { finish, takeOver, type Deps } from '../src/catch.ts';
import type { Reply } from '../src/protocol.ts';

function fake(reply: () => Promise<Reply>, o: { state?: string; cancelFails?: boolean } = {}) {
  const log: string[] = [];
  const journal = new Set<number>();
  const deps: Deps = {
    ask: async () => { log.push('ask'); return reply(); },
    remember: async (id) => { log.push('remember'); journal.add(id); },
    forget: async (id) => { log.push('forget'); journal.delete(id); },
    remembered: async () => [...journal],
    cancel: async () => { if (o.cancelFails) throw new Error('no'); log.push('cancel'); },
    state: async () => o.state ?? 'interrupted',
    erase: async () => { log.push('erase'); },
  };
  return { log, journal, deps };
}

test('Z-13.1 the browser download is cancelled only after ZDM says it has it', async () => {
  const f = fake(async () => ({ ok: true, download: 4 }));
  const r = await takeOver(1, f.deps);
  assert.deepEqual(r, { ok: true, download: 4 });
  assert.deepEqual(f.log, ['ask', 'remember', 'cancel', 'erase', 'forget']);
});

test('Z-13.1 a refusal, a timeout or an error leaves the browser alone', async () => {
  for (const reply of [
    async (): Promise<Reply> => ({ ok: false, reason: 'no-space', message: '' }),
    async (): Promise<Reply> => ({ ok: false, reason: 'timeout', message: '' }),
    async (): Promise<Reply> => { throw new Error('boom'); },
  ]) {
    const f = fake(reply);
    assert.equal((await takeOver(1, f.deps))?.ok ?? false, false);
    assert.deepEqual(f.log, ['ask']);
  }
});

test('Z-13.1 a file the browser already finished is not erased', async () => {
  const f = fake(async () => ({ ok: true, download: 4 }), { state: 'complete' });
  await takeOver(1, f.deps);
  assert.deepEqual(f.log, ['ask', 'remember', 'cancel', 'forget']);
  assert.equal(f.journal.size, 0);
});

test('Z-11.2 worker restarted after ZDM said yes: the cancel is finished', async () => {
  const f = fake(async () => ({ ok: true }));
  f.journal.add(9);
  await finish(f.deps);
  assert.deepEqual(f.log, ['cancel', 'erase', 'forget']);
});

test('Z-11.2 worker restarted before an answer: nothing is cancelled', async () => {
  const f = fake(async () => ({ ok: true }));
  await finish(f.deps);
  assert.deepEqual(f.log, []);
});

test('Z-13.1 a cancel that fails is not reported as taken', async () => {
  const f = fake(async () => ({ ok: true, download: 1 }), { cancelFails: true });
  assert.equal(await takeOver(1, f.deps), null);
  assert.deepEqual(f.log, ['ask', 'remember', 'forget']);
});
