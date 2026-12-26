import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';

const read = (p: string) => readFileSync(new URL(`../${p}`, import.meta.url), 'utf8');
const json = (p: string) => JSON.parse(read(p));
const en = json('_locales/en/messages.json'), ar = json('_locales/ar/messages.json');
const pages = readdirSync(new URL('../static', import.meta.url)).filter((f) => f.endsWith('.html'));
const code = readdirSync(new URL('../src', import.meta.url)).map((f) => read(`src/${f}`)).join('\n');

test('Z-13.9 English and Arabic have the same words with the same blanks', () => {
  assert.deepEqual(Object.keys(ar).sort(), Object.keys(en).sort());
  for (const k of Object.keys(en)) {
    assert.ok(ar[k].message, k);
    assert.deepEqual(ar[k].message.match(/\$\d/g)?.sort(), en[k].message.match(/\$\d/g)?.sort(), k);
  }
});

test('Z-13.9 every word a page asks for exists', () => {
  const used = new Set<string>();
  for (const p of pages) for (const m of read(`static/${p}`).matchAll(/data-i18n(?:-label|-ph)?="(\w+)"/g)) used.add(m[1]!);
  for (const m of code.matchAll(/\bt\('(\w+)'/g)) used.add(m[1]!);
  for (const u of used) assert.ok(en[u], u);
});

test('Z-13.10 no inline script, no remote code, no HTML from text', () => {
  for (const p of pages) {
    const h = read(`static/${p}`);
    assert.doesNotMatch(h, /<script(?![^>]*\bsrc="[a-z]+\.js")|\son\w+=|(src|href)="https?:/i, p);
  }
  assert.doesNotMatch(code, /innerHTML|outerHTML|insertAdjacentHTML|document\.write|\beval\(|new Function/);
});

test('Z-13.11 the two manifests ask the same, cookies and sites only when allowed', () => {
  const c = json('manifest.chrome.json'), f = json('manifest.firefox.json');
  for (const k of ['permissions', 'optional_permissions', 'optional_host_permissions', 'version'])
    assert.deepEqual(f[k], c[k], k);
  assert.equal(c.host_permissions, undefined);
  assert.ok(!c.permissions.includes('cookies'));
  // Mozilla's rule: what goes to a program on this computer counts too. The sign-in only when allowed.
  const told = f.browser_specific_settings.gecko.data_collection_permissions;
  assert.deepEqual(told, { required: ['browsingActivity', 'websiteActivity'], optional: ['authenticationInfo'] });
  const readme = read('README.md');
  for (const p of [...c.permissions, ...c.optional_permissions, ...c.optional_host_permissions])
    assert.ok(readme.includes(`\`${p}\``), `README explains ${p}`);
  assert.equal(c.version, json('package.json').version);
});
