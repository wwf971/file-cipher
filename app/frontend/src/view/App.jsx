// The window (doc/fcph_impl_ui.md#the-window): from the top, the menu bar, the key (one for both
// halves), the two halves side by side (Encrypt at the left, Decrypt at the right: each takes what is
// dropped on it and lists what it made), the status bar. The chrome is the Material UI kit's (MenuBar,
// PanelSplit, VirtualTable, StatusBar, PointMenu); this file says what they hold.
import { useEffect, useState } from 'react';
import { observer } from 'mobx-react-lite';
import Alert from '@mui/material/Alert';
import Box from '@mui/material/Box';
import Snackbar from '@mui/material/Snackbar';
import { FormDialog } from '@wwf971/react-comp-misc/mui';
import { LanguageButton } from '@wwf971/react-comp-misc/mui/LanguageButton.jsx';
import { MenuBar, PointMenu } from '@wwf971/react-comp-misc/mui/MenuBar.jsx';
import { PanelSplit } from '@wwf971/react-comp-misc/mui/PanelSplit.jsx';
import { StatusBar } from '@wwf971/react-comp-misc/mui/StatusBar.jsx';
import { windowListen } from '../api.js';
import { keyHandle, menuListOf } from '../command.js';
import { language, LANGUAGE_LIST, t } from '../i18n.js';
import { closeAsk, configSet, dropTell, isOver, jobListOf, quitNow, start, store } from '../store.js';
import { CipherPane } from './CipherPane.jsx';
import { HelpDialog } from './HelpDialog.jsx';
import { JobDialog } from './JobDialog.jsx';
import { KeyBar } from './KeyBar.jsx';
import { SettingsDialog } from './SettingsDialog.jsx';

const SPLIT_KEY = 'fcph.split';

const StatusLine = observer(function StatusLine() {
  const doneOf = (kind) => jobListOf(kind).filter((one) => one.state === 'done').length;
  const goingCount = store.jobList.filter((one) => !isOver(one)).length;
  const failedCount = store.jobList.filter((one) => one.state === 'failed').length;
  const isFolder = store.settingOf('encrypt.outputMode') === 'folder';
  const where = isFolder ? t('Encrypted files go to {folder}', { folder: store.settingOf('encrypt.outputFolder') || '…' }) : t('Encrypted files go beside the originals');
  return (
    <StatusBar label={t('Status')}
      cellList={[
        { id: 'encrypt', text: t('{count} encrypted', { count: doneOf('encrypt') }), width: 120 },
        { id: 'decrypt', text: t('{count} decrypted', { count: doneOf('decrypt') }), width: 120 },
        goingCount
          ? { id: 'state', text: t('Working: {count} to go', { count: goingCount }), isGrow: true, tone: 'info' }
          : { id: 'state', text: failedCount ? t('{count} failed', { count: failedCount }) : '', isGrow: true, tone: failedCount ? 'error' : undefined },
        { id: 'where', text: where, title: t('Settings…'), onClick: () => { store.dialog = { kind: 'settings', tab: 'encrypt' }; } },
      ]} />
  );
});

// a question before something is done (store.dialog kind confirm: title, lead, lineList, note, actionLabel,
// actionColor, act): what it would act on in lines, a few at most
const LINE_SHOWN = 8;
function ConfirmDialog({ dialog }) {
  const lineList = dialog.lineList ?? [];
  return (
    <FormDialog title={dialog.title} width="sm" actionLabel={dialog.actionLabel} actionColor={dialog.actionColor} lead={dialog.lead}
      onAction={async () => { store.dialog = null; await dialog.act(); }} onClose={() => { store.dialog = null; }}>
      {lineList.length ? (
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 0.25, fontSize: 13, maxHeight: 220, overflowY: 'auto' }}>
          {lineList.slice(0, LINE_SHOWN).map((line) => <Box key={line} sx={{ overflowWrap: 'anywhere' }}>{line}</Box>)}
          {lineList.length > LINE_SHOWN ? <Box sx={{ color: 'text.secondary' }}>{t('and {count} more', { count: lineList.length - LINE_SHOWN })}</Box> : null}
        </Box>
      ) : null}
      {dialog.note ? <Box sx={{ fontSize: 13, color: 'text.secondary' }}>{dialog.note}</Box> : null}
    </FormDialog>
  );
}

// the window was asked to close while something is still going
function CloseAskDialog() {
  return (
    <FormDialog title={t('Still working')} width="xs" actionLabel={t('Stop and quit')} actionColor="error" onAction={quitNow} onClose={() => { store.dialog = null; }}
      lead={t('Something is still being encrypted or decrypted. Stopped now, what it had written so far is taken away again: nothing half made is left behind.')} />
  );
}

export const App = observer(function App() {
  const [split, setSplit] = useState(() => Number(localStorage.getItem(SPLIT_KEY)) || 0.5);
  useEffect(() => {
    start();
    const listener = (event) => keyHandle(event);
    window.addEventListener('keydown', listener);
    const stopList = [windowListen('fcph:drop', dropTell), windowListen('fcph:closeAsk', closeAsk)];
    return () => {
      window.removeEventListener('keydown', listener);
      stopList.forEach((one) => one.then((stop) => stop?.()));
    };
  }, []);
  const dialog = store.dialog;
  return (
    <Box sx={{ height: '100vh', display: 'flex', flexDirection: 'column', bgcolor: 'background.default', color: 'text.primary', minWidth: 0 }}>
      <Box sx={{ bgcolor: 'background.paper', borderBottom: 1, borderColor: 'divider', flex: 'none' }}>
        <MenuBar label={t('Menu')} menuList={menuListOf()}
          end={<LanguageButton languageList={LANGUAGE_LIST.filter((one) => one.id !== 'auto').map((one) => ({ code: one.id, label: one.label, short: one.short }))} code={language.id} onChoose={(code) => configSet('app.language', code)} />} />
      </Box>
      <KeyBar />
      <PanelSplit direction="row" isRatio sizeOf="first" size={split} sizeDefault={0.5} sizeMin={340} otherMin={340} label={t('Resize the halves')}
        onSizeChange={(next) => { setSplit(next); localStorage.setItem(SPLIT_KEY, String(next)); }}
        first={<CipherPane kind="encrypt" />} second={<CipherPane kind="decrypt" />} sx={{ flex: '1 1 0', minHeight: 0 }} />
      <StatusLine />
      {store.menu ? <PointMenu at={store.menu.at} itemList={store.menu.itemList} onClose={() => { store.menu = null; }} label={store.menu.label} /> : null}
      {dialog?.kind === 'settings' ? <SettingsDialog tab={dialog.tab} /> : null}
      {dialog?.kind === 'help' ? <HelpDialog tab={dialog.tab} /> : null}
      {dialog?.kind === 'job' ? <JobDialog id={dialog.id} /> : null}
      {dialog?.kind === 'closeAsk' ? <CloseAskDialog /> : null}
      {dialog?.kind === 'confirm' ? <ConfirmDialog dialog={dialog} /> : null}
      <Snackbar key={store.notice?.at} open={Boolean(store.notice)} autoHideDuration={['error', 'warning'].includes(store.notice?.tone) ? 9000 : 4500} onClose={(event, reason) => { if (reason !== 'clickaway') store.notice = null; }}
        anchorOrigin={{ vertical: 'bottom', horizontal: 'center' }} sx={{ bottom: '36px !important' }}>
        <Alert severity={store.notice?.tone ?? 'info'} variant="filled" onClose={() => { store.notice = null; }} sx={{ maxWidth: 640, wordBreak: 'break-word', alignItems: 'center' }}>{store.notice?.text}</Alert>
      </Snackbar>
    </Box>
  );
});
