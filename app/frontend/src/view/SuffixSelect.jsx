// The suffix of the encrypted files (doc/fcph_impl_ui.md#the-suffix): none, a common one, or one of
// the person's own, typed in a small dialog. The same choice stands in the Encrypt half (the suffix of
// what is encrypted now) and in the settings (the default it starts from). Whatever it is, it is the
// same for every file of one encryption and says nothing of what a file holds
// (doc/fcph_core.md#what-an-encrypted-file-never-tells, R2).
import { useState } from 'react';
import { observer } from 'mobx-react-lite';
import Box from '@mui/material/Box';
import TextField from '@mui/material/TextField';
import Tooltip from '@mui/material/Tooltip';
import { FormDialog, SelectField } from '@wwf971/react-comp-misc/mui';
import { t } from '../i18n.js';

// the suffixes offered at once, besides none
export const SUFFIX_LIST = ['bin', 'dat', 'enc'];
// the values of the select that are no suffix (an empty value would read as nothing chosen)
const NONE = '-none';
const OTHER = '-other';

export const suffixLabel = (suffix) => (suffix ? `.${suffix}` : t('No suffix'));
// a suffix as typed: the dot before it is not part of it
const suffixBare = (text) => text.trim().replace(/^\.+/, '');
const isSuffixValid = (text) => /^[A-Za-z0-9]{1,8}$/.test(suffixBare(text));

// a suffix of the person's own, typed
function SuffixDialog({ onDone, onClose }) {
  const [text, setText] = useState('');
  const isValid = isSuffixValid(text);
  const use = () => { if (isValid) onDone(suffixBare(text)); };
  return (
    <FormDialog title={t('A suffix of your own')} width="xs" actionLabel={t('Use')} onAction={use} onClose={onClose}
      isDisabled={!isValid} actionWhy={text.trim() ? t('Letters and digits, at most 8.') : t('Type the suffix first.')}>
      <TextField autoFocus size="small" value={text} onChange={(event) => setText(event.target.value)} onKeyDown={(event) => { if (event.key === 'Enter') use(); }}
        placeholder="dat" error={Boolean(text.trim()) && !isValid} helperText={t('Letters and digits, at most 8; the dot is put before it.')}
        slotProps={{ htmlInput: { 'aria-label': t('A suffix of your own'), spellCheck: false, autoComplete: 'off' } }} />
    </FormDialog>
  );
}

// value: the suffix ('' : none); onChange(suffix); label: what it is (for a screen reader, and under
// the pointer when isLabelTip: where no words beside it say so)
export const SuffixSelect = observer(function SuffixSelect({ value, onChange, label, width = 120, isLabelTip = false }) {
  const [isTyping, setIsTyping] = useState(false);
  const suffix = value ?? '';
  const optionList = [
    { value: NONE, label: t('No suffix') },
    ...SUFFIX_LIST.map((one) => ({ value: one, label: `.${one}` })),
    // one of the person's own, once chosen, stands among them
    ...(suffix && !SUFFIX_LIST.includes(suffix) ? [{ value: suffix, label: `.${suffix}` }] : []),
    { value: OTHER, label: t('Another…') },
  ];
  const choose = (chosen) => {
    if (chosen === OTHER) setIsTyping(true);
    else onChange(chosen === NONE ? '' : chosen);
  };
  return (
    <>
      <Tooltip disableInteractive placement="top" title={isLabelTip ? label : ''}>
        <Box sx={{ display: 'flex', flex: 'none' }}>
          <SelectField isCompact label={label} value={suffix || NONE} onChange={choose} optionList={optionList} sx={{ width }} />
        </Box>
      </Tooltip>
      {isTyping ? <SuffixDialog onClose={() => setIsTyping(false)} onDone={(typed) => { setIsTyping(false); onChange(typed); }} /> : null}
    </>
  );
});
