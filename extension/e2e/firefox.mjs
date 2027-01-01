// The built extension in a real Firefox, driven over WebDriver BiDi with no extra packages.
// Needs `npm run build`. FIREFOX=path to a Firefox binary. Uses its own empty profile and home folder.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { BIG, host, site } from './fake.mjs';

const here = fileURLToPath(new URL('.', import.meta.url));
const shots = join(here, 'shots');
mkdirSync(shots, { recursive: true });
const tmp = mkdtempSync(join(tmpdir(), 'zdm-ff-'));
const profile = join(tmp, 'profile'), home = join(tmp, 'home'), files = join(tmp, 'files');
for (const d of [profile, home, files, join(home, '.mozilla/native-messaging-hosts')]) mkdirSync(d, { recursive: true });
const web = await site();
const bridge = host(join(tmp, 'bridge'));
const ID = 'zero-download-manager@ameralreyahi.github.io', UUID = '11111111-2222-4333-8444-555555555555';
writeFileSync(join(home, '.mozilla/native-messaging-hosts/io.github.ameralreyahi.zdm.json'), JSON.stringify({
  name: 'io.github.ameralreyahi.zdm', description: 'test', path: bridge.bin, type: 'stdio', allowed_extensions: [ID],
}));
const prefs = {
  'browser.download.folderList': 2, 'browser.download.dir': files, 'browser.download.useDownloadDir': true,
  'browser.download.always_ask_before_handling_new_types': false, 'browser.shell.checkDefaultBrowser': false,
  'extensions.webextensions.uuids': JSON.stringify({ [ID]: UUID }),
};
writeFileSync(join(profile, 'user.js'), Object.entries(prefs).map(([k, v]) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(v)});`).join('\n'));

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const ok = (name) => console.log(`ok  ${name}`);
async function until(f, what, ms = 15000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) {
    const v = await f();
    if (v) return v;
  }
  throw new Error(`timed out: ${what}`);
}

const firefox = spawn(process.env.FIREFOX ?? 'firefox', ['--headless', '--no-remote', '--profile', profile, '--remote-debugging-port', '0'],
  { env: { ...process.env, HOME: home, MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: '1' }, stdio: ['ignore', 'pipe', 'pipe'] });
let said = '';
firefox.stderr.on('data', (d) => { said += d; });
let failed = false;
try {
  const address = await until(() => /WebDriver BiDi listening on (ws:\S+)/.exec(said)?.[1], 'Firefox start', 30000);
  const socket = new WebSocket(`${address}/session`);
  await new Promise((done, no) => { socket.onopen = done; socket.onerror = no; });
  const waiting = new Map();
  let next = 0;
  socket.onmessage = (e) => { const m = JSON.parse(e.data); waiting.get(m.id)?.(m); };
  const call = (method, params = {}) => new Promise((done, no) => {
    const id = ++next;
    waiting.set(id, (m) => (m.type === 'success' ? done(m.result) : no(new Error(`${method}: ${m.message}`))));
    socket.send(JSON.stringify({ id, method, params }));
  });
  await call('session.new', { capabilities: {} });
  const install = async (path) => (await call('webExtension.install', { extensionData: { type: 'path', path } })).extension;
  const plain = await install(join(here, '../dist/firefox'));
  const tab = (await call('browsingContext.create', { type: 'tab' })).context;
  const go = (context, url) => call('browsingContext.navigate', { context, url, wait: 'complete' });
  const run = async (context, expression) => {
    const r = await call('script.evaluate', { expression, target: { context }, awaitPromise: true, userActivation: true });
    if (r.type === 'exception') throw new Error(r.exceptionDetails.text);
    return r.result.value;
  };
  const picture = async (context, name) => {
    const { data } = await call('browsingContext.captureScreenshot', { context });
    writeFileSync(join(shots, `${name}.png`), Buffer.from(data, 'base64'));
  };
  const click = async (id) => { await go(tab, `${web.url}/`); await run(tab, `document.getElementById('${id}').click()`); };
  const whole = (name) => existsSync(join(files, name)) && statSync(join(files, name)).size === BIG && !existsSync(join(files, `${name}.part`));
  const clear = () => { for (const f of readdirSync(files)) rmSync(join(files, f)); bridge.take(); };
  const adds = () => bridge.take().filter((m) => m.type === 'add');

  // Firefox gives host access from the manifest only when asked, so allow it the way the person would.
  await sleep(1000);
  await click('big');
  await until(() => whole('big.zip'), 'download without access');
  assert.equal(adds().length, 0);
  ok('without the permission nothing is caught and Firefox finishes');
  clear();
  await call('webExtension.uninstall', { extension: plain });

  // WebDriver can't answer the permission question, so this copy has the access from the start.
  const granted = join(tmp, 'granted');
  cpSync(join(here, '../dist/firefox'), granted, { recursive: true });
  const manifest = JSON.parse(readFileSync(join(granted, 'manifest.json'), 'utf8'));
  manifest.permissions.push(...manifest.optional_permissions);
  manifest.host_permissions = manifest.optional_host_permissions;
  const told = manifest.browser_specific_settings.gecko.data_collection_permissions;
  told.required.push(...told.optional);
  delete told.optional;
  delete manifest.optional_permissions;
  delete manifest.optional_host_permissions;
  writeFileSync(join(granted, 'manifest.json'), JSON.stringify(manifest));
  await install(granted);
  // WebDriver may not open extension pages, so use the one the extension opens itself after installing.
  const tree = async () => (await call('browsingContext.getTree', {})).contexts;
  const page = (await until(async () => (await tree()).find((c) => c.url.endsWith('welcome.html')), 'welcome tab')).context;
  await sleep(1000);

  const listed = () => run(page, 'browser.downloads.search({}).then((l) => l.length)');
  const before = await listed(); // the one from before the permission
  web.speed.pace = 4000;
  await click('big');
  const sent = await until(() => adds()[0], 'add');
  assert.equal(sent.url, `${web.url}/f/big.zip`);
  assert.equal(sent.name, 'big.zip');
  assert.equal(sent.cookies, 'session=abc');
  assert.equal(sent.referrer, `${web.url}/`);
  await sleep(1500);
  assert.deepEqual(readdirSync(files), []);
  assert.equal(await listed(), before);
  ok('Z-11.1 caught: ZDM got it, Firefox cancelled and erased its own');
  clear();

  web.speed.pace = 0;
  await click('big');
  await until(() => adds()[0], 'add');
  await sleep(1500);
  assert.ok(whole('big.zip'));
  ok('Z-11.1 a file that arrived before ZDM answered stays: two copies, nothing lost');
  clear();

  web.speed.pace = 2000;
  for (const mode of ['refuse', 'silent']) {
    bridge.mode(mode);
    await click('big');
    await until(() => whole('big.zip'), mode);
    await sleep(mode === 'silent' ? 6000 : 500);
    assert.ok(whole('big.zip'), 'still there after the wait');
    ok(`Z-11.1 ${mode === 'silent' ? 'no answer' : 'refused'}: Firefox keeps the whole file`);
    clear();
  }
  bridge.mode('ok');

  await click('form');
  await until(() => whole('export.zip'), 'form');
  await sleep(500);
  assert.equal(adds().length, 0);
  ok('Z-13.2 a form download is left to Firefox');
  clear();

  // the same tab moves on to the other pages by itself
  await run(page, 'location.reload()');
  await sleep(1500);
  await picture(page, 'firefox-welcome');
  await run(page, `location.href = 'popup.html'`);
  await sleep(1500);
  assert.equal(await run(page, `document.getElementById('panel').dataset.state`), 'connected');
  await picture(page, 'firefox-popup');
  ok('the welcome page and the popup open and reach the bridge');
} catch (e) {
  failed = true;
  console.error(e);
  console.error(said.slice(-3000));
} finally {
  firefox.kill();
  web.server.close();
  await sleep(1000);
  rmSync(tmp, { recursive: true, force: true });
  process.exit(failed ? 1 : 0);
}
