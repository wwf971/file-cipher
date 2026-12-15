<!-- The window of File Cipher: its command, drops, the clipboard, its start and its end. Parent: fcph_impl.md -->

# The window

One Tauri window (`app/src-tauri/src/main.rs`) over the core: the page calls every api by one command, `api_call` (on a blocking thread, never the window's). A second start shows the first window (single instance, unless `FCPH_DATA_DIR` gives a copy its own data); `--quit` asks a running copy to end (a delivery).

<a id="drops"></a>

## Drops

`dragDropEnabled` is on: the system's drag of files comes to the window, which tells the page (`fcph:drop`):

| state | when | with |
| --- | --- | --- |
| `over` | files entered the window, or moved over it | `x`, `y` |
| `drop` | they were let go | `pathList`, `x`, `y` |
| `leave` | they left, or the drag was given up | |

**`x`, `y` are where, as the system says it**: on Windows in the pixels of the screen (a page scaled for a dense screen counts fewer: the page divides by `devicePixelRatio`), on macOS and Linux in the points the page counts in. The page finds the half under the point (`fcph_impl_ui.md#how-things-are-given`).

<a id="files"></a>

## Files

`shell.rs`, the apis `shell/*` (the core knows no window):

| api | what |
| --- | --- |
| `shell/copyFiles` (`pathList`) | the files on the clipboard as a file manager puts them (Windows: `CF_HDROP`; macOS: file addresses of the pasteboard), by the crate `clipboard-rs`: pasted in a folder or in any program taking files |
| `shell/pasteFiles` | the files a file manager put there: `pathList` (empty when the clipboard holds a text or a picture). An address (`file:///…`) is made a path |
| `shell/copyText` (`text`) | a text (a path, the key) |
| `shell/reveal` (`pathList`) | each shown selected in its folder (the opener plugin) |
| `shell/open` (`pathList`) | opened by the program the system opens it with |

The clipboard is asked on the window's own thread (`run_on_main_thread`).

<a id="closing"></a>

## Closing

Closed while a job is waiting or going (its close button, or the system's way of ending an app), the window does not close: it tells the page (`fcph:closeAsk`), which asks; *Stop and quit* stops every job (what it had written is taken away), waits for them, and quits (`app/quit`). Ended by force, a file half written stays, under a random name ending in `.part`.
