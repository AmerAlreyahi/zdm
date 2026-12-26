// Builds dist/chrome (also Edge) and dist/firefox from one source. Fonts and colours come from design/.
import * as esbuild from 'esbuild';
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

process.chdir(fileURLToPath(new URL('.', import.meta.url)));

// The same rows themes.py makes the app's colours from: Iris by night, Mist by day.
const themes = readFileSync('../design/source/themes.py', 'utf8');
function theme(key) {
  const row = themes.match(new RegExp(`\\('${key}',[^\\n]*?,[01],((?:'[0-9A-F]{6}',?){8})\\)`));
  if (!row) throw new Error(`theme ${key} not found in themes.py`);
  const [bg, panel, card, raised, fg, fg2, fg3, accent] = row[1].match(/[0-9A-F]{6}/g);
  const light = key === 'mist';
  const rgb = [0, 2, 4].map((i) => parseInt(accent.slice(i, i + 2), 16)).join(',');
  const line = light ? '22,24,29' : '255,255,255';
  const state = light ? '--good:#0B6243;--warn:#854206;--bad:#A32A36' : '--good:#5AD4A3;--warn:#F0A35E;--bad:#EF7B84';
  return `:root{color-scheme:${light ? 'light' : 'dark'};--bg:#${bg};--card:#${card};--raised:#${raised};--sunk:#${light ? raised : bg};`
    + `--hover:rgba(${line},.05);--line:rgba(${line},${light ? 0.09 : 0.08});--line-2:rgba(${line},${light ? 0.18 : 0.16});`
    + `--fg:#${fg};--fg-2:#${fg2};--fg-3:#${fg3};--gold:#${accent};--gold-soft:rgba(${rgb},${light ? 0.12 : 0.16});${state};`
    + `--primary:#${fg};--on-primary:#${light ? panel : bg}}`;
}

const FONTS = [['IBM Plex Sans', 'IBMPlexSans'], ['IBM Plex Sans Arabic', 'IBMPlexSansArabic']];
const WEIGHTS = [['Regular', 400], ['Medium', 500], ['SemiBold', 600]];

rmSync('dist', { recursive: true, force: true });
for (const target of ['chrome', 'firefox']) {
  const out = `dist/${target}`;
  mkdirSync(`${out}/fonts`, { recursive: true });
  cpSync('static', out, { recursive: true });
  cpSync('_locales', `${out}/_locales`, { recursive: true });
  cpSync(`manifest.${target}.json`, `${out}/manifest.json`);
  cpSync('../design/fonts/OFL-IBM-Plex.txt', `${out}/fonts/OFL-IBM-Plex.txt`);
  let faces = '';
  for (const [family, file] of FONTS) for (const [name, weight] of WEIGHTS) {
    cpSync(`../design/fonts/${file}-${name}.ttf`, `${out}/fonts/${file}-${name}.ttf`);
    faces += `@font-face{font-family:"${family}";font-weight:${weight};src:url(fonts/${file}-${name}.ttf)}\n`;
  }
  writeFileSync(`${out}/fonts.css`, faces);
  writeFileSync(`${out}/theme.css`, `${theme('iris')}\n@media(prefers-color-scheme:light){${theme('mist')}}\n`);
  await esbuild.build({
    entryPoints: ['background', 'popup', 'options', 'welcome', 'caught'].map((n) => `src/${n}.ts`),
    outdir: out, bundle: true, format: 'iife', charset: 'utf8',
    target: target === 'chrome' ? 'chrome116' : 'firefox140',
  });
}

// For the store: it gives its own key, and takes none.
cpSync('dist/chrome', 'dist/chrome-store', { recursive: true });
const { key, ...manifest } = JSON.parse(readFileSync('manifest.chrome.json', 'utf8'));
writeFileSync('dist/chrome-store/manifest.json', JSON.stringify(manifest, null, 2));
