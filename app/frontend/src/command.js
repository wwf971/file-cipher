// What can be done, and by which key (doc/fcph_impl_ui.md#commands): the menus of the bar, the menu of a
// row, and the keys of the window. One list of commands, each said once, with its key and, when it
// cannot be done now, why.
import AutorenewOutlined from '@mui/icons-material/AutorenewOutlined';
import ContentCopyOutlined from '@mui/icons-material/ContentCopyOutlined';
import ContentPasteOutlined from '@mui/icons-material/ContentPasteOutlined';
import DeleteOutlined from '@mui/icons-material/DeleteOutlined';
import FolderOpenOutlined from '@mui/icons-material/FolderOpenOutlined';
import InfoOutlined from '@mui/icons-material/InfoOutlined';
import StopCircleOutlined from '@mui/icons-material/StopCircleOutlined';
import { selectionAll } from '@wwf971/react-comp-misc/mui/virtual-table-data.js';
import { call, isWindow } from './api.js';
import { t } from './i18n.js';
import {
  filesPaste, filesPick, isOver, isRegenerable, jobClear, jobListOf, keyCopy, keyFocus, keyForget, keyGenerate, madeWhy, selectedCopy, selectedCopyPath, selectedCount, selectedJobList,
  selectedRegenerate, selectedRemove, selectedReveal, selectedStop, selectedTrash, selectionSet, store,
} from './store.js';

const isMac = typeof navigator !== 'undefined' && /Mac/.test(navigator.platform);
export const keyText = (text) => (isMac ? text.replace('Ctrl+', '⌘').replace('Shift+', '⇧').replace('Alt+', '⌥') : text);

const nothingWhy = (kind) => (selectedCount(kind) ? '' : t('Nothing is selected: choose a row first.'));
const pasteWhy = () => (isWindow || window.fcphShell ? '' : t('Files are taken from the clipboard by the window of the app.'));

// the commands done to the rows selected in a half: the menu of a row (a right click) and the menu Edit.
// A row whose things went missing (moved, renamed, deleted) is greyed out: what acts on what it made
// says why, and Regenerate stands first
// (rowAt: the row the menu was opened on, whose details the menu shows whatever else is selected)
export function rowItemList(kind = store.paneActive, { isPointMenu = false, rowAt = -1 } = {}) {
  const why = nothingWhy(kind);
  const doneWhy = madeWhy(kind);
  const selected = selectedJobList(kind);
  const detailJob = rowAt >= 0 ? jobListOf(kind)[rowAt] : selected.length === 1 ? selected[0] : null;
  const goingCount = selected.filter((one) => !isOver(one)).length;
  const againList = selected.filter(isRegenerable);
  const total = jobListOf(kind).length;
  const regenerate = againList.length ? [
    { id: 'regenerate', label: againList.length > 1 ? t('Regenerate {count}', { count: againList.length }) : t('Regenerate'), Icon: AutorenewOutlined,
      isDisabled: !store.key, disabledWhy: t('There is no key: type it first.'), act: () => selectedRegenerate(kind) },
    { kind: 'divider' },
  ] : [];
  return [
    ...regenerate,
    { id: 'copy', label: t('Copy'), keyLabel: keyText('Ctrl+C'), Icon: ContentCopyOutlined, isDisabled: Boolean(doneWhy), disabledWhy: doneWhy, act: () => selectedCopy(kind) },
    { id: 'copyPath', label: t('Copy the path'), keyLabel: keyText('Ctrl+Shift+C'), isDisabled: Boolean(doneWhy), disabledWhy: doneWhy, act: () => selectedCopyPath(kind) },
    ...(isPointMenu ? [] : [{ id: 'paste', label: t('Paste'), keyLabel: keyText('Ctrl+V'), Icon: ContentPasteOutlined, isDisabled: Boolean(pasteWhy()), disabledWhy: pasteWhy(), act: () => filesPaste(kind) }]),
    { kind: 'divider' },
    { id: 'reveal', label: t('Show in its folder'), keyLabel: 'Enter', Icon: FolderOpenOutlined, isDisabled: Boolean(doneWhy), disabledWhy: doneWhy, act: () => selectedReveal(kind) },
    { id: 'detail', label: t('Details…'), Icon: InfoOutlined, isDisabled: !detailJob, disabledWhy: why || t('Choose one row alone.'), act: () => { store.dialog = { kind: 'job', id: detailJob.id }; } },
    { kind: 'divider' },
    { id: 'trash', label: t('Delete from disk…'), Icon: DeleteOutlined, isDisabled: Boolean(doneWhy), disabledWhy: doneWhy, act: () => selectedTrash(kind) },
    { id: 'stop', label: t('Stop'), Icon: StopCircleOutlined, isDisabled: !goingCount, disabledWhy: why || t('Nothing selected is still going.'), act: () => selectedStop(kind) },
    { id: 'remove', label: t('Take off the list'), keyLabel: 'Delete', isDisabled: Boolean(why), disabledWhy: why, act: () => selectedRemove(kind) },
    ...(isPointMenu ? [] : [
      { id: 'clear', label: t('Clear what is over'), isDisabled: !jobListOf(kind).some(isOver), disabledWhy: t('Nothing here is over yet.'), act: () => jobClear(kind) },
      { kind: 'divider' },
      { id: 'selectAll', label: t('Select all'), keyLabel: keyText('Ctrl+A'), isDisabled: !total, disabledWhy: t('The list is empty.'), act: () => selectionSet(kind, selectionAll(total)) },
    ]),
  ];
}

export function rowMenuOpen(kind, rowAt, at) {
  store.paneActive = kind;
  store.menu = { at, itemList: rowItemList(kind, { isPointMenu: true, rowAt }), label: t('Row') };
}

export function menuListOf() {
  const kind = store.paneActive;
  const noKeyWhy = store.key ? '' : t('There is no key.');
  return [
    {
      id: 'file', label: t('File'), itemList: [
        { id: 'encryptFiles', label: t('Encrypt files…'), keyLabel: keyText('Ctrl+O'), act: () => filesPick('encrypt') },
        { id: 'encryptFolder', label: t('Encrypt folders…'), keyLabel: keyText('Ctrl+Shift+O'), act: () => filesPick('encrypt', { isFolder: true }) },
        { id: 'decryptFiles', label: t('Decrypt files…'), keyLabel: keyText('Ctrl+D'), act: () => filesPick('decrypt') },
        { kind: 'divider' },
        { id: 'settings', label: t('Settings…'), keyLabel: keyText('Ctrl+,'), act: () => { store.dialog = { kind: 'settings', tab: 'encrypt' }; } },
        ...(isWindow ? [{ kind: 'divider' }, { id: 'quit', label: t('Quit'), act: () => (store.isBusy ? (store.dialog = { kind: 'closeAsk' }) : call('app/quit')) }] : []),
      ],
    },
    { id: 'edit', label: kind === 'encrypt' ? t('Edit (Encrypt)') : t('Edit (Decrypt)'), itemList: rowItemList(kind) },
    {
      id: 'key', label: t('Key'), itemList: [
        { id: 'keyGenerate', label: t('Make a key'), keyLabel: keyText('Ctrl+G'), act: () => keyGenerate() },
        { id: 'keyOption', label: t('What kind of key is made…'), act: () => { store.dialog = { kind: 'settings', tab: 'key' }; } },
        { kind: 'divider' },
        { id: 'keyShow', label: t('Show the key'), isChecked: store.isKeyShown ? true : undefined, act: () => { store.isKeyShown = !store.isKeyShown; } },
        { id: 'keyCopy', label: t('Copy the key'), isDisabled: Boolean(noKeyWhy), disabledWhy: noKeyWhy, act: () => keyCopy() },
        { id: 'keyForget', label: t('Forget the key'), isDisabled: Boolean(noKeyWhy), disabledWhy: noKeyWhy, act: () => keyForget() },
        { kind: 'divider' },
        { id: 'keyFocus', label: t('Type the key'), keyLabel: keyText('Ctrl+K'), act: () => keyFocus() },
      ],
    },
    {
      id: 'help', label: t('Help'), itemList: [
        { id: 'helpTell', label: t('What an encrypted file tells…'), act: () => { store.dialog = { kind: 'help', tab: 'tell' }; } },
        { id: 'helpAlgorithm', label: t('The algorithms…'), act: () => { store.dialog = { kind: 'help', tab: 'algorithm' }; } },
        { id: 'helpKdf', label: t('How a key is stretched…'), act: () => { store.dialog = { kind: 'help', tab: 'kdf' }; } },
      ],
    },
  ];
}

const isTyping = (target) => Boolean(target?.closest?.('input, textarea, [contenteditable="true"]'));

// the keys of the window, wherever the focus is; what a field does with a key itself (copy, paste,
// select all of its text) stays the field's
export function keyHandle(event) {
  if (store.dialog || store.menu) return;
  const mod = event.ctrlKey || event.metaKey;
  const key = event.key.toLowerCase();
  const done = () => event.preventDefault();
  if (mod && key === 'g') { done(); keyGenerate(); return; }
  if (mod && key === 'k') { done(); keyFocus(); return; }
  if (mod && key === 'o') { done(); filesPick('encrypt', { isFolder: event.shiftKey }); return; }
  if (mod && key === 'd') { done(); filesPick('decrypt'); return; }
  if (mod && key === ',') { done(); store.dialog = { kind: 'settings', tab: 'encrypt' }; return; }
  if (isTyping(event.target)) return;
  if (mod && key === 'v') { done(); filesPaste(); return; }
  if (mod && key === 'c') { done(); if (event.shiftKey) selectedCopyPath(); else selectedCopy(); }
}

// the keys of a table of one half, before the table's own (the arrows, Ctrl+A)
export function tableKeyHandle(kind, event) {
  const mod = event.ctrlKey || event.metaKey;
  const key = event.key.toLowerCase();
  const done = () => { event.preventDefault(); event.stopPropagation(); };
  if (mod && key === 'c') { done(); if (event.shiftKey) selectedCopyPath(kind); else selectedCopy(kind); return; }
  if (mod && key === 'v') { done(); filesPaste(kind); return; }
  if (key === 'delete' || (isMac && key === 'backspace')) { done(); selectedRemove(kind); }
}
