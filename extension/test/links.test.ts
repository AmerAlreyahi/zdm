import { test } from 'node:test';
import assert from 'node:assert/strict';
import { kindOf, matches, nameOf, tidy } from '../src/links.ts';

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
