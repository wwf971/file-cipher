// The words of the page (src/i18n.js): every text drawn has its Japanese and its Chinese. The texts are
// found where they are written: t('…') where they are drawn, mark('…') where they stand in a constant,
// and in the core what it says of an algorithm, of a way of stretching a key and of a kind of key
// (note: "…"), which the page draws translated, and what it says when a key does not open a file.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { JA } from '../src/i18n-ja.js';
import { ZH } from '../src/i18n-zh.js';

const here = path.dirname(fileURLToPath(import.meta.url));
const src = path.join(here, '..', 'src');
const core = path.join(here, '..', '..', '..', 'core', 'src');
const read = (file) => fs.readFileSync(file, 'utf8');

// what the core says that the page draws translated: found in the core by these beginnings
const CORE_SAID_LIST = ['The key does not open this file.', 'The key opens this file, but', 'There is nothing to encrypt', 'The settings say one folder', 'What it was made of is no longer there.'];

export function wordList() {
  const found = new Set();
  const add = (text) => found.add(text.replace(/\\'/g, "'").replace(/\\"/g, '"').replace(/\\\\/g, '\\'));
  const fileList = fs.readdirSync(src, { recursive: true }).map(String).filter((name) => /\.jsx?$/.test(name) && !/i18n/.test(name));
  for (const name of fileList) {
    const text = read(path.join(src, name));
    for (const match of text.matchAll(/\b(?:t|mark)\(\s*'((?:[^'\\]|\\.)*)'/g)) add(match[1]);
  }
  for (const [file, pattern] of [['suite.rs', /note: "((?:[^"\\]|\\.)*)"/g], ['kdf.rs', /note: "((?:[^"\\]|\\.)*)"/g], ['keygen.rs', /(?:note|label): "((?:[^"\\]|\\.)*)"/g]]) {
    for (const match of read(path.join(core, file)).matchAll(pattern)) add(match[1]);
  }
  const coreText = fs.readdirSync(core).filter((name) => name.endsWith('.rs')).map((name) => read(path.join(core, name))).join('\n');
  for (const begin of CORE_SAID_LIST) {
    const match = coreText.match(new RegExp(`"(${begin.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?:[^"\\\\]|\\\\.)*)"`));
    assert.ok(match, `the core no longer says: ${begin}`);
    add(match[1]);
  }
  return [...found];
}

test('every word of the page has its Japanese and its Chinese', () => {
  const list = wordList();
  assert.ok(list.length > 150, `only ${list.length} words found: the page is read wrong`);
  assert.deepEqual(list.filter((text) => JA[text] === undefined), [], 'no Japanese');
  assert.deepEqual(list.filter((text) => ZH[text] === undefined), [], 'no Chinese');
});

test('a translation keeps the values of its text', () => {
  for (const [name, dictionary] of [['ja', JA], ['zh', ZH]]) {
    for (const [text, said] of Object.entries(dictionary)) {
      const valueList = (one) => [...one.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort();
      assert.deepEqual(valueList(said), valueList(text), `${name}: ${text}`);
    }
  }
});

test('the dictionaries hold the same words, and none that is drawn nowhere', () => {
  assert.deepEqual(Object.keys(ZH).sort(), Object.keys(JA).sort());
  const drawn = new Set(wordList());
  assert.deepEqual(Object.keys(JA).filter((text) => !drawn.has(text)), [], 'in the dictionaries, drawn nowhere');
});
