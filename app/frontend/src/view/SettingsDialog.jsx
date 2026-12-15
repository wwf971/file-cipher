// The settings (doc/fcph_impl_ui.md#settings), a dialog of one height with four tabs: Encrypting (the
// algorithm, how the key is stretched, several things at once, where encrypted files go and how their
// names end), Decrypting (where things are put back), Key (the keys made), General. A choice is kept
// at once; a text typed is a draft until saved.
import { useEffect, useState } from 'react';
import { observer } from 'mobx-react-lite';
import Box from '@mui/material/Box';
import Button from '@mui/material/Button';
import Tab from '@mui/material/Tab';
import Tabs from '@mui/material/Tabs';
import TextField from '@mui/material/TextField';
import ToggleButton from '@mui/material/ToggleButton';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';
import Typography from '@mui/material/Typography';
import FolderOpenOutlined from '@mui/icons-material/FolderOpenOutlined';
import { ActionButton, DetailDialog, SelectField } from '@wwf971/react-comp-misc/mui';
import { folderPick } from '../api.js';
import { LANGUAGE_LIST, t } from '../i18n.js';
import { configSet, store, suffixDefaultSet } from '../store.js';
import { SuffixSelect } from './SuffixSelect.jsx';
import { KeyMadeOption } from './KeyBar.jsx';

// a label at the left of its row, what it sets at the right; isTop: what it sets is tall
function SettingRow({ label, note, children, isTop = false }) {
  return (
    <Box sx={{ display: 'flex', alignItems: isTop ? 'flex-start' : 'center', gap: 2, py: 0.875, minHeight: 44, borderBottom: 1, borderColor: 'divider' }}>
      <Box sx={{ flex: '1 1 auto', minWidth: 0 }}>
        <Typography variant="body2">{label}</Typography>
        {note ? <Typography variant="caption" color="text.secondary" sx={{ display: 'block', lineHeight: 1.4, mt: 0.25 }}>{note}</Typography> : null}
      </Box>
      <Box sx={{ flex: 'none', display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 1 }}>{children}</Box>
    </Box>
  );
}

const CHOICE_SX = { textTransform: 'none', px: 1.25, py: 0, height: 30, fontSize: 13, whiteSpace: 'nowrap' };

// one of two or three states: the one that holds is marked, a press on another changes it
function Choice({ settingKey, optionList, label }) {
  return (
    <ToggleButtonGroup size="small" exclusive value={store.settingOf(settingKey)} onChange={(event, value) => { if (value) configSet(settingKey, value); }} aria-label={label}>
      {optionList.map(([value, word]) => <ToggleButton key={value} value={value} sx={CHOICE_SX}>{word}</ToggleButton>)}
    </ToggleButtonGroup>
  );
}

// a text of the settings: a draft until saved, written once
const DraftText = observer(function DraftText({ settingKey, label, placeholder, width = 300, isFolder = false }) {
  const kept = store.settingOf(settingKey) ?? '';
  const [draft, setDraft] = useState(null);
  useEffect(() => { setDraft(null); }, [kept]);
  const now = draft ?? kept;
  const isDirty = draft !== null && draft !== kept;
  const save = async () => { if (await configSet(settingKey, now.trim())) setDraft(null); };
  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 0.5 }}>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75 }}>
        <TextField size="small" value={now} placeholder={placeholder} onChange={(event) => setDraft(event.target.value)} onKeyDown={(event) => { if (event.key === 'Enter' && isDirty) save(); }}
          sx={{ width, '& input': { fontSize: 13 } }} slotProps={{ htmlInput: { 'aria-label': label, spellCheck: false } }} />
        {isFolder ? <Button color="inherit" variant="outlined" startIcon={<FolderOpenOutlined />} onClick={async () => { const picked = await folderPick({ title: label }); if (picked) setDraft(picked); }} sx={{ textTransform: 'none', flex: 'none', height: 32 }}>{t('Choose…')}</Button> : null}
      </Box>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75, height: 26 }}>
        <Typography variant="caption" color={isDirty ? 'warning.main' : 'text.secondary'}>{isDirty ? t('Not saved') : t('No changes')}</Typography>
        <Button size="small" color="inherit" disabled={!isDirty} onClick={() => setDraft(null)} sx={{ textTransform: 'none', minWidth: 0 }}>{t('Cancel')}</Button>
        <ActionButton size="small" variant="contained" isCompact disabled={!isDirty} disabledWhy={t('Nothing changed yet.')} onClick={save}>{t('Save')}</ActionButton>
      </Box>
    </Box>
  );
});

// where the files of a half go: beside what they are made of, or always in one folder
const WhereRows = observer(function WhereRows({ side, label, besideWord, note }) {
  const isFolder = store.settingOf(`${side}.outputMode`) === 'folder';
  return (
    <>
      <SettingRow label={label} note={note}>
        <Choice settingKey={`${side}.outputMode`} label={label} optionList={[['beside', besideWord], ['folder', t('Always one folder')]]} />
      </SettingRow>
      {isFolder ? (
        <SettingRow label={t('The folder')} note={t('Made when it is not there. ~ is your own folder.')} isTop>
          <DraftText settingKey={`${side}.outputFolder`} label={t('The folder')} placeholder="~/Documents/encrypted" isFolder />
        </SettingRow>
      ) : null}
    </>
  );
});

const EncryptTab = observer(function EncryptTab() {
  const algorithm = store.offer.algorithmList.find((one) => one.id === store.settingOf('encrypt.algorithm'));
  const kdf = store.offer.kdfList.find((one) => one.id === store.settingOf('encrypt.kdf'));
  return (
    <>
      <SettingRow label={t('Algorithm')} note={algorithm ? t(algorithm.note) : ''}>
        <SelectField isCompact isSearchable label={t('Algorithm')} value={store.settingOf('encrypt.algorithm') ?? ''} onChange={(value) => configSet('encrypt.algorithm', value)}
          optionList={store.offer.algorithmList.map((one) => ({ value: one.id, label: one.label }))} sx={{ width: 300 }} />
      </SettingRow>
      <SettingRow label={t('How the key is stretched')} note={kdf ? t(kdf.note) : ''}>
        <SelectField isCompact label={t('How the key is stretched')} value={store.settingOf('encrypt.kdf') ?? ''} onChange={(value) => configSet('encrypt.kdf', value)}
          optionList={store.offer.kdfList.map((one) => ({ value: one.id, label: one.label }))} sx={{ width: 300 }} />
      </SettingRow>
      <SettingRow label={t('Several things at once')} note={t('Several things dropped at once: an encrypted file for each, or all of them in one.')}>
        <Choice settingKey="encrypt.grouping" label={t('Several things at once')} optionList={[['each', t('A file each')], ['together', t('All in one')]]} />
      </SettingRow>
      <WhereRows side="encrypt" label={t('Where encrypted files go')} besideWord={t('Beside the original')} note={t('The original is never changed nor removed.')} />
      <SettingRow label={t('Default suffix')}
        note={t('An encrypted file is named by 16 letters and digits drawn at random, then its suffix, if any: the same for every file of one encryption, so it says nothing of what a file holds. The Encrypt half starts with this one each time the app opens; another chosen there holds until it closes.')}>
        <SuffixSelect label={t('Default suffix')} value={store.settingOf('encrypt.extension') ?? ''} onChange={suffixDefaultSet} width={160} />
      </SettingRow>
    </>
  );
});

const DecryptTab = observer(function DecryptTab() {
  return (
    <>
      <WhereRows side="decrypt" label={t('Where things are put back')} besideWord={t('Beside the encrypted file')}
        note={t('Under the names they had. Nothing already there is ever written over: where a name is taken, what is put back gets a number (report (2).pdf). The encrypted file stays.')} />
      <SettingRow label={t('Algorithm')} note={t('Nothing to choose: the key finds the algorithm.')} />
    </>
  );
});

const GeneralTab = observer(function GeneralTab() {
  return (
    <>
      <SettingRow label={t('Language')}>
        <SelectField isCompact label={t('Language')} value={store.settingOf('app.language') ?? 'auto'} onChange={(value) => configSet('app.language', value)}
          optionList={LANGUAGE_LIST.map((one) => ({ value: one.id, label: one.id === 'auto' ? t('System') : one.label }))} sx={{ width: 200 }} />
      </SettingRow>
      <SettingRow label={t('Where the settings are kept')} note={t('These settings and nothing else: no key, and nothing of what was encrypted or decrypted.')}>
        <Typography variant="body2" color="text.secondary" sx={{ maxWidth: 380, overflowWrap: 'anywhere', textAlign: 'right' }}>{store.info?.dataDir}</Typography>
      </SettingRow>
    </>
  );
});

export const SettingsDialog = observer(function SettingsDialog({ tab = 'encrypt' }) {
  const close = () => { store.dialog = null; };
  return (
    <DetailDialog title={t('Settings')} onClose={close} width="md">
      <Tabs value={tab} onChange={(event, next) => { store.dialog = { kind: 'settings', tab: next }; }} sx={{ minHeight: 36, borderBottom: 1, borderColor: 'divider', flex: 'none', '& .MuiTab-root': { minHeight: 36, textTransform: 'none' } }}>
        <Tab value="encrypt" label={t('Encrypting')} />
        <Tab value="decrypt" label={t('Decrypting')} />
        <Tab value="key" label={t('Key')} />
        <Tab value="general" label={t('General')} />
      </Tabs>
      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', pr: 0.5 }}>
        {tab === 'encrypt' ? <EncryptTab /> : null}
        {tab === 'decrypt' ? <DecryptTab /> : null}
        {tab === 'key' ? (
          <Box sx={{ pt: 1.5, maxWidth: 460 }}>
            <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>{t('What Make a key makes. Any text typed is a key as well: a made one is only harder to guess.')}</Typography>
            <KeyMadeOption />
          </Box>
        ) : null}
        {tab === 'general' ? <GeneralTab /> : null}
      </Box>
    </DetailDialog>
  );
});
