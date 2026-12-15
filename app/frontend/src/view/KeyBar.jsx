// The key (doc/fcph_impl_ui.md#the-key): one line under the menu bar, for both halves. Any text is a
// key; one is made at random by a press (shown, to be kept), of the kind and length chosen beside it.
// Under the field: what the key is worth. The key is hidden unless shown, and never written anywhere.
import { useRef, useState } from 'react';
import { observer } from 'mobx-react-lite';
import Box from '@mui/material/Box';
import Button from '@mui/material/Button';
import Checkbox from '@mui/material/Checkbox';
import FormControlLabel from '@mui/material/FormControlLabel';
import ButtonGroup from '@mui/material/ButtonGroup';
import IconButton from '@mui/material/IconButton';
import InputAdornment from '@mui/material/InputAdornment';
import Popover from '@mui/material/Popover';
import TextField from '@mui/material/TextField';
import ToggleButton from '@mui/material/ToggleButton';
import Tooltip from '@mui/material/Tooltip';
import Typography from '@mui/material/Typography';
import AutoAwesomeOutlined from '@mui/icons-material/AutoAwesomeOutlined';
import CloseOutlined from '@mui/icons-material/CloseOutlined';
import ContentCopyOutlined from '@mui/icons-material/ContentCopyOutlined';
import ExpandMoreOutlined from '@mui/icons-material/ExpandMoreOutlined';
import KeyOutlined from '@mui/icons-material/KeyOutlined';
import VisibilityOffOutlined from '@mui/icons-material/VisibilityOffOutlined';
import VisibilityOutlined from '@mui/icons-material/VisibilityOutlined';
import { SelectField, WhyDisabled } from '@wwf971/react-comp-misc/mui';
import { NumberField } from '@wwf971/react-comp-misc/mui/NumberField.jsx';
import { keyText } from '../command.js';
import { language, mark, t } from '../i18n.js';
import {
  CHAR_SET_SETTING, caseSensitiveSet, configSet, isCaseSensitive, isCharSetTicked, isCharSetUsed, keyCopy, keyForget, keyGenerate, keyInputRef, keyMadeWhy, keySet, madeAlphabetSize, store,
} from '../store.js';

// how many bits a key made of the kind and length set will hold
export const madeBitsOf = () => {
  const size = madeAlphabetSize();
  return size > 1 ? Math.floor(Number(store.settingOf('key.generateLength') ?? 0) * Math.log2(size)) : 0;
};

const ROW_SX = { display: 'flex', alignItems: 'center', gap: 1.5 };
const FIELD_WIDTH = 230;

// the kinds of character of a key of chosen characters, each ticked or not, and whether case counts:
// while it does not, the small letters are greyed out (letters are capitals alone)
const CharSetPick = observer(function CharSetPick() {
  const isCase = isCaseSensitive();
  return (
    <Box sx={{ width: FIELD_WIDTH, display: 'flex', flexDirection: 'column', gap: 0.25 }}>
      <Box sx={{ display: 'flex', gap: 0.5 }} role="group" aria-label={t('Characters')}>
        {store.offer.charSetList.map((one) => {
          const isLowerOff = one.id === 'lower' && !isCase;
          const button = (
            <ToggleButton value={one.id} size="small" color="primary" selected={isCharSetUsed(one.id)} disabled={isLowerOff}
              onChange={() => configSet(CHAR_SET_SETTING[one.id], !isCharSetTicked(one.id))}
              sx={{ flex: 1, height: 30, px: 0, textTransform: 'none', fontSize: 13, fontVariantNumeric: 'tabular-nums',
                // ticked: filled, so it is told from one not ticked at a glance
                '&.Mui-selected, &.Mui-selected:hover': { bgcolor: 'primary.main', color: 'primary.contrastText', borderColor: 'primary.main' } }}>{one.chars}</ToggleButton>
          );
          return isLowerOff
            ? <WhyDisabled key={one.id} why={t('Case is not counted: letters are capitals alone.')} sx={{ flex: 1, display: 'flex', '& > button': { flex: 1 } }}>{button}</WhyDisabled>
            : <Box key={one.id} sx={{ flex: 1, display: 'flex', '& > button': { flex: 1 } }}>{button}</Box>;
        })}
      </Box>
      <FormControlLabel label={t('Case sensitive')} sx={{ ml: -0.75, mr: 0, '& .MuiFormControlLabel-label': { fontSize: 13 } }}
        control={<Checkbox size="small" checked={isCase} onChange={(event) => caseSensitiveSet(event.target.checked)} sx={{ p: 0.5 }} />} />
    </Box>
  );
});

// the kind and the length of the keys made: chosen here and in the settings, kept at once
export const KeyMadeOption = observer(function KeyMadeOption() {
  const kind = store.offer.keyKindList.find((one) => one.id === store.settingOf('key.generateKind'));
  const why = keyMadeWhy();
  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1.25 }}>
      <Box sx={ROW_SX}>
        <Typography variant="body2" sx={{ flex: 1 }}>{t('Kind')}</Typography>
        <SelectField isCompact label={t('Kind')} value={store.settingOf('key.generateKind')} onChange={(value) => configSet('key.generateKind', value)}
          optionList={store.offer.keyKindList.map((one) => ({ value: one.id, label: t(one.label) }))} sx={{ width: FIELD_WIDTH }} />
      </Box>
      {kind && !kind.alphabetSize ? (
        <Box sx={{ ...ROW_SX, alignItems: 'flex-start' }}>
          <Typography variant="body2" sx={{ flex: 1, pt: 0.625 }}>{t('Characters')}</Typography>
          <CharSetPick />
        </Box>
      ) : null}
      <Box sx={ROW_SX}>
        <Typography variant="body2" sx={{ flex: 1 }}>{t('Length')}</Typography>
        <NumberField size="small" ariaLabel={t('Length')} value={store.settingOf('key.generateLength')} min={8} max={256} onChange={(value) => { if (value !== '') configSet('key.generateLength', value); }} sx={{ width: FIELD_WIDTH }} />
      </Box>
      <Typography variant="caption" color="text.secondary" sx={{ lineHeight: 1.4 }}>
        {kind ? t(kind.note) : ''}{['zh', 'ja'].includes(language.id) ? '' : ' '}
        {why ? <Box component="span" sx={{ color: 'warning.main' }}>{why}</Box> : t('A key made so holds {bits} bits of randomness.', { bits: madeBitsOf() })}
      </Typography>
    </Box>
  );
});

const LEVEL = {
  none: { color: 'text.secondary', word: '' },
  weak: { color: 'error.main', word: mark('weak') },
  fair: { color: 'warning.main', word: mark('fair') },
  strong: { color: 'success.main', word: mark('strong') },
};

const KeyWorth = observer(function KeyWorth() {
  if (!store.key) return <Typography variant="caption" color="text.secondary" noWrap>{t('The same key encrypts and decrypts. It is kept nowhere: not in a file, not in the settings.')}</Typography>;
  const measure = store.keyMeasure;
  if (store.keyMadeBits) {
    return (
      <Typography variant="caption" noWrap sx={{ color: 'success.main', fontVariantNumeric: 'tabular-nums' }}>
        {t('Made here at random: {bits} bits. Keep it somewhere safe; it is kept nowhere by this app.', { bits: store.keyMadeBits })}
      </Typography>
    );
  }
  const level = LEVEL[measure.level] ?? LEVEL.none;
  return (
    <Typography variant="caption" noWrap sx={{ color: level.color, fontVariantNumeric: 'tabular-nums' }}>
      {t('{length} characters: at most {bits} bits ({word}). A word or a date is worth far less than its length.', { length: measure.length, bits: measure.bits, word: t(level.word) })}
    </Typography>
  );
});

export const KeyBar = observer(function KeyBar() {
  const [anchor, setAnchor] = useState(null);
  const optionRef = useRef(null);
  // no key can be made as the settings say: why, and the choices opened beside the button
  const generate = async () => {
    if (keyMadeWhy()) setAnchor(optionRef.current);
    await keyGenerate();
  };
  const adornment = (
    <InputAdornment position="end" sx={{ gap: 0.25 }}>
      <Tooltip title={store.isKeyShown ? t('Hide the key') : t('Show the key')} disableInteractive>
        <IconButton size="small" aria-label={store.isKeyShown ? t('Hide the key') : t('Show the key')} aria-pressed={store.isKeyShown} onClick={() => { store.isKeyShown = !store.isKeyShown; }} onMouseDown={(event) => event.preventDefault()}>
          {store.isKeyShown ? <VisibilityOutlined sx={{ fontSize: 18 }} /> : <VisibilityOffOutlined sx={{ fontSize: 18 }} />}
        </IconButton>
      </Tooltip>
      {store.key ? (
        <>
          <Tooltip title={t('Copy the key')} disableInteractive>
            <IconButton size="small" aria-label={t('Copy the key')} onClick={keyCopy} onMouseDown={(event) => event.preventDefault()}><ContentCopyOutlined sx={{ fontSize: 17 }} /></IconButton>
          </Tooltip>
          <Tooltip title={t('Forget the key')} disableInteractive>
            <IconButton size="small" aria-label={t('Forget the key')} onClick={keyForget} onMouseDown={(event) => event.preventDefault()}><CloseOutlined sx={{ fontSize: 17 }} /></IconButton>
          </Tooltip>
        </>
      ) : null}
    </InputAdornment>
  );
  return (
    <Box sx={{ flex: 'none', bgcolor: 'background.paper', borderBottom: 1, borderColor: 'divider', px: 1.5, pt: 1.25, pb: 0.75 }}>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.25 }}>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.75, flex: 'none' }}>
          <KeyOutlined sx={{ fontSize: 20, color: store.key ? 'primary.main' : 'text.secondary' }} />
          <Typography variant="subtitle2">{t('Key')}</Typography>
        </Box>
        <TextField size="small" fullWidth inputRef={keyInputRef} type={store.isKeyShown ? 'text' : 'password'} value={store.key} onChange={(event) => keySet(event.target.value)}
          placeholder={t('Type any text as the key, or make one')}
          slotProps={{ htmlInput: { 'aria-label': t('Key'), spellCheck: false, autoComplete: 'off', autoCorrect: 'off', autoCapitalize: 'off' }, input: { endAdornment: adornment, sx: { pr: 0.75 } } }} />
        <ButtonGroup variant="contained" disableElevation sx={{ flex: 'none', height: 34, '& .MuiButton-root': { height: 34 } }}>
          <Tooltip title={`${t('A key made at random, here')} (${keyText('Ctrl+G')})`} disableInteractive>
            <Button startIcon={<AutoAwesomeOutlined />} onClick={generate} sx={{ textTransform: 'none', whiteSpace: 'nowrap' }}>{t('Make a key')}</Button>
          </Tooltip>
          <Tooltip title={t('What kind of key is made…')} disableInteractive>
            <Button ref={optionRef} size="small" aria-label={t('What kind of key is made…')} aria-haspopup="true" onClick={(event) => setAnchor(event.currentTarget)} sx={{ px: 0.25, minWidth: 28 }}><ExpandMoreOutlined sx={{ fontSize: 18 }} /></Button>
          </Tooltip>
        </ButtonGroup>
      </Box>
      <Box sx={{ pl: '74px', pt: 0.5, minHeight: 20, minWidth: 0, display: 'flex' }}><KeyWorth /></Box>
      <Popover open={Boolean(anchor)} anchorEl={anchor} onClose={() => setAnchor(null)} anchorOrigin={{ vertical: 'bottom', horizontal: 'right' }} transformOrigin={{ vertical: 'top', horizontal: 'right' }}
        slotProps={{ paper: { sx: { p: 2, width: 400, mt: 0.5 } } }}>
        <Typography variant="subtitle2" sx={{ mb: 1.25 }}>{t('The keys made')}</Typography>
        <KeyMadeOption />
      </Popover>
    </Box>
  );
});
