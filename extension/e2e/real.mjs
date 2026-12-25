// The whole way with nothing standing in: Chromium, the built extension, and the real ZDM on the same screen.
// ZDM=path to zdm-desktop, CHROMIUM=path to a Chromium; needs DISPLAY, `npm run build` and playwright-core (see chromium.mjs).
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';

const here = fileURLToPath(new URL('.', import.meta.url));
const tmp = mkdtempSync(join(tmpdir(), 'zdm-real-'));
const home = join(tmp, 'home'), run = join(tmp, 'run');
mkdirSync(join(home, '.config/chromium'), { recursive: true });
mkdirSync(run, { mode: 0o700 });
const env = { ...process.env, HOME: home, XDG_RUNTIME_DIR: run, ICED_BACKEND: 'tiny-skia' };
for (const k of ['XDG_CONFIG_HOME', 'WAYLAND_DISPLAY', 'DBUS_SESSION_BUS_ADDRESS']) delete env[k];
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const ok = (what) => console.log(`ok  ${what}`);
async function until(f, what, ms = 15000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) { const v = await f(); if (v) return v; }
  throw new Error(`timed out: ${what}`);
}

// A site that gives the file only to somebody who signed in.
const file = randomBytes(12e6), sum = (b) => createHash('sha256').update(b).digest('hex');
const seen = [];
const site = createServer((q, a) => {
  if (q.url === '/') {
    a.setHeader('Set-Cookie', 'id=right; HttpOnly');
    a.setHeader('Content-Type', 'text/html');
    return a.end('<a id="f" href="/big.zip" download>file</a>');
  }
  seen.push({ cookie: q.headers.cookie, agent: q.headers['user-agent'], range: q.headers.range });
  if (q.headers.cookie !== 'id=right') { a.statusCode = 403; return a.end(); }
  const m = /bytes=(\d+)-(\d*)/.exec(q.headers.range ?? '');
  const [from, to] = m ? [Number(m[1]), Math.min(m[2] ? Number(m[2]) : file.length - 1, file.length - 1)] : [0, file.length - 1];
  a.writeHead(m ? 206 : 200, {
    'Content-Type': 'application/zip', 'Content-Length': to - from + 1, ETag: '"1"', 'Accept-Ranges': 'bytes',
    ...(m ? { 'Content-Range': `bytes ${from}-${to}/${file.length}` } : {}),
  });
  return a.end(file.subarray(from, to + 1));
}).listen(0, '127.0.0.1');
await new Promise((done) => site.once('listening', done));
const address = `http://127.0.0.1:${site.address().port}`;

const running = () => { try { return execFileSync('pgrep', ['-x', 'zdm-desktop'], { encoding: 'utf8' }).trim().split('\n'); } catch { return []; } };
assert.equal(running().length, 0, 'close ZDM first');
let context;
try {
  // ZDM tells the browser where it is, by itself.
  const zdm = spawn(process.env.ZDM, [], { env, stdio: 'ignore' });
  const note = join(home, '.config/chromium/NativeMessagingHosts/io.github.ameralreyahi.zdm.json');
  await until(() => existsSync(note) && existsSync(join(home, '.config/zdm/door.json')), 'ZDM is open');
  ok('Z-12.1 ZDM wrote its note for the browser');

  const ext = join(tmp, 'ext');
  cpSync(join(here, '../dist/chrome'), ext, { recursive: true });
  const m = JSON.parse(readFileSync(join(ext, 'manifest.json'), 'utf8'));
  m.permissions.push(...m.optional_permissions); m.host_permissions = m.optional_host_permissions;
  delete m.optional_permissions; delete m.optional_host_permissions;
  writeFileSync(join(ext, 'manifest.json'), JSON.stringify(m));
  const profile = join(tmp, 'profile'), files = join(tmp, 'files');
  mkdirSync(join(profile, 'Default'), { recursive: true }); mkdirSync(files);
  writeFileSync(join(profile, 'Default/Preferences'), JSON.stringify({ download: { default_directory: files, prompt_for_download: false }, safebrowsing: { enabled: false } }));
  // The test browser looks in its own profile. The file is ZDM's, unchanged: the name of the extension must fit.
  mkdirSync(join(profile, 'NativeMessagingHosts'));
  cpSync(note, join(profile, 'NativeMessagingHosts/io.github.ameralreyahi.zdm.json'));
  context = await chromium.launchPersistentContext(profile, {
    executablePath: process.env.CHROMIUM, env,
    args: [`--disable-extensions-except=${ext}`, `--load-extension=${ext}`],
  });
  const worker = context.serviceWorkers()[0] ?? await context.waitForEvent('serviceworker');
  const id = new URL(worker.url()).host;
  assert.ok(readFileSync(note, 'utf8').includes(id), `the extension has the name ZDM expects: ${id}`);
  const popup = await context.newPage();
  await popup.goto(`chrome-extension://${id}/popup.html`);
  await popup.getByText('Connected').waitFor();
  ok('Z-12.2 the popup says Connected');
  await popup.close();

  const page = await context.newPage();
  await (await context.newCDPSession(page)).send('Browser.setDownloadBehavior', { behavior: 'default' });
  await page.goto(address);
  const list = () => { try { return JSON.parse(readFileSync(join(home, '.config/zdm/downloads.json'), 'utf8')); } catch { return []; } };
  const take = async (n) => {
    await page.click('#f');
    return until(() => list().find((d, i) => i === n - 1 && d.state === 'done'), `download ${n} is done`);
  };
  const first = await take(1);
  assert.equal(sum(readFileSync(first.path)), sum(file));
  assert.ok(first.path.includes('/Archives/'), first.path);
  assert.deepEqual(readdirSync(files), [], 'the browser kept nothing');
  assert.ok(seen.filter((s) => s.range).every((s) => s.cookie === 'id=right' && /Chrom/.test(s.agent)));
  ok('Z-12.3 one click: ZDM has the file, whole, with the sign-in; the browser has none');
  for (const f of readdirSync(join(home, '.config/zdm'))) {
    assert.ok(!readFileSync(join(home, '.config/zdm', f), 'utf8').includes('id=right'), f);
  }
  ok('Z-12.4 the sign-in lies in no file');

  execFileSync(process.env.ZDM, ['--quit'], { env });
  await until(() => zdm.exitCode !== null, 'ZDM ends');
  ok('Z-12.5 the installer can end it');
  const second = await take(2);
  assert.equal(sum(readFileSync(second.path)), sum(file));
  assert.equal(running().length, 1);
  ok('Z-12.6 ZDM was closed: the click started it, and the file is there');
} finally {
  await context?.close();
  for (const pid of running()) process.kill(Number(pid));
  site.close();
  await sleep(500);
  rmSync(tmp, { recursive: true, force: true });
}
