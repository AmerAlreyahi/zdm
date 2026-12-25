// A small website and a stand-in for ZDM's bridge, for trying the built extension in a real browser.
import { createServer } from 'node:http';
import { chmodSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const BIG = 8_000_000;

/** `pace` sends each file over about that many milliseconds, so it is still on its way while ZDM is asked. */
export async function site() {
  const posts = [];
  const speed = { pace: 0 };
  const server = createServer((req, res) => {
    const path = req.url.split('?')[0];
    if (path === '/') {
      res.writeHead(200, { 'content-type': 'text/html', 'set-cookie': 'session=abc; Path=/; HttpOnly' });
      res.end(`<!doctype html><title>Files</title>
        <a id="big" href="/f/big.zip">big</a> <a id="small" href="/f/small.zip">small</a>
        <a href="/f/frame-01.tif">1</a> <a href="/f/frame-02.tif">2</a> <a href="/f/clip.mp4">c</a> <a href="/about.html">about</a>
        <form method="post" action="/export"><button id="form">Export</button></form>`);
      return;
    }
    if (req.method === 'POST') posts.push(path);
    const size = path.endsWith('small.zip') ? 1000 : BIG;
    res.writeHead(200, {
      'content-type': 'application/octet-stream', 'content-length': size,
      'content-disposition': `attachment; filename="${path === '/export' ? 'export.zip' : path.split('/').pop()}"`,
    });
    if (!speed.pace) return res.end(Buffer.alloc(size));
    let left = size;
    const step = Math.ceil(size / 20);
    const timer = setInterval(() => {
      const n = Math.min(step, left);
      left -= n;
      res.write(Buffer.alloc(n));
      if (!left) { clearInterval(timer); res.end(); }
    }, speed.pace / 20);
    res.on('close', () => clearInterval(timer));
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  return { server, posts, speed, url: `http://127.0.0.1:${server.address().port}` };
}

export function host(dir) {
  mkdirSync(dir, { recursive: true });
  const mode = join(dir, 'mode'), log = join(dir, 'log.jsonl'), script = join(dir, 'host.cjs'), bin = join(dir, 'host.sh');
  writeFileSync(script, `
const fs = require('fs');
let buf = Buffer.alloc(0);
process.stdin.on('data', (d) => {
  buf = Buffer.concat([buf, d]);
  if (buf.length < 4 || buf.length < 4 + buf.readUInt32LE(0)) return;
  const m = JSON.parse(buf.subarray(4, 4 + buf.readUInt32LE(0)));
  fs.appendFileSync(${JSON.stringify(log)}, JSON.stringify(m) + '\\n');
  const mode = fs.readFileSync(${JSON.stringify(mode)}, 'utf8');
  if (mode === 'silent') return setTimeout(() => process.exit(0), 9000);
  let r = { ok: true, ...(m.type === 'hello' ? { app: '0.1.0' } : m.type === 'add' ? { download: 7 } : m.type === 'addMany' ? { count: m.links.length } : {}) };
  if (mode === 'notrunning' || (mode === 'refuse' && m.type !== 'hello')) r = { ok: false, reason: mode, message: 'No room on the disk.' };
  const out = Buffer.from(JSON.stringify({ v: 1, id: m.id, ...r }));
  const head = Buffer.alloc(4); head.writeUInt32LE(out.length);
  process.stdout.write(Buffer.concat([head, out]), () => process.exit(0));
});`);
  writeFileSync(bin, `#!/bin/sh\nexec "${process.execPath}" "${script}"\n`);
  chmodSync(bin, 0o755);
  writeFileSync(mode, 'ok');
  return {
    bin,
    mode: (m) => writeFileSync(mode, m),
    take: () => {
      if (!existsSync(log)) return [];
      const all = readFileSync(log, 'utf8').trim().split('\n').map((l) => JSON.parse(l));
      rmSync(log);
      return all;
    },
  };
}
