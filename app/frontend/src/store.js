// What the page holds and does (doc/fcph_impl_ui.md#the-store): the key, the jobs of the two halves
// (what was encrypted, what was decrypted), what is selected in each, the settings. Every view draws
// from here and asks here; nothing of a view calls the core itself.
//
// The key is held here and nowhere else: given to the core with each thing it encrypts or decrypts,
// never written, never remembered past the window.
import { createRef } from 'react';
import { observable, runInAction } from 'mobx';
import { rangeListCount, selectionEmpty } from '@wwf971/react-comp-misc/mui/virtual-table-data.js';
import { call, isWindow, pathPick, textCopy } from './api.js';
import { languageSet, t } from './i18n.js';

export const KIND_LIST = ['encrypt', 'decrypt'];

// the field the key is typed in, and the two tables (focus and scrolling asked of them)
export const keyInputRef = createRef();
export const tableActionRef = { encrypt: createRef(), decrypt: createRef() };

export const store = observable({
  busy: {},
  info: null,
  config: { valueByKey: {}, declList: [] },
  // what the core offers: the algorithms, the ways of stretching a key, the kinds of key made
  offer: { algorithmList: [], kdfList: [], keyKindList: [], charSetList: [] },
  isStarted: false,
  key: '',
  isKeyShown: false,
  keyMeasure: { length: 0, bits: 0, level: 'none' },
  // the bits of the key when it is one made here and not touched since (0: typed)
  keyMadeBits: 0,
  jobList: [],
  isBusy: false,
  selection: { encrypt: selectionEmpty(), decrypt: selectionEmpty() },
  // the suffix of what is encrypted now ('' : none), chosen in the Encrypt half; null: the default of
  // the settings. Held while the window is open
  encryptSuffix: null,
  // what was dropped while there was no key: kept until there is one (or forgotten)
  waiting: { encrypt: [], decrypt: [] },
  // the half the keys of the window act on (Ctrl+V, Ctrl+C): the one last pressed or dropped on
  paneActive: 'encrypt',
  // the half files are dragged over
  dropOver: null,
  // how high the head of the Encrypt half is (the Decrypt head is as high: the lists start level)
  encryptHeadHeight: 0,
  dialog: null,
  // changed each time the key does (typed, made, forgotten): a row made again is asked about first when
  // the key changed since it was made. A count, nothing of the key
  keyVersion: 0,
  notice: null,
  menu: null,
  settingOf(key) {
    return this.config.valueByKey[key];
  },
  noticeSet(tone, text) {
    this.notice = { tone, text, at: Date.now() };
  },
}, {}, { deep: true });

export const jobListOf = (kind) => store.jobList.filter((one) => one.kind === kind);

// the suffix of what is encrypted now: the one chosen in the Encrypt half, else the default
export const encryptSuffixOf = () => store.encryptSuffix ?? store.settingOf('encrypt.extension') ?? '';

// the default suffix changed in the settings: what is encrypted now takes it too
export async function suffixDefaultSet(suffix) {
  if (await configSet('encrypt.extension', suffix)) store.encryptSuffix = null;
}
export const algorithmLabelOf = (id) => store.offer.algorithmList.find((one) => one.id === id)?.label ?? id;
export const kdfLabelOf = (id) => store.offer.kdfList.find((one) => one.id === id)?.label ?? id;
export const isOver = (job) => ['done', 'failed', 'stopped'].includes(job.state);
// made again from what it was made of: done and what it made went missing (moved, renamed, deleted), or failed, or stopped
export const isRegenerable = (job) => Boolean(job.isLost) || ['failed', 'stopped'].includes(job.state);

// the key each row was last made with, as keyVersion counted it (in memory, nothing of the key)
const keyVersionById = new Map();

// the names of things in a line: `photos/`, `a.txt and 2 more`
export function nameLine(list) {
  if (!list?.length) return '';
  const first = `${list[0].name}${list[0].isDir ? '/' : ''}`;
  return list.length === 1 ? first : t('{name} and {count} more', { name: first, count: list.length - 1 });
}

// ---- the start ----

export async function start() {
  try {
    const [info, config, offer] = await Promise.all([call('app/info'), call('config/get'), call('algorithm/list')]);
    runInAction(() => {
      store.info = info;
      store.config = config;
      store.offer = offer;
    });
    languageSet(config.valueByKey['app.language']);
  } catch (error) {
    store.noticeSet('error', t('The core does not answer: {message}', { message: error.message }));
    return;
  }
  await jobRead();
  store.isStarted = true;
  if (store.isBusy) jobWatch();
  // what the rows made is looked at again from time to time, and when the window comes back to the
  // front: moved, renamed or deleted meanwhile, a row says so (while jobs go, jobWatch reads them)
  setInterval(() => { if (!store.isBusy && store.jobList.some((one) => one.state === 'done')) jobRead().catch(() => {}); }, 2000);
  window.addEventListener('focus', () => { if (!store.isBusy) jobRead().catch(() => {}); });
}

export async function configSet(key, value) {
  try {
    const config = await call('config/set', { key, value });
    runInAction(() => { store.config = config; });
    if (key === 'app.language') languageSet(value);
    return true;
  } catch (error) {
    store.noticeSet('error', error.message);
    return false;
  }
}

// ---- the key ----

let measureTimer = null;

function keyMeasureSoon() {
  clearTimeout(measureTimer);
  measureTimer = setTimeout(async () => {
    try {
      const said = await call('key/measure', { key: store.key });
      runInAction(() => { store.keyMeasure = said; });
    } catch {
      // the next letter measures again
    }
  }, 120);
}

export function keySet(text) {
  store.key = text;
  store.keyVersion += 1;
  store.keyMadeBits = 0;
  keyMeasureSoon();
}

// the characters of a key of chosen characters: the setting of each set
export const CHAR_SET_SETTING = { lower: 'key.generateLower', upper: 'key.generateUpper', digit: 'key.generateDigit', symbol: 'key.generateSymbol' };

export const isCaseSensitive = () => store.settingOf('key.generateCaseSensitive') !== false;
export const isCharSetTicked = (id) => store.settingOf(CHAR_SET_SETTING[id]) === true;
// a set is used when it is ticked; small letters only while case is counted
export const isCharSetUsed = (id) => isCharSetTicked(id) && (id !== 'lower' || isCaseSensitive());

// how many characters a key made of the kind set is drawn from
export function madeAlphabetSize() {
  const kind = store.offer.keyKindList.find((one) => one.id === store.settingOf('key.generateKind'));
  if (!kind) return 0;
  return kind.alphabetSize || store.offer.charSetList.filter((one) => isCharSetUsed(one.id)).reduce((sum, one) => sum + one.size, 0);
}

// why no key can be made as the settings say ('' : it can)
export const keyMadeWhy = () => (store.offer.keyKindList.length && madeAlphabetSize() < 2 ? t('No kind of character is chosen: tick at least one.') : '');

// case counted or not; turned off while small letters alone are ticked, the letters go to the capitals
export async function caseSensitiveSet(value) {
  if (!value && isCharSetTicked('lower') && !isCharSetTicked('upper')) await configSet('key.generateUpper', true);
  await configSet('key.generateCaseSensitive', value);
}

// a key made at random by the core, of the kind and length of the settings; shown, so it can be kept
export async function keyGenerate() {
  const why = keyMadeWhy();
  if (why) {
    store.noticeSet('warning', why);
    return false;
  }
  try {
    const made = await call('key/generate', {});
    runInAction(() => {
      store.key = made.key;
      store.keyMadeBits = made.bits;
      store.keyVersion += 1;
      store.isKeyShown = true;
    });
    keyMeasureSoon();
    store.noticeSet('info', t('A key of {bits} bits was made. Keep it somewhere safe: without it nothing encrypted with it is ever read again.', { bits: made.bits }));
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

export async function keyCopy() {
  if (!store.key) return;
  try {
    await textCopy(store.key);
    store.noticeSet('success', t('The key is on the clipboard.'));
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

export function keyForget() {
  store.key = '';
  store.keyVersion += 1;
  store.keyMadeBits = 0;
  store.isKeyShown = false;
  keyMeasureSoon();
}

export const keyFocus = () => keyInputRef.current?.focus();

// ---- the jobs ----

const stateById = new Map();

export async function jobRead() {
  const said = await call('job/list');
  runInAction(() => {
    store.jobList = said.jobList;
    store.isBusy = said.isBusy;
  });
  // a job that just failed says so (the row says it too, cut short)
  for (const job of said.jobList) {
    const before = stateById.get(job.id);
    if (before && before !== 'failed' && job.state === 'failed') store.noticeSet('error', `${nameLine(job.sourceList)}: ${t(job.problem)}`);
    stateById.set(job.id, job.state);
  }
  return said.isBusy;
}

let watchTimer = null;

// the jobs read again and again while one is waiting or going
export function jobWatch() {
  if (watchTimer) return;
  const tick = async () => {
    watchTimer = null;
    let isBusy = false;
    try {
      isBusy = await jobRead();
    } catch {
      isBusy = true;
    }
    if (isBusy) watchTimer = setTimeout(tick, 200);
  };
  watchTimer = setTimeout(tick, 80);
}

// files and folders given to a half (dropped, pasted, chosen): encrypted or decrypted with the key.
// Without a key they wait in the half until there is one
export async function filesTake(kind, pathList) {
  if (!pathList?.length) return;
  store.paneActive = kind;
  if (!store.key) {
    store.waiting[kind] = [...store.waiting[kind], ...pathList.filter((one) => !store.waiting[kind].includes(one))];
    store.noticeSet('warning', t('There is no key yet: type one, or make one. What you dropped waits.'));
    keyFocus();
    return;
  }
  try {
    const before = jobListOf(kind).length;
    const said = await call(`${kind}/start`, { pathList, key: store.key, ...(kind === 'encrypt' ? { extension: encryptSuffixOf() } : {}) });
    await jobRead();
    // the rows just made are the ones selected: Ctrl+C when they are done takes them
    const count = said.jobList.length;
    for (const job of said.jobList) keyVersionById.set(job.id, store.keyVersion);
    if (count) {
      store.selection[kind] = { rangeList: [[before, before + count - 1]], focus: before + count - 1, anchor: before };
      // … and the keys go to their table (the focus may still be in the key's field)
      setTimeout(() => {
        tableActionRef[kind].current?.scrollTo(before + count - 1);
        tableActionRef[kind].current?.focus();
      }, 40);
    }
    jobWatch();
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

export async function waitingStart(kind) {
  const pathList = [...store.waiting[kind]];
  if (!store.key) {
    store.noticeSet('warning', t('There is no key yet: type one, or make one. What you dropped waits.'));
    keyFocus();
    return;
  }
  store.waiting[kind] = [];
  await filesTake(kind, pathList);
}

export function waitingForget(kind) {
  store.waiting[kind] = [];
}

export async function filesPick(kind, { isFolder = false } = {}) {
  const title = kind === 'encrypt' ? (isFolder ? t('Choose folders to encrypt') : t('Choose files to encrypt')) : t('Choose encrypted files');
  let pathList = [];
  try {
    pathList = await pathPick({ title, isFolder });
  } catch (error) {
    store.noticeSet('error', error.message);
  }
  await filesTake(kind, pathList);
}

// the files a file manager put on the clipboard, given to the half the keys act on
export async function filesPaste(kind = store.paneActive) {
  try {
    const said = await call('shell/pasteFiles');
    if (!said.pathList?.length) {
      store.noticeSet('info', t('The clipboard holds no files: copy files or folders in the file manager first.'));
      return;
    }
    await filesTake(kind, said.pathList);
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

// ---- what is selected ----

export function selectionSet(kind, selection) {
  store.selection[kind] = selection;
}

export const selectedCount = (kind = store.paneActive) => rangeListCount(store.selection[kind].rangeList);

export function selectedJobList(kind = store.paneActive) {
  const list = jobListOf(kind);
  const out = [];
  for (const [start, end] of store.selection[kind].rangeList) {
    for (let at = start; at <= end && at < list.length; at += 1) out.push(list[at]);
  }
  return out;
}

// what the jobs selected made, still where it was made: the encrypted files, or what was put back
const outputPathList = (jobList) => jobList.filter((one) => one.state === 'done').flatMap((one) => one.outputList.filter((file) => !file.isGone).map((file) => file.path));

// why nothing of the rows selected can be copied, shown or deleted ('' : something can)
export function madeWhy(kind = store.paneActive) {
  const list = selectedJobList(kind);
  if (!list.length) return t('Nothing is selected: choose a row first.');
  if (!list.some((one) => one.state === 'done')) return t('Nothing selected is done yet: choose rows that are done.');
  if (!outputPathList(list).length) return t('What these rows made is no longer where it was made: moved, renamed or deleted. Regenerate it first.');
  return '';
}

const nothingMadeSay = (kind) => store.noticeSet('info', madeWhy(kind) || t('Nothing selected is done yet: choose rows that are done.'));

// the files themselves on the clipboard: pasted in a folder, a message, a mail
export async function selectedCopy(kind = store.paneActive) {
  const pathList = outputPathList(selectedJobList(kind));
  if (!pathList.length) {
    nothingMadeSay(kind);
    return;
  }
  try {
    if (isWindow || window.fcphShell) {
      await call('shell/copyFiles', { pathList });
      store.noticeSet('success', pathList.length === 1 ? t('1 file is on the clipboard: paste it where it goes.') : t('{count} files are on the clipboard: paste them where they go.', { count: pathList.length }));
    } else {
      await textCopy(pathList.join('\n'));
      store.noticeSet('info', t('In a browser only the paths are copied; the window of the app copies the files.'));
    }
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

export async function selectedCopyPath(kind = store.paneActive) {
  const pathList = outputPathList(selectedJobList(kind));
  if (!pathList.length) {
    nothingMadeSay(kind);
    return;
  }
  try {
    await textCopy(pathList.join('\n'));
    store.noticeSet('success', pathList.length === 1 ? t('The path is on the clipboard.') : t('{count} paths are on the clipboard.', { count: pathList.length }));
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

export async function selectedReveal(kind = store.paneActive) {
  const pathList = outputPathList(selectedJobList(kind));
  if (!pathList.length) {
    nothingMadeSay(kind);
    return;
  }
  try {
    await call('shell/reveal', { pathList: pathList.slice(0, 10) });
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

export async function selectedStop(kind = store.paneActive) {
  const idList = selectedJobList(kind).filter((one) => !isOver(one)).map((one) => one.id);
  if (!idList.length) return;
  try {
    await call('job/stop', { idList });
    await jobRead();
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

// rows taken off the list; the files they made stay where they are
export async function selectedRemove(kind = store.paneActive) {
  const idList = selectedJobList(kind).map((one) => one.id);
  if (!idList.length) return;
  try {
    await call('job/remove', { idList });
    store.selection[kind] = selectionEmpty();
    await jobRead();
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

export async function jobClear(kind) {
  try {
    await call('job/clear', { kind });
    store.selection[kind] = selectionEmpty();
    await jobRead();
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}

// rows made again from the paths they were made of, with the key now typed: what they made that went
// missing (moved, renamed, deleted) is made again where it was; a row failed or stopped is run again.
// Rows encrypting, made with another key than the one typed now, are asked about first
export async function selectedRegenerate(kind = store.paneActive) {
  const list = selectedJobList(kind).filter(isRegenerable);
  if (!list.length) return;
  if (!store.key) {
    store.noticeSet('warning', t('There is no key: type it first.'));
    keyFocus();
    return;
  }
  const run = async () => {
    try {
      await call('job/regenerate', { idList: list.map((one) => one.id), key: store.key });
      for (const job of list) keyVersionById.set(job.id, store.keyVersion);
      await jobRead();
      jobWatch();
    } catch (error) {
      store.noticeSet('error', error.message);
    }
  };
  const isKeyOther = list.some((one) => one.kind === 'encrypt' && keyVersionById.get(one.id) !== store.keyVersion);
  if (!isKeyOther) {
    await run();
    return;
  }
  store.dialog = {
    kind: 'confirm', title: t('Regenerate with the key now typed?'), actionLabel: t('Regenerate'),
    lead: t('The key was changed since these files were made, or this window cannot tell. They will be encrypted with the key now typed, and open with that key alone.'),
    act: run,
  };
}

// what the rows selected made, still there, taken away: into the Recycle Bin on Windows, deleted for
// good elsewhere; asked first. The rows stay, greyed out, to be made again
export function selectedTrash(kind = store.paneActive) {
  const list = selectedJobList(kind).filter((one) => one.state === 'done');
  const pathList = outputPathList(list);
  if (!pathList.length) {
    nothingMadeSay(kind);
    return;
  }
  const isWindows = store.info?.platform === 'windows';
  store.dialog = {
    kind: 'confirm', title: t('Delete from disk'), actionLabel: t('Delete'), actionColor: 'error',
    lead: isWindows ? t('What these rows made goes to the Recycle Bin, where it can be got back:') : t('What these rows made is deleted for good:'),
    lineList: pathList,
    note: t('What it was made of is not touched. The rows stay, greyed out: what they made can be regenerated as long as what it was made of is there.'),
    act: async () => {
      try {
        const said = await call('job/trash', { idList: list.map((one) => one.id) });
        if (said.trashCount) store.noticeSet('success', said.isRecycled ? t('{count} moved to the Recycle Bin.', { count: said.trashCount }) : t('{count} deleted.', { count: said.trashCount }));
        if (said.problemList?.length) store.noticeSet('error', said.problemList[0]);
        await jobRead();
      } catch (error) {
        store.noticeSet('error', error.message);
      }
    },
  };
}

// ---- files dragged over the window (fcph:drop) ----

// the half under a point of the window. The window says the point as its system does: Windows in the
// pixels of the screen (a page scaled for a dense screen counts fewer), macOS and Linux in the points
// the page itself counts in
function paneAt(x, y) {
  const scale = store.info?.platform === 'windows' ? (window.devicePixelRatio || 1) : 1;
  return document.elementFromPoint(x / scale, y / scale)?.closest('[data-pane]')?.dataset.pane ?? null;
}

export function dropTell(said) {
  if (!said) return;
  if (said.state === 'leave') {
    store.dropOver = null;
    return;
  }
  // a stand-in or a test names the half itself
  const pane = said.pane ?? (typeof said.x === 'number' ? paneAt(said.x, said.y) : null);
  if (said.state === 'over') {
    store.dropOver = pane ?? store.dropOver ?? store.paneActive;
    return;
  }
  if (said.state === 'drop') {
    const kind = pane ?? store.dropOver ?? store.paneActive;
    store.dropOver = null;
    filesTake(kind, said.pathList ?? []);
  }
}

// the window asked to close while something is going: asked first
export function closeAsk() {
  store.dialog = { kind: 'closeAsk' };
}

export async function quitNow() {
  try {
    await call('job/stop', { idList: store.jobList.filter((one) => !isOver(one)).map((one) => one.id) });
    // a job stopped takes away what it had written so far: a moment for it
    for (let round = 0; round < 40 && (await jobRead()); round += 1) await new Promise((done) => setTimeout(done, 100));
    await call('app/quit');
  } catch (error) {
    store.noticeSet('error', error.message);
  }
}
