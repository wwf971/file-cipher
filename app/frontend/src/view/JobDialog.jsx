// One row read whole (doc/fcph_impl_ui.md#a-row-read-whole): what it was made of, what it made and
// where, how (the algorithm, how the key was stretched), how long it took, what was left out, what
// went wrong.
import { observer } from 'mobx-react-lite';
import Box from '@mui/material/Box';
import Typography from '@mui/material/Typography';
import AutorenewOutlined from '@mui/icons-material/AutorenewOutlined';
import ContentCopyOutlined from '@mui/icons-material/ContentCopyOutlined';
import FolderOpenOutlined from '@mui/icons-material/FolderOpenOutlined';
import { ActionButton, DetailDialog, KeyValue, sizeText } from '@wwf971/react-comp-misc/mui';
import { timeShort } from '@wwf971/react-comp-misc/mui/time-text.js';
import { call, textCopy } from '../api.js';
import { mark, t } from '../i18n.js';
import { algorithmLabelOf, isRegenerable, jobListOf, kdfLabelOf, selectedRegenerate, store } from '../store.js';

// the row of a job, alone selected in its half (what Regenerate here acts on)
function selectionOfJob(job) {
  const at = jobListOf(job.kind).findIndex((one) => one.id === job.id);
  if (at >= 0) store.selection[job.kind] = { rangeList: [[at, at]], focus: at, anchor: at };
}

const STATE_WORD = { waiting: mark('Waiting'), running: mark('Going'), done: mark('Done'), failed: mark('Refused'), stopped: mark('Stopped') };

// paths, a line each; one gone (moved, renamed, deleted) said so after it
const PathLines = ({ list, goneOf = () => false }) => (
  <Box sx={{ display: 'flex', flexDirection: 'column', gap: 0.25 }}>
    {list.map((path) => (
      <Box key={path} sx={{ overflowWrap: 'anywhere', color: goneOf(path) ? 'text.disabled' : undefined }}>
        {path}{goneOf(path) ? <Box component="span" sx={{ color: 'warning.main', ml: 1, whiteSpace: 'nowrap' }}>{t('no longer there')}</Box> : null}
      </Box>
    ))}
  </Box>
);

export const JobDialog = observer(function JobDialog({ id }) {
  const job = store.jobList.find((one) => one.id === id);
  const close = () => { store.dialog = null; };
  if (!job) return <DetailDialog title={t('Taken off the list')} onClose={close} width="sm" />;
  const isEncrypt = job.kind === 'encrypt';
  const outputPathList = job.outputList.map((one) => one.path);
  const sourcePathList = job.sourceList.map((one) => one.path);
  const isDone = job.state === 'done';
  const goneSet = new Set(job.outputList.filter((one) => one.isGone).map((one) => one.path));
  const madePathList = outputPathList.filter((path) => !goneSet.has(path));
  const notThereWhy = !isDone ? t('It is not done.') : madePathList.length ? '' : t('What these rows made is no longer where it was made: moved, renamed or deleted. Regenerate it first.');
  const act = async (work) => {
    try {
      await work();
    } catch (error) {
      store.noticeSet('error', error.message);
    }
  };
  return (
    <DetailDialog title={isEncrypt ? t('An encryption') : t('A decryption')} onClose={close} width="sm"
      headerActions={(
        <>
          {isRegenerable(job) ? (
            <ActionButton size="small" icon={<AutorenewOutlined />} disabled={!store.key} disabledWhy={t('There is no key: type it first.')}
              onClick={() => { selectionOfJob(job); selectedRegenerate(job.kind); }}>{t('Regenerate')}</ActionButton>
          ) : null}
          <ActionButton size="small" icon={<ContentCopyOutlined />} disabled={Boolean(notThereWhy)} disabledWhy={notThereWhy} onClick={() => act(async () => { await textCopy(madePathList.join('\n')); store.noticeSet('success', t('The path is on the clipboard.')); })}>{t('Copy the path')}</ActionButton>
          <ActionButton size="small" icon={<FolderOpenOutlined />} disabled={Boolean(notThereWhy)} disabledWhy={notThereWhy} onClick={() => act(() => call('shell/reveal', { pathList: madePathList.slice(0, 10) }))}>{t('Show in its folder')}</ActionButton>
        </>
      )}>
      <Box sx={{ overflowY: 'auto', flex: 1, minHeight: 0, pr: 0.5 }}>
        <KeyValue item={[
          [t('State'), t(STATE_WORD[job.state] ?? job.state)],
          job.problem ? [t('What went wrong'), <Typography key="problem" variant="body2" color="error">{t(job.problem)}</Typography>] : null,
          [isEncrypt ? t('Encrypted file') : t('Put back'), outputPathList.length ? <PathLines key="out" list={outputPathList} goneOf={(path) => goneSet.has(path)} /> : ''],
          job.missingList?.length ? [t('No longer there'), <PathLines key="missing" list={job.missingList} />] : null,
          [isEncrypt ? t('Made of') : t('Encrypted file'), <PathLines key="in" list={sourcePathList} />],
          [t('Algorithm'), job.algorithm ? algorithmLabelOf(job.algorithm) : ''],
          [t('The key stretched by'), job.kdf ? kdfLabelOf(job.kdf) : ''],
          [isEncrypt ? t('Size of the encrypted file') : t('Size of what was put back'), isDone ? `${sizeText(job.size)} (${Number(job.size).toLocaleString('en-US')} B)` : ''],
          [t('Holds'), isDone ? t('{files} files, {folders} folders', { files: job.fileCount, folders: job.folderCount }) : ''],
          [t('Started'), timeShort(job.timeStart)],
          [t('Ended'), timeShort(job.timeEnd)],
          [t('Took'), job.timeEnd ? t('{seconds} s', { seconds: (job.ms / 1000).toFixed(2) }) : ''],
          job.skipList?.length ? [t('Left out (links are not followed)'), <PathLines key="skip" list={job.skipList} />] : null,
        ]} />
      </Box>
    </DetailDialog>
  );
});
