<!-- Building, running and delivering File Cipher. Parent: fcph_impl.md -->

# Building and delivering

<a id="what-the-page-takes"></a>

## What the page takes

`app/script-build/locate.js` finds **react-comp-misc** (`FCPH_REACT_COMP_MISC`, else the checkout beside the year folders), whose Material UI kit the page is drawn with. The core takes **the crates of rust-common** by paths of its `Cargo.toml` (`../../../rust-common/{error,data-folder}`), and the algorithms from crates.io (the RustCrypto crates).

<a id="running-it-from-the-source"></a>

## Running it from the source

```sh
launch-dev fcph          # its window (tauri dev) over the page of vite (45451); data in data-dev/
launch-dev fcph-app      # the page in a browser: vite (45451) and fcph serve (45450)
```

In a browser what only the window does (the clipboard's files, a file shown in its folder) is refused, said; a test stands it in (`fcph_impl_ui.md`, *In a browser*).

## Building

```sh
launch-dev fc                          # (file-cipher) the Windows exe, built here alone: nothing sent
launch-dev fc --target mac             # the mac app
cd app && node script-build/run-build.js win     # build/win/FileCipher.exe (the window) and fcph.exe (the command line), cross-built on macOS
```

The Windows build needs the Rust target `x86_64-pc-windows-msvc`, `cargo-xwin` and LLVM (`brew install llvm lld`), as the other programs of rust-apps do. On the machine the exe needs the WebView2 runtime and nothing else. The icon: `app/icon/{date}/icon.svg`, its files derived by db-migration-tool's `icon_derive.py`.

Debug builds compile what the core depends on at full optimisation (`Cargo.toml`: `profile.dev.package."*"`): whole files pass through the ciphers in the tests and in a window developed here.

<a id="delivering"></a>

## Delivering

```sh
launch-dev fc-win              # (file-cipher-win, fcph-win) build win, then ../copy_to_dest.py
```

`copy_to_dest.py` stands beside the repository (it names the test machine) and copies the exes (`FileCipher.exe`, `fcph.exe`) to `Project-Code/.cache/file-cipher/app/` on pc-x17 when they are newer. The data is in `.cache/file-cipher/data/` there (the settings alone), never touched. A copy running there is asked to quit (`FileCipher.exe --quit`, run in the desktop session by a scheduled task), ended by force when it does not, replaced, and started again; still running, its file is renamed and the new one put in place.

<a id="releasing"></a>

## Releasing

While the project is young there are **no version numbers: one release, `latest`, replaced by each release** (the versions in `Cargo.toml`, `tauri.conf.json` and `package.json` stay 0.0.1 until the project is stable enough for numbered releases).

```sh
launch-dev fc-release          # (file-cipher-release) build win, then app/script-build/release-latest.js
cd app && node script-build/release-latest.js [--no-build]
```

The script zips `app\FileCipher.exe` and `app\fcph.exe` as `FileCipher-windows-x64.zip` (Windows only), takes away the release `latest` and its tag, puts the tag on the commit checked out (which must be pushed: it refuses otherwise) and makes the release again; its notes say the commit and the time it was built. The download stays at one address: `https://github.com/wwf971/file-cipher/releases/download/latest/FileCipher-windows-x64.zip`.

## Looking at it on Windows

The core alone over SSH: `fcph.exe` beside the app (`fcph encrypt …`, `fcph decrypt …`, the key in the variable `FCPH_KEY`). The window, drops and the clipboard only in the desktop session: look whether the person is at the machine first (`quser`).
