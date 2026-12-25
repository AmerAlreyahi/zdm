import { test } from 'node:test';
import assert from 'node:assert/strict';
import { kindOf, matches, nameOf, plainName, tidy } from '../src/links.ts';

test('Z-13.7 only web links, once each, named from the address', () => {
  const l = tidy([
    { url: 'https://a.example/f/earth%20frames.zip?x=1' }, { url: 'https://a.example/f/earth%20frames.zip?x=1' },
    { url: 'javascript:alert(1)' }, { url: 'data:text/plain,a' }, { url: 'https://a.example/' },
    { url: 5 as unknown as string },
  ]);
  assert.deepEqual(l.map((x) => x.name), ['earth frames.zip', 'a.example']);
  assert.equal(nameOf('https://a.example/%E0%A4%A'), '%E0%A4%A');
});

test('Z-13.7 kinds', () => {
  assert.equal(kindOf('a.JPG'), 'image');
  assert.equal(kindOf('a.mkv'), 'video');
  assert.equal(kindOf('a.zip'), 'file');
  assert.equal(kindOf('index.html'), 'page');
  assert.equal(kindOf('about'), 'page');
});

test('Z-13.7 filter takes text or a pattern', () => {
  assert.equal(matches('frame-01.tif', 'frame-*.tif'), true);
  assert.equal(matches('frame-01.tiff', 'frame-??.tif'), false);
  assert.equal(matches('Press-Notes.pdf', 'notes'), true);
  assert.equal(matches('a+b(1).zip', '(1)'), true);
  assert.equal(matches('x', ''), true);
});

test('a name is never more than a file name', () => {
  assert.equal(nameOf('https://a.example/x/..%2F..%2Fetc%2Fpasswd'), 'passwd');
  assert.equal(nameOf('https://a.example/x/%2e%2e%5cboot.ini'), 'boot.ini');
  for (const bad of ['%2F', '%00', '..%2F..', '%E2%80%AE']) assert.equal(nameOf(`https://a.example/${bad}`), 'a.example', bad);
  assert.equal(plainName('C:\\Users\\me\\a.zip'), 'a.zip');
  assert.equal(plainName('gpj\u202eexe.jpg'), 'gpjexe.jpg');
});
