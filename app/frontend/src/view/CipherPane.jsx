// One half of the window (doc/fcph_impl_ui.md#the-halves): Encrypt or Decrypt. The whole half takes
// what is dropped on it (files, folders, many at once), pasted into it (Ctrl+V) or chosen by its
// buttons, and lists what it made: the encrypted files (Encrypt), what was put back (Decrypt). Rows
// are selected as in a file manager; Ctrl+C puts the files themselves on the clipboard.
import { useLayoutEffect, useRef } from 'react';
import { observer } from 'mobx-react-lite';
import Box from '@mui/material/Box';
import Button from '@mui/material/Button';
import LinearProgress from '@mui/material/LinearProgress';
import ToggleButton from '@mui/material/ToggleButton';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';
import Tooltip from '@mui/material/Tooltip';
import Typography from '@mui/material/Typography';
import CheckCircleOutlined from '@mui/icons-material/CheckCircleOutlined';
import ErrorOutlineOutlined from '@mui/icons-material/ErrorOutlineOutlined';
import FolderOutlined from '@mui/icons-material/FolderOutlined';
import HourglassEmptyOutlined from '@mui/icons-material/HourglassEmptyOutlined';
import InsertDriveFileOutlined from '@mui/icons-material/InsertDriveFileOutlined';
import LinkOffOutlined from '@mui/icons-material/LinkOffOutlined';
import LockOpenOutlined from '@mui/icons-material/LockOpenOutlined';
import LockOutlined from '@mui/icons-material/LockOutlined';
import { SelectField, sizeText } from '@wwf971/react-comp-misc/mui';
import { SteadyText } from '@wwf971/react-comp-misc/mui/SteadyText.jsx';
import { VirtualTable } from '@wwf971/react-comp-misc/mui/VirtualTable.jsx';
import { keyText, rowMenuOpen, tableKeyHandle } from '../command.js';
import { mark, t } from '../i18n.js';
import { SuffixSelect } from './SuffixSelect.jsx';
import { algorithmLabelOf, configSet, encryptSuffixOf, filesPick, jobListOf, nameLine, selectedReveal, selectionSet, store, tableActionRef, waitingForget, waitingStart } from '../store.js';

const CUT = { overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', minWidth: 0 };
const MARK = { fontSize: 16, flex: 'none' };

const tookText = (ms) => (ms < 1000 ? t('{ms} ms', { ms }) : t('{seconds} s', { seconds: (ms / 1000).toFixed(1) }));

// how a job stands: going (how far), done (how long it took), refused (why), stopped
function StateCell({ job }) {
  if (job.state === 'waiting') return <Box component="span" sx={{ ...CUT, color: 'text.secondary' }}>{t('Waiting')}</Box>;
  if (job.state === 'running') {
    // before the first byte: the key is being stretched (and, decrypting, the algorithm looked for)
    const isBegun = job.bytesTotal > 0 && job.bytesDone > 0;
    const percent = isBegun ? Math.min(100, Math.floor((100 * job.bytesDone) / job.bytesTotal)) : 0;
    return (
      <>
        <LinearProgress variant={isBegun ? 'determinate' : 'indeterminate'} value={percent} sx={{ flex: 1, minWidth: 30, borderRadius: 1 }} />
        <Box component="span" sx={{ flex: 'none', width: 34, textAlign: 'right', color: 'text.secondary' }}>{isBegun ? `${percent}%` : ''}</Box>
      </>
    );
  }
  // done, and what it made is no longer where it was made: said, the row greyed out (Regenerate is in its menu)
  if (job.state === 'done' && job.isLost) {
    return (
      <Box component="span" title={t('No longer where it was made: moved, renamed or deleted. Its menu (right click) can regenerate it.')} sx={{ display: 'flex', alignItems: 'center', gap: 0.5, minWidth: 0 }}>
        <LinkOffOutlined sx={{ ...MARK, color: 'warning.main' }} /><Box component="span" sx={{ ...CUT, color: 'warning.main' }}>{t('Gone')}</Box>
      </Box>
    );
  }
  if (job.state === 'done') return <><CheckCircleOutlined sx={{ ...MARK, color: 'success.main' }} /><Box component="span" sx={{ ...CUT, color: 'text.secondary' }}>{tookText(job.ms)}</Box></>;
  if (job.state === 'stopped') return <Box component="span" sx={{ ...CUT, color: 'text.secondary' }}>{t('Stopped')}</Box>;
  // what was wrong; what it was made of that is no longer there, under the pointer
  const title = job.missingList?.length ? `${t(job.problem)}\n${job.missingList.join('\n')}` : t(job.problem);
  return <><ErrorOutlineOutlined sx={{ ...MARK, color: 'error.main' }} /><Box component="span" title={title} sx={{ ...CUT, color: 'error.main' }}>{t(job.problem)}</Box></>;
}

const nameMark = (file) => (file?.isDir ? <FolderOutlined sx={{ ...MARK, color: '#f0a30a' }} /> : <InsertDriveFileOutlined sx={{ ...MARK, color: 'text.secondary' }} />);
const dim = (text) => <Box component="span" sx={{ ...CUT, color: 'text.secondary' }}>{text}</Box>;

const NONE = <Box component="span" sx={{ color: 'text.disabled' }}>–</Box>;

// the columns of each half, the ones read first at the left: they fit a half of the window as it opens
const COLUMN_LIST = {
  encrypt: [
    { id: 'output', label: mark('Encrypted file'), width: 180, render: (job) => (job.outputList.length ? <><LockOutlined sx={{ ...MARK, color: 'primary.main' }} /><Box component="span" sx={CUT}>{job.outputList[0].name}</Box></> : NONE) },
    { id: 'state', label: mark('State'), width: 124, render: (job) => <StateCell job={job} /> },
    { id: 'source', label: mark('Made of'), width: 170, render: (job) => <>{nameMark(job.sourceList[0])}<Box component="span" title={job.sourceList.map((one) => one.path).join('\n')} sx={CUT}>{nameLine(job.sourceList)}</Box></> },
    { id: 'size', label: mark('Size'), width: 76, align: 'right', render: (job) => (job.state === 'done' ? sizeText(job.size) : '') },
  ],
  decrypt: [
    { id: 'output', label: mark('Put back'), width: 170, render: (job) => (job.outputList.length ? <>{nameMark(job.outputList[0])}<Box component="span" title={job.outputList.map((one) => one.path).join('\n')} sx={CUT}>{nameLine(job.outputList)}</Box></> : NONE) },
    { id: 'state', label: mark('State'), width: 110, render: (job) => <StateCell job={job} /> },
    { id: 'source', label: mark('Encrypted file'), width: 116, render: (job) => <><LockOutlined sx={{ ...MARK, color: 'text.secondary' }} /><Box component="span" title={job.sourceList[0]?.path} sx={{ ...CUT, color: 'text.secondary' }}>{job.sourceList[0]?.name}</Box></> },
    { id: 'algorithm', label: mark('Algorithm'), width: 116, render: (job) => dim(job.algorithm ? algorithmLabelOf(job.algorithm) : '') },
    { id: 'size', label: mark('Size'), width: 76, align: 'right', render: (job) => (job.state === 'done' ? sizeText(job.size) : '') },
  ],
};

const WORD = {
  encrypt: {
    title: mark('Encrypt'),
    Icon: LockOutlined,
    invite: mark('Drop files or folders here to encrypt'),
    inviteMore: mark('Each becomes one file with a random name, which tells nothing of what it holds: not the algorithm, not the kind of file, not the folders.'),
    let: mark('Let go to encrypt'),
    waiting: mark('{count} dropped here wait for a key.'),
    waitingAct: mark('Encrypt now'),
    more: mark('Drop more anywhere here, or paste files ({key}).'),
  },
  decrypt: {
    title: mark('Decrypt'),
    Icon: LockOpenOutlined,
    invite: mark('Drop encrypted files here to decrypt'),
    inviteMore: mark('What they hold is put back beside them under its own names. Nothing already there is ever written over.'),
    let: mark('Let go to decrypt'),
    waiting: mark('{count} dropped here wait for a key.'),
    waitingAct: mark('Decrypt now'),
    more: mark('Drop more anywhere here, or paste files ({key}).'),
  },
};

const BUTTON_SX = { textTransform: 'none', height: 26, px: 1.25, fontSize: 12.5, whiteSpace: 'nowrap' };

// the head of a half: what it is and how things are chosen for it; under it, how it works
// (the Encrypt head grows when its choices wrap in a narrow window: the Decrypt head is as high, so
// the two lists start level)
const PaneHead = observer(function PaneHead({ kind }) {
  const word = WORD[kind];
  const isActive = store.paneActive === kind;
  const headRef = useRef(null);
  useLayoutEffect(() => {
    if (kind !== 'encrypt' || !headRef.current || typeof ResizeObserver === 'undefined') return undefined;
    const observer = new ResizeObserver(() => { store.encryptHeadHeight = headRef.current?.offsetHeight ?? 0; });
    observer.observe(headRef.current);
    return () => observer.disconnect();
  }, [kind]);
  return (
    <Box ref={headRef} sx={{ flex: 'none', borderBottom: 1, borderColor: 'divider', px: 1.5, pt: 1, pb: 1, boxSizing: 'border-box', minHeight: kind === 'decrypt' ? store.encryptHeadHeight : undefined }}>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, height: 28 }}>
        <word.Icon sx={{ fontSize: 19, color: isActive ? 'primary.main' : 'text.secondary' }} />
        <SteadyText isBold sx={{ fontSize: 15, color: isActive ? 'text.primary' : 'text.secondary' }}>{t(word.title)}</SteadyText>
        <Box sx={{ flex: 1 }} />
        <Button variant="outlined" color="inherit" onClick={() => filesPick(kind)} sx={BUTTON_SX}>{kind === 'encrypt' ? t('Files…') : t('Encrypted files…')}</Button>
        {kind === 'encrypt' ? <Button variant="outlined" color="inherit" onClick={() => filesPick(kind, { isFolder: true })} sx={BUTTON_SX}>{t('Folders…')}</Button> : null}
      </Box>
      <Box sx={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 1, rowGap: 0.75, minHeight: 30, mt: 0.75, minWidth: 0 }}>
        {kind === 'encrypt' ? (
          <>
            <SelectField isCompact isSearchable label={t('Algorithm')} value={store.settingOf('encrypt.algorithm') ?? ''} onChange={(value) => configSet('encrypt.algorithm', value)}
              optionList={store.offer.algorithmList.map((one) => ({ value: one.id, label: one.label }))} sx={{ flex: '1 1 150px', minWidth: 120, maxWidth: 250 }} />
            <SuffixSelect isLabelTip label={t('Suffix of the encrypted files')} value={encryptSuffixOf()} onChange={(suffix) => { store.encryptSuffix = suffix; }} width={112} />
            <Box sx={{ flex: 1 }} />
            <Tooltip disableInteractive title={t('Several things dropped at once: an encrypted file for each, or all of them in one.')}>
              <ToggleButtonGroup size="small" exclusive value={store.settingOf('encrypt.grouping') ?? 'each'} onChange={(event, value) => { if (value) configSet('encrypt.grouping', value); }} aria-label={t('Several things at once')} sx={{ flex: 'none' }}>
                <ToggleButton value="each" sx={{ textTransform: 'none', px: 1.25, py: 0, height: 28, fontSize: 12.5, whiteSpace: 'nowrap' }}>{t('A file each')}</ToggleButton>
                <ToggleButton value="together" sx={{ textTransform: 'none', px: 1.25, py: 0, height: 28, fontSize: 12.5, whiteSpace: 'nowrap' }}>{t('All in one')}</ToggleButton>
              </ToggleButtonGroup>
            </Tooltip>
          </>
        ) : (
          <Typography variant="body2" color="text.secondary" noWrap>{t('Nothing to choose: the key finds the algorithm.')}</Typography>
        )}
      </Box>
    </Box>
  );
});

// what was dropped while there was no key
const WaitingBar = observer(function WaitingBar({ kind }) {
  const list = store.waiting[kind];
  if (!list.length) return null;
  const word = WORD[kind];
  return (
    <Box sx={{ flex: 'none', display: 'flex', alignItems: 'center', gap: 1, px: 1.5, py: 0.75, bgcolor: 'rgba(237, 108, 2, 0.12)', borderBottom: 1, borderColor: 'divider', fontSize: 13 }}>
      <HourglassEmptyOutlined sx={{ fontSize: 17, color: 'warning.main', flex: 'none' }} />
      <Box component="span" title={list.join('\n')} sx={{ ...CUT, flex: 1 }}>{t(word.waiting, { count: list.length })}</Box>
      <Button size="small" color="inherit" variant="outlined" onClick={() => waitingForget(kind)} sx={{ ...BUTTON_SX, flex: 'none' }}>{t('Forget them')}</Button>
      <Button size="small" variant="contained" disableElevation onClick={() => waitingStart(kind)} sx={{ ...BUTTON_SX, flex: 'none' }}>{t(word.waitingAct)}</Button>
    </Box>
  );
});

// the half while nothing is listed: where things are dropped
function DropInvite({ kind }) {
  const word = WORD[kind];
  return (
    <Box sx={{ flex: '1 1 0', minHeight: 0, p: 1.5, display: 'flex' }}>
      <Box sx={{ flex: 1, border: '1.5px dashed', borderColor: 'divider', borderRadius: 2, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', gap: 1, px: 3, textAlign: 'center', minHeight: 0, overflow: 'hidden' }}>
        <Box sx={{ width: 56, height: 56, borderRadius: '50%', bgcolor: 'action.hover', display: 'flex', alignItems: 'center', justifyContent: 'center', flex: 'none' }}>
          <word.Icon sx={{ fontSize: 28, color: 'text.secondary' }} />
        </Box>
        <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>{t(word.invite)}</Typography>
        <Typography variant="body2" color="text.secondary" sx={{ maxWidth: 380, lineHeight: 1.45 }}>{t(word.inviteMore)}</Typography>
        <Typography variant="caption" color="text.secondary">{t('Or paste files copied in the file manager ({key}), or choose them above.', { key: keyText('Ctrl+V') })}</Typography>
      </Box>
    </Box>
  );
}

export const CipherPane = observer(function CipherPane({ kind }) {
  const list = jobListOf(kind);
  const word = WORD[kind];
  const isDropOver = store.dropOver === kind;
  return (
    <Box data-pane={kind} onPointerDownCapture={() => { store.paneActive = kind; }}
      sx={{ flex: 1, minWidth: 0, minHeight: 0, display: 'flex', flexDirection: 'column', position: 'relative', bgcolor: 'background.paper', borderRight: kind === 'encrypt' ? 1 : 0, borderColor: 'divider' }}>
      <PaneHead kind={kind} />
      <WaitingBar kind={kind} />
      {list.length ? (
        <>
          <VirtualTable tableId={`job.${kind}`} label={t(word.title)} actionRef={tableActionRef[kind]}
            columnList={COLUMN_LIST[kind].map((col) => ({ ...col, label: t(col.label) }))}
            rowCount={list.length} rowAt={(at) => list[at]} onRangeNeed={() => {}}
            selection={store.selection[kind]} onSelectionChange={(next) => selectionSet(kind, next)}
            onOpen={() => selectedReveal(kind)}
            onRowContextMenu={(at, point) => rowMenuOpen(kind, at, point)}
            onKeyDown={(event) => tableKeyHandle(kind, event)}
            isDimmedOf={(job) => Boolean(job.isLost)} />
          <Box sx={{ flex: 'none', px: 1.5, py: 0.5, borderTop: 1, borderColor: 'divider', color: 'text.secondary', fontSize: 12, ...CUT }}>{t(word.more, { key: keyText('Ctrl+V') })}</Box>
        </>
      ) : <DropInvite kind={kind} />}
      {isDropOver ? (
        // over everything of the half while files are held over it: what is under it is covered, so the words read
        <Box sx={{ position: 'absolute', inset: 0, zIndex: 5, pointerEvents: 'none', display: 'flex' }}>
          <Box sx={{ position: 'absolute', inset: 0, bgcolor: 'background.paper', opacity: 0.9 }} />
          <Box sx={{ position: 'relative', flex: 1, m: 0.75, borderRadius: 2, border: '2px dashed', borderColor: 'primary.main', bgcolor: 'action.hover', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, px: 2, py: 1, borderRadius: 2, bgcolor: 'primary.main', color: 'primary.contrastText', fontSize: 15, fontWeight: 600 }}>
              <word.Icon sx={{ fontSize: 20 }} />{t(word.let)}
            </Box>
          </Box>
        </Box>
      ) : null}
    </Box>
  );
});
