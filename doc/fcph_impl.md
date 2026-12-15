<!-- The core of File Cipher: the layout of an encrypted file, the keys, the algorithms, what is inside, the jobs, the apis, the command line. Parent: fcph_core.md. Children: fcph_impl_ui.md, fcph_impl_window.md, fcph_impl_build.md, fcph_impl_TODO.md -->

# The core

`core/` is the crate `fcph`: every capability, an api each, and no window. The window (`fcph_impl_window.md`), its page (`fcph_impl_ui.md`) and the command line are its clients.

```text
core/src/suite.rs      the algorithms: one unit encrypted and opened under a key of one file
core/src/kdf.rs        a key typed stretched into the master of a file; the key of each algorithm of it
core/src/format.rs     the encrypted file: salt, head, units; written, and opened by trying
core/src/archive.rs    what is inside: files and folders with their names, places and times
core/src/work.rs       one encryption, one decryption: from the files to the files
core/src/job.rs        the jobs of the app: run in the background, their progress read
core/src/keygen.rs     keys made at random (a kind, or the characters chosen); what a key typed is worth at most
core/src/config.rs     the settings, declared
core/src/api.rs        the apis by name: { code, message, data }
core/src/bin/fcph.rs   the command line
core/tests/fixture/    a file of every algorithm and way of stretching: they open for good
core/script-check/     open_reference.py: an encrypted file opened by another implementation
```

<a id="the-encrypted-file"></a>

## The encrypted file

```text
salt (32)  │  head (64) + tag (16)  │  unit 0 (65536) + tag (16)  │  unit 1 + tag  │ … │  the last unit (what is left) + tag (16)
```

- **salt**: 32 random bytes, new for every file. The only bytes not written by an algorithm.
- **head**, encrypted as a unit of its own: `fcph` (4), the version of this layout (1, now `1`), 3 bytes unused, the length of what is inside (8), its length with its padding (8), 40 random bytes. Little-endian. **The mark and the version are inside the encryption**: nothing of them shows (`fcph_core.md#what-an-encrypted-file-never-tells`, R1).
- **units**: what is inside (`#what-is-inside`), followed by zeros up to its padded length, cut into pieces of 65536 bytes; the last is what is left. Each is encrypted with the key of the file and a nonce counted, followed by its tag of 16 bytes.
- **the nonce of a unit** (12 bytes): three zeros, the number of the unit (8, big-endian, from 0), and one byte saying what it is: `0` a unit with more after it, `1` the last unit, `2` the head (number 0). So units cannot be put in another order, repeated or dropped, and the file cannot be cut at a unit. An algorithm whose own nonce is longer takes these 12 bytes first and zeros after.
- **nothing else**: no nonce is stored (it is counted), no algorithm, no parameter. The key of a file is its own (the salt is random), so a count from zero is never used twice under one key.
- **the padded length** (`format::padded_len`, Padmé of *Reducing Metadata Leakage from Encrypted Files and Communication with PURBs*, Nikitin et al., 2019): with `E = floor(log2(L))` and `S = floor(log2(E)) + 1`, the last `E − S` bits of `L` are rounded up. `L` is first raised to 4096.
- **the length of the file**: `32 + 64 + 16 + padded + 16 × ceil(padded / 65536)`: a function of the padded length alone, the same for every algorithm (R1, R4).

<a id="opening"></a>

**Opening** (`format::open`): the salt, the head and its tag are read. For each way of stretching, in the order given (the app: the one that opened the last file first), the key is stretched; for each algorithm the head is tried: the first whose tag holds names the algorithm and the way. Then the length of the file is checked against the head, and every unit is read and its tag checked to the end of the file, the padding too. Nothing holds: `not_opened`, one answer for a wrong key and for a file of another kind.

<a id="from-the-key-typed-to-the-key-of-a-file"></a>

## From the key typed to the key of a file

```text
the key typed (its text in NFC, UTF-8) ─┐
                                        ├─ stretching ──> the master of this file (64 bytes)
the salt of the file (32) ──────────────┘                      │
                              HKDF-Expand (SHA-512), info "file-cipher 1 {algorithm id}" ──> the key the algorithm takes
```

| id | what | parameters |
| --- | --- | --- |
| `argon2id-64m` (default) | Argon2id, version 0x13 | 64 MiB, 3 passes, 1 lane |
| `argon2id-256m` | Argon2id, version 0x13 | 256 MiB, 4 passes, 1 lane |
| `scrypt-128m` | scrypt | N = 2^17, r = 8, p = 1 |
| `pbkdf2-sha512-600k` | PBKDF2-HMAC-SHA-512 | 600 000 rounds |

Each answers 64 bytes. `kdf::tests::the_parameters_never_change` compares each with what another implementation answers (argon2-cffi, Python's hashlib). The key of an algorithm is expanded from the master with the algorithm's id in the info: another key for every algorithm, as long as it takes (a cascade: the keys of its ciphers in the order they are applied, then the authenticating key).

<a id="the-algorithms"></a>

## The algorithms

`suite.rs`: one trait, `Cipher` (`seal(nonce, data) -> tag`, `open(nonce, data, tag)`), and three families. Every tag is 16 bytes.

| family | what | the ids |
| --- | --- | --- |
| **authenticated ciphers** (`aead`), as published, from the RustCrypto crates | the algorithm's own nonce begins with the 12 bytes of the unit | `aes-256-gcm` (default), `chacha20-poly1305`, `xchacha20-poly1305`, `aes-256-gcm-siv`, `aes-256-siv`, `aes-256-ocb3`, `aes-256-eax`, `aes-256-ccm`, `deoxys-ii-256`, `ascon-aead128`, `camellia-256-gcm`, `sm4-gcm` |
| **a cipher counted, authenticated by HMAC** (`counted`) | a block cipher in CTR mode (its block: the 12 bytes of the unit, then a count of 4 bytes from zero, big-endian) or a stream cipher; then HMAC-SHA-512 over the nonce and what was written, cut to 16 bytes (encrypt, then authenticate; checked before anything is decrypted, in constant time) | `aes-256-ctr-hmac`, `serpent-256-ctr-hmac`, `twofish-256-ctr-hmac`, `camellia-256-ctr-hmac`, `kuznyechik-ctr-hmac`, `xsalsa20-hmac` |
| **cascades** (`cascade`) | several of those ciphers one after another, each with a key of 256 bits of its own, authenticated the same way | `aes-twofish`, `aes-twofish-serpent`, `serpent-twofish-aes`, `camellia-kuznyechik`, `chacha20-aes` |

- **An algorithm is added** as a line of `SUITE_LIST` (its id, its name, its family, the length of its key, a line saying what it is, how it is made) and its file in `core/tests/fixture/` (`FCPH_FIXTURE_WRITE=1 cargo test -p fcph what_was_encrypted_once` writes the ones missing). It then is tried when decrypting and offered when encrypting; the words of its line get their Japanese and Chinese (`app/frontend/tests/i18n.test.mjs` holds them).
- **An algorithm is never changed or taken away** (R6): the files encrypted with it would no longer open.
- The tests of `suite.rs` hold for every algorithm: what it encrypted opens; a change of a byte, of the tag, of the nonce or of the key is refused; every byte of its key counts (a cipher that takes keys of several lengths is given its whole key: `LAYER_KEY`).
- ARIA is left out: its crate does not compile in a reasonable time and memory at full optimisation (`fcph_impl_TODO.md`).

<a id="what-is-inside"></a>

## What is inside

`archive.rs`. The files and folders that were encrypted, one after another:

```text
entry := kind (1: a file, 2: a folder) │ length of its path (2) │ its path (UTF-8) │ its time (8, ms since 1970) │ its size (8) │ its bytes
what is inside := entry … entry │ 0
```

A path is relative, its parts joined by `/`, beginning with the name of the thing that was encrypted (`report.pdf`; `photos`, `photos/2026/a.jpg`); a folder comes before what it holds. Two things of one name encrypted together: the second is `name (2)`. Its length is known before anything is written (`archive::plan` lists everything first), so the head can say it and the padding is known: a file that grows or shrinks meanwhile fails the encryption.

**Put back** (`Restorer`): fed a piece at a time. A name at the top that is taken in the folder gets a number; under a new top nothing was there before, and files are made with `create_new`: nothing is written over. A part of a path that is empty, `.`, `..` or holds `/` is refused; on Windows what a name may not hold is replaced by `_` and the name of a device gets one before it. Given up, what it made is taken away (`undo`). `only(tops)`: only those things at the top are put back, each at the place given when it is free (else a number beside it); the rest is read past. `Restored.top_list` says of each thing put back its name inside (`Top.inside`) and where it stands, so a row knows which of its things went missing.

<a id="the-work"></a>

## The work, and jobs

`work::encrypt` and `work::decrypt` are one encryption and one decryption, waited for: what the command line runs. Both take `progress(done, total)` and `is_stopped()`.

<a id="jobs"></a>

`job.rs`: what the app asks is a **job**: waiting, running, done, failed or stopped. Two run at a time (stretching a key takes memory). A job holds its key until it ran, then drops it (wiped). **Jobs are kept in memory alone**: the list is gone with the app, and nothing of it is written.

- **What it made is looked at each time the job is read** (`job/list`): an output whose path no longer is (`symlink_metadata`) is `isGone`; a job done with one gone `isLost`.
- **Before it runs, what it is made of is looked at**: a path gone refuses the job with `MISSING` (*What it was made of is no longer there.*, translated by the page) and `missingList`, before anything is read or written.
- **Made again** (`JobStore::regenerate`, with a key given then): a job done and lost, failed or stopped goes back to waiting, the same job. `again` holds what it made that went missing: an encryption takes the path it had (`work::encrypt` `again`, its name kept when free); a decryption puts back only those things at the top (`Restorer::only`: each where it was, a number beside it when that place is taken; what else the file holds is read past, its paths still checked), the others it made staying as they are. Nothing made before (a job that never succeeded): everything.
- **Sent to the Recycle Bin** (`JobStore::trash`): what jobs done made, still there, through `common_system::file_trash` (a file or a folder; the Recycle Bin on Windows, deleted elsewhere). The jobs stay.

<a id="the-apis"></a>

## The apis

`Api::call(name, param)` answers `{ code, message?, data? }`, code 0 a success.

| api | param | data |
| --- | --- | --- |
| `app/info` | | `version`, `platform`, `dataDir` |
| `config/get`, `config/set` | `key`, `value` | `valueByKey`, `declList` |
| `algorithm/list` | | `algorithmList` (`id`, `label`, `family`, `keyBits`, `note`), `kdfList`, `keyKindList` (`alphabetSize` 0: the characters chosen), `charSetList` (`id`, `chars`, `size`), the defaults |
| `key/generate` | `kind?` (`chars`, `readable`, `hex`), `length?`; for `chars`: `lower?`, `upper?`, `digit?`, `symbol?`, `isCaseSensitive?` (each else the settings'). Nothing to draw from: refused | `key`, `bits` |
| `key/measure` | `key` | `length`, `bits` (at most), `level` (none, weak, fair, strong) |
| `encrypt/start` | `pathList`, `key`, `algorithm?`, `kdf?`, `grouping?` (each, together), `outputDir?`, `extension?` (the suffix: `''` none, else 1 to 8 letters and digits, a dot before it dropped; absent: the default of the settings, `encrypt.extension`) | `jobList` |
| `decrypt/start` | `pathList` (a folder: the files in it), `key`, `outputDir?` | `jobList` |
| `job/list` | | `jobList`, `isBusy` |
| `job/stop`, `job/remove` | `idList` | |
| `job/regenerate` | `idList`, `key` | `count`: the jobs made again (done and lost, failed, stopped); none of them: refused (conflict) |
| `job/trash` | `idList` | `trashCount`, `isRecycled` (Windows), `problemList`; nothing there any more: refused (conflict) |
| `job/clear` | `kind` (encrypt, decrypt, or none: both) | `removeCount` |

A job as read: `id`, `kind`, `state`, `sourceList` and `outputList` (each `path`, `name`, `isDir`), `algorithm`, `kdf`, `bytesDone`, `bytesTotal`, `size`, `fileCount`, `folderCount`, `skipList` (links left out), `problem`, `timeStart`, `timeEnd` (with their zone), `ms`; and, looked at as it is read, `outputList[].isGone`, `isLost` (done, something it made gone), `missingList` (what it was made of that was gone at its last run).

<a id="the-command-line"></a>

## The command line

```sh
fcph encrypt <file or folder…> [--together] [--algorithm ID] [--kdf ID] [--out DIR] [--ext SUFFIX]    # no suffix unless --ext
fcph decrypt <encrypted file…> [--out DIR]
fcph key [--kind chars|readable|hex] [--chars aA0!] [--length 32]    # --chars: a small letters, A capitals, 0 digits, ! symbols (default aA0)
fcph algorithms
fcph serve [--port 45450] [--data DIR]        # developed: the apis over http for the page in a browser
fcph core-call <api> [json] [--data DIR]      # developed: one api of a core opened here
```

The key: `--key-file FILE` (its first line), else the variable `FCPH_KEY`, else `--key TEXT` (which a console remembers and other programs can read while it runs: for tests). It prints the paths of what it made.

<a id="another-implementation"></a>

## Another implementation

`core/script-check/open_reference.py` opens an encrypted file of AES-256-GCM or ChaCha20-Poly1305 with Python's `cryptography` and `argon2-cffi`, from this document alone: the layout is what it is said to be, and a file can be read without this program.

```sh
python3 core/script-check/open_reference.py core/tests/fixture/aes-256-gcm.argon2id-64m.bin "fixture key"
```

## Tests

```sh
cargo test -p fcph         # every algorithm, the keys, the layout, what is inside, the work, the jobs (about 20 s: keys are stretched for real)
```
