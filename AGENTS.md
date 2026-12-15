# Agent guide

File Cipher (`fcph`): an encryptor and a decryptor in one window. Files and folders dropped on the encryptor become encrypted files **that tell nothing** (not the algorithm, not the kind of file, not the folders); encrypted files dropped on the decryptor become the files and folders again, with the key alone. Any text is a key; one is made at random here. Many symmetric algorithms. This repository is the app; the folder holding it (`../AGENTS.md`), the one above (`../../AGENTS.md`: rust-apps, and the Rust code its programs share in `rust-common/`) and react-doc-apps' guide (`@react-doc-apps/AGENTS.md`: the Material UI kit its page is drawn with) are read first.

```text
core/                    the crate fcph: every capability, an api each; no window (doc/fcph_impl.md)
  src/suite.rs           the algorithms: authenticated ciphers, ciphers authenticated by HMAC, cascades
  src/kdf.rs             a key typed stretched into the keys of one file
  src/format.rs          the encrypted file: salt, head, units; opened by trying every algorithm
  src/archive.rs         what is inside: files and folders, their names, places and times
  src/work.rs            one encryption, one decryption
  src/job.rs             the jobs of the app, in memory alone
  src/keygen.rs          keys made at random; what a key typed is worth
  src/config.rs          the settings, declared
  src/api.rs             the apis by name: { code, message, data }
  src/bin/fcph.rs        the command line (fcph encrypt, decrypt, key; fcph serve for the page in a browser)
  tests/fixture/         a file of every algorithm: they open for good
  script-check/          open_reference.py: an encrypted file opened by another implementation
app/src-tauri/           the window (Tauri): api_call; drops told to the page; shell.rs: the clipboard's files
app/frontend/            the page (doc/fcph_impl_ui.md)
app/script-build/        run-build.js (mac, win), locate.js (react-comp-misc)
doc/                     fcph_core.md (the model and the design requirements), fcph_impl*.md (a layer each), fcph_impl_TODO.md
```

## When about to do something, read this first

- **Anything**: `doc/fcph_core.md`, and first of all its **design requirements** (`#what-an-encrypted-file-never-tells`, R1 to R6): what an encrypted file never tells, how each requirement is met, the test that holds it. **A change that writes anything in the clear into an encrypted file, makes its length depend on the algorithm, names it after what it holds, or keeps a record of what was encrypted breaks them.**
- **An algorithm or a way of stretching a key**: `doc/fcph_impl.md#the-algorithms`. One is added (a line of `SUITE_LIST` or `KDF_LIST`, its file in `core/tests/fixture/`, its words in both languages); **none is ever changed or taken away**, nor the layout of the file: what was encrypted once opens for good (R6).
- **A capability** (a setting, a kind of key, what a job does): `doc/fcph_impl.md`. **It is an api of the core** (`core/src/api.rs`), tested by the tests of its module (`cargo test -p fcph`); the window and the page only call it. A setting is a declared key of `core/src/config.rs`.
- **The key**: it is held by the page while the window is open and by a job until it ran; **it is never written** (no file, no setting, no log, no `localStorage`), and nothing of what was encrypted is either.
- **A piece of UI**: `@react-doc-apps/AGENTS.md` (*The general components*), then `doc/fcph_impl_ui.md`. The menu bar, the two halves and their edge, the lists, the status bar, a menu at the pointer are components of react-comp-misc's Material UI kit (`MenuBar`, `PanelSplit`, `VirtualTable`, `StatusBar`, `PointMenu`, `SelectField`, `NumberField`, `DetailDialog`); what they lack is added there, general. Every text goes through `t()` (or `mark()` in a constant) and has its Japanese and Chinese (`app/frontend/src/i18n-ja.js`, `i18n-zh.js`; `npm run test:frontend` holds them, the core's words too).
- **Drops, the clipboard, closing**: `doc/fcph_impl_window.md`.
- **Build, deliver or release**: `doc/fcph_impl_build.md`. `launch-dev fc` (build here), `launch-dev fc-win` (build and send to the test machine), `launch-dev fc-release` (the one GitHub release, `latest`: no version numbers while the project is young).
- **What is not built yet**: `doc/fcph_impl_TODO.md`.

## Tests

```sh
cargo test -p fcph                    # the core: every algorithm, the keys, the layout, what is inside, the jobs (about 20 s)
cd app && npm run test:frontend       # the page: every word translated
```

A change is committed only when asked. A commit message is one line, highly summarized, the principal before its properties.
