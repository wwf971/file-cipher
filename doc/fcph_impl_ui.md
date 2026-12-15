<!-- The page of File Cipher: its parts, the store, the commands, the words. Parent: fcph_impl.md -->

# The page

`app/frontend/`: one page, drawn with react-comp-misc's Material UI kit; what it holds and does is `src/store.js` (mobx), what can be done and by which key `src/command.js`; no view calls the core itself.

<a id="the-window"></a>

From the top (`view/App.jsx`):

| part | what | kit |
| --- | --- | --- |
| the menu bar | File (encrypt files, folders; decrypt files; settings), Edit (what is done to the rows selected in the half last used: its name says which), Key, Help; the language at its right | `MenuBar`, `LanguageButton` |
| <a id="the-key"></a>the key (`KeyBar.jsx`) | one field for both halves: any text; hidden unless shown; copied; forgotten. *Make a key* (Ctrl+G) makes one at random and shows it; the arrow beside it opens what keys are made of (`KeyMadeOption`, the same in the settings' tab Key): the kind; for chosen characters, a toggle each for `a–z`, `A–Z`, `0–9`, `!#$%` (ticked: filled) and *Case sensitive* (off: `a–z` greyed out, saying why; turned off while small letters alone are ticked, the capitals are ticked instead); the length; how many bits a key so made holds. Nothing to draw from: *Make a key* opens those choices and says why. Under the field, what the key is worth (`fcph_core.md#the-key`) | |
| <a id="the-halves"></a>the two halves (`CipherPane.jsx`), an edge between them that is dragged | **Encrypt** at the left, **Decrypt** at the right. A half: its head (its name; buttons choosing files, folders; under them how it works: Encrypt its algorithm, the suffix of the files it makes and *A file each \| All in one* (wrapping onto a line of their own in a narrow window; the Decrypt head is then as high, so the two lists start level), Decrypt that there is nothing to choose), then what it lists. **The whole half takes what is dropped on it**; while files are held over it, it is covered and says *Let go to encrypt* | `PanelSplit`, `SelectField` |
| the list of a half | Encrypt: the encrypted file (its random name), how it stands, what it was made of, its size. Decrypt: what was put back, how it stands, the encrypted file, the algorithm found, the size. A row going shows how far; a row refused says why (whole under the pointer, and in a notice). Empty, the half is an invitation to drop | `VirtualTable`, `PointMenu` |
| the status bar | how many were encrypted and decrypted; what is going or failed; where encrypted files go (a click: the settings) | `StatusBar` |

Dialogs: the settings (`SettingsDialog.jsx`: Encrypting, Decrypting, Key, General; a choice is kept at once, a text typed is a draft until saved), a row read whole (`JobDialog.jsx`: every path, the algorithm, how the key was stretched, the times with their zone, what was left out, what went wrong), how files are encrypted (`HelpDialog.jsx`: what an encrypted file tells and does not, the algorithms, how a key is stretched), and the question before quitting while something is going.

<a id="the-suffix"></a>

## The suffix

`view/SuffixSelect.jsx`, one choice in two places: *No suffix*, `.bin`, `.dat`, `.enc`, and *Another…*, which asks for one of the person's own in a small dialog (1 to 8 letters and digits; a dot typed before it is dropped; *Use* greyed out, saying why, until it is one). One of their own, once chosen, stands among the others.

| where | what it sets | kept |
| --- | --- | --- |
| the head of the Encrypt half (its tip: *Suffix of the encrypted files*) | the suffix of what is encrypted now: `store.encryptSuffix`, sent as `extension` with every `encrypt/start` | while the window is open (`null`: the default) |
| Settings › Encrypting › *Default suffix* | the default, `encrypt.extension` (none by default); set there, the Encrypt half takes it at once | in the settings |

<a id="how-things-are-given"></a>

## How things are given to a half

| how | what happens |
| --- | --- |
| **dropped** on a half (files, folders, many at once) | the window tells the page where (`fcph:drop`, `fcph_impl_window.md#drops`); `store.dropTell` finds the half under the point (`[data-pane]`) and calls `filesTake` |
| **pasted** (Ctrl+V, while no field is typed in) | the files a file manager put on the clipboard (`shell/pasteFiles`) go to the half last used (`store.paneActive`: the one last pressed or dropped on) |
| **chosen** (the buttons of the head, the menu File, Ctrl+O, Ctrl+Shift+O, Ctrl+D) | the system's dialog |

`filesTake(kind, pathList)` starts the jobs (`encrypt/start`, `decrypt/start`) with the key. **Without a key what was given waits** in the half (a line saying how many, *Encrypt now* and *Forget them*) and the key's field takes the focus: nothing is lost by dropping first. The rows just made are the ones selected and their table takes the focus, so **Ctrl+C right after takes them**.

<a id="what-is-done-with-rows"></a>

## What is done with rows

Selected as in a file manager (a click, Ctrl/⌘, Shift, the arrows, Ctrl+A).

| key | what |
| --- | --- |
| Ctrl+C | the files the rows made on the clipboard, as files (`shell/copyFiles`): pasted in a folder, a message, a mail. Rows not done are left out |
| Ctrl+Shift+C | their paths, as text |
| Enter, a double click | shown in their folder |
| Delete | taken off the list (a row going is stopped first). **The files stay**: only the row goes |
| the right button | the same, and *Details…* of the row pressed, *Delete from disk…* (asked first, its paths listed; the Recycle Bin on Windows, deleted for good elsewhere), *Stop* |

A row whose things are gone (`isLost`) is drawn dimmed (`VirtualTable` `isDimmedOf`), its state *Gone* (what happened, and that its menu can regenerate it, under the pointer); its menu has **Regenerate** first (`selectedRegenerate`; greyed out without a key, saying why), and what acts on what it made is greyed out by `madeWhy`. A failed or stopped row has *Regenerate* too. A row encrypting made again after the key changed is asked about first (`keyVersion`, a count the key's field moves on, kept by row in `keyVersionById`: nothing of the key). The rows are read again every 2 s while one is done and nothing goes, and when the window comes to the front, so a file moved in the file manager shows at once. Details of a row mark each path made that is gone, and list what it was made of that was gone; *Regenerate* stands there too.

<a id="the-store"></a>

## The store

`store.key` is the key (and nowhere else: not in `localStorage`, not in the settings); `store.jobList` every job of the core, read again every 200 ms while one is waiting or going (`jobWatch`) and not otherwise; `store.selection[kind]` the rows selected in a half (ranges of places: rows are listed in the order they were made, so a place stays a row's); `store.waiting[kind]` what was given while there was no key. What the page remembers of itself (`localStorage`): the widths of the columns, where the edge between the halves stands.

<a id="words"></a>

## Words

Written in English where they are drawn, `t(text, values)`; a text standing in a constant is marked `mark('…')` and translated where it is drawn. Their Japanese and Chinese are `src/i18n-ja.js` and `src/i18n-zh.js`, joined to the kit's own. **What the core says of an algorithm, a way of stretching and a kind of key (`note`, `label`) and what it says when a key does not open a file are drawn translated too**: `tests/i18n.test.mjs` reads them out of the core's source, finds every word of the page, and holds both languages (and that the dictionaries hold nothing drawn nowhere).

## In a browser

`launch-dev fcph-app`: the page over `fcph serve`. What only the window does (`shell/*`) is refused, said; a test stands it in with `window.fcphShell(name, param)`, and gives files to a half by the window's own event: `window.dispatchEvent(new CustomEvent('fcph:drop', { detail: { state: 'drop', pane: 'encrypt', pathList } }))`.
