# File Cipher

An encryptor and a decryptor for files and folders, in one window. Written in Rust with a Tauri window: the app is `FileCipher.exe` (or `FileCipher.app`), with `fcph` beside it, its command line.

**Download** (Windows 10 or 11, x64): [`FileCipher-windows-x64.zip`](https://github.com/wwf971/file-cipher/releases/download/latest/FileCipher-windows-x64.zip), the one release, `latest`, replaced by each new one while the project is young. Unzip it anywhere and run `app\FileCipher.exe`.

## What it does

- **Drop files or folders on the left half: they are encrypted.** Each becomes one file with a random name, with no suffix or with one you choose (`.bin`, `.dat`, `.enc`, your own; the default is a setting). Drop encrypted files on the right half: what they hold is put back, under the names it had. Many at once, either way. Files copied in the file manager are pasted in (Ctrl+V); the files made are copied out (Ctrl+C) and pasted into a folder, a message, a mail.
- **Any text is a key**, and one is made at random by a press (of the characters you tick, a–z, A–Z, 0–9, symbols, case sensitive or not; or easy to read out; or hexadecimal; of the length you choose). The same key decrypts. It is kept nowhere.
- **An encrypted file tells nothing**: without the key its bytes are not told from random ones. It holds no mark, no version and no name of an algorithm; its name is random; a folder with everything in it is one file; its length is padded and is the same whichever algorithm was used. See [`doc/fcph_core.md`](doc/fcph_core.md#what-an-encrypted-file-never-tells) for the requirements, how each is met, and what a file still tells.
- **Many symmetric algorithms**, chosen when encrypting and found by the key when decrypting: AES-256 in GCM, GCM-SIV, SIV, OCB3, EAX and CCM; ChaCha20-Poly1305 and XChaCha20-Poly1305; Deoxys-II; Ascon-AEAD128; Camellia and SM4 in GCM; AES, Serpent, Twofish, Camellia, Kuznyechik and XSalsa20 authenticated by HMAC-SHA-512; cascades of several ciphers (AES, then Twofish, then Serpent, …).
- **A key is stretched** before it is used (Argon2id by default; scrypt, PBKDF2), anew for every file.
- **Nothing is written over, nothing half made is left**: the original stays as it was; what is put back beside something of the same name gets a number; a changed file or a wrong key is refused and leaves nothing behind.
- **The app keeps no record** of what it encrypted, and no key.
- **English, 简体中文, 日本語**.

## The command line

```sh
fcph key                                     # a key made at random, printed
FCPH_KEY='…' fcph encrypt photos report.pdf  # an encrypted file for each, beside it (no suffix; --ext bin for one); its path printed
FCPH_KEY='…' fcph decrypt 4k2n8x0q1m7c5t9b
fcph algorithms
```

## How it is built

```text
core/                 the crate fcph: every capability as an api; the command line (src/bin/fcph.rs)
app/src-tauri/        the window (Tauri): drops, the clipboard's files
app/frontend/         the page (React, Material UI)
doc/                  the model and its requirements, the implementation of each layer, what is not built yet
```

Building needs Rust, Node.js, and checkouts of two sibling projects: `rust-common` (Rust code shared with other programs) and `react-comp-misc` (the UI kit); see [`doc/fcph_impl_build.md`](doc/fcph_impl_build.md).

```sh
cd app && npm install
node script-build/run-build.js win     # build/win/FileCipher.exe and fcph.exe, cross-built on macOS (cargo-xwin, LLVM)
cargo test -p fcph && npm run test:frontend
```

The layout of an encrypted file is written down ([`doc/fcph_impl.md`](doc/fcph_impl.md#the-encrypted-file)) and read by a short second implementation ([`core/script-check/open_reference.py`](core/script-check/open_reference.py)): a file can be opened without this program.

## Documents

- [`doc/fcph_core.md`](doc/fcph_core.md): the design requirements, the key, encrypting, decrypting.
- [`doc/fcph_impl.md`](doc/fcph_impl.md) and the documents beside it: how each layer works.
- [`doc/fcph_impl_TODO.md`](doc/fcph_impl_TODO.md): what is not built yet.
- [`AGENTS.md`](AGENTS.md): where a coding agent starts.
