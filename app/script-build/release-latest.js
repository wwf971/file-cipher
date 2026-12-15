// Publishes the one release of File Cipher (doc/fcph_impl_build.md#releasing): while the project is
// young there are no version numbers, only `latest`, replaced by each release. The Windows build is
// made (unless --no-build), zipped as FileCipher-windows-x64.zip (app\FileCipher.exe and app\fcph.exe:
// the data folder is made beside app\ when it runs), the release and the tag `latest` before it taken
// away, the tag put on the commit checked out (which must be on GitHub already), and the release made
// again with the zip.
//
//   node script-build/release-latest.js [--no-build]
//
// Needs gh (logged in to the account owning the repository) and zip.
const { execFileSync, spawnSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const APP_DIR = path.join(__dirname, '..');
const REPO_DIR = path.join(APP_DIR, '..');
const TAG = 'latest';
const ASSET = 'FileCipher-windows-x64';

const run = (command, argList, option = {}) => {
  console.log(`  = ${command} ${argList.join(' ')}`);
  return execFileSync(command, argList, { cwd: REPO_DIR, stdio: option.isQuiet ? 'pipe' : 'inherit', encoding: 'utf8' });
};
const read = (command, argList) => execFileSync(command, argList, { cwd: REPO_DIR, encoding: 'utf8' }).trim();

// the time it was made, with its zone: 2026-12-13 23:40 +09
function timeText(date) {
  const offset = -date.getTimezoneOffset();
  const local = new Date(date.getTime() + offset * 60000).toISOString();
  const abs = Math.abs(offset);
  return `${local.slice(0, 10)} ${local.slice(11, 16)} ${offset >= 0 ? '+' : '-'}${String(Math.floor(abs / 60)).padStart(2, '0')}${abs % 60 ? String(abs % 60).padStart(2, '0') : ''}`;
}

function main() {
  const repo = read('gh', ['repo', 'view', '--json', 'nameWithOwner', '--jq', '.nameWithOwner']);
  const commit = read('git', ['rev-parse', 'HEAD']);
  const subject = read('git', ['log', '-1', '--format=%s']);
  // the tag names a commit GitHub has
  const branch = read('git', ['rev-parse', '--abbrev-ref', 'HEAD']);
  const remote = spawnSync('git', ['branch', '-r', '--contains', commit], { cwd: REPO_DIR, encoding: 'utf8' }).stdout.trim();
  if (!remote) throw new Error(`${commit.slice(0, 7)} (${branch}) is not on GitHub yet: push it first`);
  const dirty = read('git', ['status', '--porcelain']);
  if (dirty) console.log(`note: what is not committed is in the build, not in the commit the tag names:\n${dirty}`);

  if (!process.argv.includes('--no-build')) run('node', [path.join('app', 'script-build', 'run-build.js'), 'win']);
  const buildDir = path.join(APP_DIR, 'build', 'win');
  const stageDir = path.join(APP_DIR, 'build', 'release');
  fs.rmSync(stageDir, { recursive: true, force: true });
  fs.mkdirSync(path.join(stageDir, ASSET, 'app'), { recursive: true });
  for (const name of ['FileCipher.exe', 'fcph.exe']) {
    const from = path.join(buildDir, name);
    if (!fs.existsSync(from)) throw new Error(`${from} is not built: node script-build/run-build.js win`);
    fs.copyFileSync(from, path.join(stageDir, ASSET, 'app', name));
  }
  execFileSync('zip', ['-qr', `${ASSET}.zip`, ASSET], { cwd: stageDir, stdio: 'inherit' });
  const zip = path.join(stageDir, `${ASSET}.zip`);

  const notes = `The one release of File Cipher: files and folders encrypted by dropping them on a window, into files that tell nothing (not the algorithm, not the kind of file, not the folders), and decrypted with the key alone. There are no version numbers yet: this release is replaced by the next one.

Built from ${commit.slice(0, 7)} (${subject}), ${timeText(new Date())}.

**Download** \`${ASSET}.zip\`, unzip it anywhere and run \`app\\FileCipher.exe\`. It keeps its settings (and nothing else) in the folder \`data\` beside \`app\`. Windows 10 or 11 (x64) with the WebView2 runtime (part of Windows 11).

- Drop files or folders on the left half to encrypt them, encrypted files on the right half to decrypt them; or paste files copied in Explorer (Ctrl+V), and copy the files made (Ctrl+C).
- Any text is a key, or one is made at random of the characters you choose. It is kept nowhere.
- 23 symmetric algorithms (AES, ChaCha20, Serpent, Twofish, Camellia, cascades, …); decrypting finds the algorithm by the key.
- An encrypted file has a random name and, inside, the names, folders and times of what it holds; its suffix is yours to choose (none by default).
- What a row made, moved or deleted since, can be regenerated from what it was made of; what it made can be sent to the Recycle Bin.
- \`app\\fcph.exe\`: the command line (\`fcph encrypt …\`, \`fcph decrypt …\`, \`fcph key\`).
- English, 简体中文, 日本語.
`;
  const notesFile = path.join(stageDir, 'notes.md');
  fs.writeFileSync(notesFile, notes);

  // the release before, and its tag, taken away; the tag put on this commit
  spawnSync('gh', ['release', 'delete', TAG, '--repo', repo, '--yes', '--cleanup-tag'], { cwd: REPO_DIR, stdio: 'inherit' });
  run('git', ['tag', '-f', TAG, commit]);
  run('git', ['push', '-f', 'origin', `refs/tags/${TAG}`]);
  run('gh', ['release', 'create', TAG, zip, '--repo', repo, '--title', 'File Cipher (latest)', '--notes-file', notesFile, '--verify-tag', '--latest']);
  console.log(`released: https://github.com/${repo}/releases/tag/${TAG}`);
  console.log(`download: https://github.com/${repo}/releases/download/${TAG}/${ASSET}.zip`);
}

try {
  main();
} catch (error) {
  console.error(`the release failed: ${error.message}`);
  process.exit(1);
}
