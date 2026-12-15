// What a person may want to know before trusting a file to the app (doc/fcph_core.md): what an
// encrypted file tells and does not, the algorithms, how a key is stretched.
import { observer } from 'mobx-react-lite';
import Box from '@mui/material/Box';
import Tab from '@mui/material/Tab';
import Tabs from '@mui/material/Tabs';
import Typography from '@mui/material/Typography';
import CheckOutlined from '@mui/icons-material/CheckOutlined';
import VisibilityOutlined from '@mui/icons-material/VisibilityOutlined';
import { DetailDialog } from '@wwf971/react-comp-misc/mui';
import { mark, t } from '../i18n.js';
import { store } from '../store.js';

// what an encrypted file never tells, each with why
const HIDDEN_LIST = [
  [mark('The algorithm'), mark('The file holds no mark, no version and no name of an algorithm: without the key its bytes are not told from random ones. Decrypting tries every algorithm with your key; the one that fits is the one.')],
  [mark('The kind of file'), mark('Its name is random and ends the same for every file; the name it had is inside, encrypted. No byte of what it holds shows.')],
  [mark('Folders and names'), mark('A folder, or many things encrypted together, are one file. How many files, their names, their folders, their sizes and their times are all inside.')],
  [mark('Its exact length'), mark('What is inside is padded before it is encrypted (by at most about 12%, to no less than 4 KiB), and the length is the same whichever algorithm was used.')],
  [mark('Any change'), mark('A single byte changed, a part cut off or swapped is noticed: the file is refused and nothing is put back.')],
];

// what it still tells: said as plainly
const SHOWN_LIST = [
  mark('That the file exists, when it was written, and about how large it is.'),
  mark('That it is probably encrypted: only encrypted or compressed data looks random. Nothing says by which program or algorithm.'),
  mark('So a wrong key and a file that is no encrypted file get the same answer: the app cannot tell them apart either.'),
];

const FAMILY_WORD = { aead: mark('Authenticated cipher'), counted: mark('Cipher + HMAC'), cascade: mark('Cascade') };

const TABLE_SX = { borderCollapse: 'collapse', width: '100%', fontSize: 13, '& td, & th': { borderBottom: 1, borderColor: 'divider', py: 0.75, px: 1, verticalAlign: 'top', textAlign: 'left' }, '& th': { fontWeight: 600, color: 'text.secondary', fontSize: 12, position: 'sticky', top: 0, bgcolor: 'background.paper' } };

function TellTab() {
  return (
    <Box sx={{ pt: 1.5 }}>
      <Typography variant="subtitle2" sx={{ mb: 0.5 }}>{t('An encrypted file never tells')}</Typography>
      {HIDDEN_LIST.map(([head, said]) => (
        <Box key={head} sx={{ display: 'flex', gap: 1.25, py: 0.875, borderBottom: 1, borderColor: 'divider' }}>
          <CheckOutlined sx={{ fontSize: 18, color: 'success.main', flex: 'none', mt: 0.125 }} />
          <Box sx={{ minWidth: 0 }}>
            <Typography variant="body2" sx={{ fontWeight: 600 }}>{t(head)}</Typography>
            <Typography variant="body2" color="text.secondary" sx={{ lineHeight: 1.5 }}>{t(said)}</Typography>
          </Box>
        </Box>
      ))}
      <Typography variant="subtitle2" sx={{ mt: 2.5, mb: 0.5 }}>{t('What it still tells')}</Typography>
      {SHOWN_LIST.map((said) => (
        <Box key={said} sx={{ display: 'flex', gap: 1.25, py: 0.625 }}>
          <VisibilityOutlined sx={{ fontSize: 18, color: 'text.secondary', flex: 'none', mt: 0.125 }} />
          <Typography variant="body2" color="text.secondary" sx={{ lineHeight: 1.5 }}>{t(said)}</Typography>
        </Box>
      ))}
    </Box>
  );
}

const AlgorithmTab = observer(function AlgorithmTab() {
  return (
    <Box component="table" sx={TABLE_SX}>
      <thead><tr><th>{t('Algorithm')}</th><th>{t('Family')}</th><th>{t('Key')}</th><th>{t('What it is')}</th></tr></thead>
      <tbody>
        {store.offer.algorithmList.map((one) => (
          <tr key={one.id}>
            <Box component="td" sx={{ fontWeight: 600, whiteSpace: 'nowrap' }}>{one.label}</Box>
            <Box component="td" sx={{ whiteSpace: 'nowrap' }}>{t(FAMILY_WORD[one.family] ?? one.family)}</Box>
            <Box component="td" sx={{ whiteSpace: 'nowrap', fontVariantNumeric: 'tabular-nums' }}>{t('{bits} bits', { bits: one.keyBits })}</Box>
            <td>{t(one.note)}</td>
          </tr>
        ))}
      </tbody>
    </Box>
  );
});

const KdfTab = observer(function KdfTab() {
  return (
    <>
      <Typography variant="body2" color="text.secondary" sx={{ pt: 1.5, pb: 1, lineHeight: 1.5 }}>
        {t('A key typed is short for a cipher, and may be guessed. Before it is used it is stretched: a slow computation, made anew for every file with random bytes of that file, so each guess costs whoever tries as much as it costs you once.')}
      </Typography>
      <Box component="table" sx={TABLE_SX}>
        <thead><tr><th>{t('How the key is stretched')}</th><th>{t('What it is')}</th></tr></thead>
        <tbody>
          {store.offer.kdfList.map((one) => (
            <tr key={one.id}>
              <Box component="td" sx={{ fontWeight: 600, whiteSpace: 'nowrap' }}>{one.label}</Box>
              <td>{t(one.note)}</td>
            </tr>
          ))}
        </tbody>
      </Box>
    </>
  );
});

export const HelpDialog = observer(function HelpDialog({ tab = 'tell' }) {
  return (
    <DetailDialog title={t('How files are encrypted')} onClose={() => { store.dialog = null; }} width="md">
      <Tabs value={tab} onChange={(event, next) => { store.dialog = { kind: 'help', tab: next }; }} sx={{ minHeight: 36, borderBottom: 1, borderColor: 'divider', flex: 'none', '& .MuiTab-root': { minHeight: 36, textTransform: 'none' } }}>
        <Tab value="tell" label={t('What an encrypted file tells')} />
        <Tab value="algorithm" label={t('The algorithms')} />
        <Tab value="kdf" label={t('How a key is stretched')} />
      </Tabs>
      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', pr: 0.5 }}>
        {tab === 'tell' ? <TellTab /> : null}
        {tab === 'algorithm' ? <AlgorithmTab /> : null}
        {tab === 'kdf' ? <KdfTab /> : null}
      </Box>
    </DetailDialog>
  );
});
