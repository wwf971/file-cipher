<!-- The model of File Cipher: the design requirements of an encrypted file, the key, encrypting, decrypting, the settings. Children: fcph_impl.md and the documents beside it -->

# File Cipher: the model

File Cipher is a pair: an **encryptor** and a **decryptor**, in one window. Files and folders dropped on the encryptor become **encrypted files**; encrypted files dropped on the decryptor become the files and folders again. Both use one **key**: any text a person types, or one the app makes at random. Only symmetric algorithms: the key that encrypts is the key that decrypts.

<a id="what-an-encrypted-file-never-tells"></a>

## Design requirements: what an encrypted file never tells

**An encrypted file reflects no feature of the algorithm that made it, of the kind of file it holds, or of the folders it holds.** To whoever has no key it is a run of bytes not told from random ones, under a name that means nothing. Every change of the core keeps the requirements below; each is held by a test (`cargo test -p fcph`), named beside it.

| | requirement | how it is met | held by |
| --- | --- | --- | --- |
| R1 | **Nothing of the algorithm.** The file does not say which algorithm encrypted it, nor how its key was stretched, nor with which parameters, nor that this program made it | No mark, no version, no name or number of an algorithm, no parameter and no nonce is written in the clear: the file is a random salt followed by what the algorithm wrote. Nonces are counted, never stored. Every algorithm writes a tag of 16 bytes, so **the file is as long whichever algorithm was used**. Decrypting tries every way of stretching and every algorithm with the key: the one whose tag holds is the one | `format`: `no_byte_is_fixed`, `the_length_is_the_same_for_every_algorithm`, `every_algorithm_is_found_by_the_key_alone`, `every_way_of_stretching_is_found_by_the_key_alone` |
| R2 | **Nothing of the kind of file.** Neither the name, nor the ending of the name, nor any byte says what is inside (a picture, a document, a folder) | The name is 16 letters and digits drawn at random, never made of the original's; what follows it, if anything, is a suffix the person chose (none by default; `.bin`, `.dat`, `.enc` or one of their own), the same for every file of one encryption and never taken from what is inside. The original name is kept inside, encrypted. No byte of the content is in the clear | `work`: `a_folder_goes_into_one_file_and_comes_back` |
| R3 | **Nothing of the folders.** A folder is not a folder of encrypted files: how many files it holds, their names, how they lie under each other, their sizes and their times do not show | A folder, however deep, becomes **one** encrypted file; so do many things encrypted together (*All in one*). Names, places, sizes and times are part of what is encrypted (`fcph_impl.md#what-is-inside`) | `work`: `a_folder_goes_into_one_file_and_comes_back`; `archive`: `a_folder_and_a_file_come_back_as_they_were` |
| R4 | **Little of the length.** The length of the file does not give the exact length of what it holds (which often tells the kind of file, or which file it is) | What is inside is padded before it is encrypted, to a length of few classes (Padmé: at most about 12% longer, less the longer it is) and to no less than 4 KiB | `format`: `padding_is_small_and_never_shorter` |
| R5 | **Any change is noticed.** A byte changed, a part cut off, repeated or put elsewhere, something added: the file is refused, and nothing is put back | Every unit of the file is authenticated with its number and whether it is the last; the length is checked against what the head says; what was put back before a refusal is taken away again | `format`: `a_file_changed_cut_or_extended_is_refused`; `suite`: `a_change_anywhere_is_refused`; `work`: `a_wrong_key_leaves_nothing_behind` |
| R6 | **What was encrypted once opens for good.** An algorithm, a way of stretching and the layout of the file never change once files exist | An algorithm or a way of stretching may be added, never changed or taken away. The version of the layout is written inside the head, encrypted | `work`: `what_was_encrypted_once_opens_for_good` (a file of every algorithm, kept in `core/tests/fixture/`); `kdf`: `the_parameters_never_change` |

What follows from them, accepted:

- **A wrong key and a file that is no encrypted file answer alike** (`format`: `a_wrong_key_and_a_file_of_another_kind_answer_alike`). A file that said "this is an encrypted file, your key is wrong" would be a file that tells something. The app cannot tell them apart either, and says so.
- **Decrypting asks for nothing but the key.** There is no algorithm to choose: it is found by trying. Trying an algorithm costs nothing (a head of 64 bytes); trying a way of stretching costs what stretching costs, so a wrong key is refused after all of them were tried (a few seconds), a right one as soon as its way is reached.
- **The app keeps no record.** What was encrypted to which random name is shown in the window while it is open, and nowhere after: not in the settings, not in a history (`api`: `dropped_things_are_encrypted_and_decrypted_by_jobs` holds that nothing is written). Which file is which is known by decrypting it.

<a id="what-it-still-tells"></a>

What an encrypted file still tells, said as plainly:

- that it exists, where it lies, and when the file system says it was written;
- its length, so roughly how much it holds (the class of its length, R4), and never less than 4 KiB;
- that it is probably encrypted: only encrypted or compressed data looks random. Nothing says by which program or algorithm;
- with *A file each*, how many things were encrypted (a file for each); *All in one* hides that too.

What File Cipher does not do: the original is neither removed nor wiped (it stays as it was); a key typed is as strong as what was typed (stretching slows guessing, it does not make a short key long); nothing hides that a file is there.

<a id="the-key"></a>

## The key

**Any text is a key**: a word, a sentence, a line of random characters, in any script. Its letters are composed the same way on every system (Unicode NFC) before they are used, so the same letters typed on another machine are the same key; nothing else of it is touched (a space counts, a capital counts).

**A key is made at random by the app** when asked (*Make a key*, Ctrl+G): from the randomness of the system, on this machine, sent nowhere. Its kind and length are a setting:

| kind | made of | for |
| --- | --- | --- |
| **Chosen characters** (default: a–z A–Z 0–9, 32 characters: 190 bits) | the kinds ticked: small letters `a–z`, capitals `A–Z`, digits `0–9`, symbols `!#$%&()*+-./:;<=>?@[]^_{}~` (off by default). **Case sensitive**, on by default: off, letters are of one case alone, the capitals (`a–z` is greyed out, saying why) | anywhere a text is accepted; with symbols, the most for its length; without case, a key that loses nothing when read out |
| Easy to read out | small letters and digits without the ones mistaken for each other (`0 o`, `1 l i`), in groups of four | a key said on the phone or typed by hand |
| Hexadecimal | 0–9 a–f | 64 of them are a key of 256 bits |

**Case sensitive** says what the key made is drawn from, nothing more: a key is always used as it is written (`A` and `a` are other keys), so a key made without case is typed in capitals. Nothing ticked (or small letters alone while case is not counted), no key is made, and the choices say why.

A key made is shown (it has to be kept by the person); a key typed is hidden unless shown. Under the field stands what the key is worth: a made key, its bits exactly; a typed one, its bits **at most** (as if every character had been drawn at random among the kinds of character it holds: a word or a date is worth far less, and the line says so).

**The key is kept nowhere.** It is held by the window while it is open, given to the core with each thing to encrypt or decrypt, held there until that job ran, and wiped. It is in no file, no setting, no log. Without it nothing encrypted with it is ever read again: there is no way around a lost key, by design.

**A key is stretched before it is used** (`fcph_impl.md#from-the-key-typed-to-the-key-of-a-file`): a slow computation made anew for every file with random bytes of that file (its salt), so guessing keys costs whoever tries as much for each guess as it costs the person once. Argon2id by default; the way is a setting, and like the algorithm it is written nowhere in the file.

<a id="encrypting"></a>

## Encrypting

What is given to the encryptor (dropped on it, pasted into it, chosen): files and folders, any number at once.

- **A file each** (default): every thing given becomes one encrypted file; a folder is one thing. **All in one**: everything given at once becomes one encrypted file (R3).
- **The algorithm** is chosen in the encryptor (`fcph_impl.md#the-algorithms`: authenticated ciphers, block and stream ciphers authenticated by HMAC, cascades of several ciphers). It changes nothing a person without the key can see (R1).
- **Where the encrypted file goes**: beside what it was made of (default), or always in one folder. Its name: R2.
- <a id="the-suffix"></a>**Its suffix**: **none by default**; or `.bin`, `.dat`, `.enc`, or one the person types (1 to 8 letters and digits). It is chosen in the encryptor and holds for what is encrypted until the window closes; it starts each time from the **default suffix** of the settings (`encrypt.extension`, empty: none). Whatever it is, it is the same for every file of one encryption and says nothing of what a file holds (R2). A suffix is a name only: decrypting never looks at it.
- **The original stays** as it was, untouched.
- Links (symbolic links, junctions) are never followed: they are left out, and the row says which.
- An encrypted file is written under another name and put under its own when whole: a file with its name is a whole file. Stopped or failed, nothing is left behind.

<a id="decrypting"></a>

## Decrypting

What is given to the decryptor: encrypted files (a folder given: the files standing in it). Nothing is chosen: the key finds the algorithm.

- What a file holds is **put back under the names it had**, beside the encrypted file (default) or always in one folder, with the times its files had.
- **Nothing already there is ever written over**: where a name is taken, what is put back gets a number (`report (2).pdf`, `photos (2)/`).
- The encrypted file stays.
- A path inside that would leave the folder things are put back into is refused (a file made by another program pretending to be one of these).
- Refused (a wrong key, a changed file) or stopped, what was put back so far is taken away again.

<a id="the-two-halves"></a>

## The two halves, and what they list

The encryptor lists the encrypted files it made (the random name, what it was made of, its size, how it stands); the decryptor what it put back. Rows are selected as in a file manager; **Ctrl+C puts the files themselves on the clipboard** (pasted into a folder, a message, a mail), **Ctrl+V takes the files a file manager put there** into the half last used. The lists live as long as the window (R: the app keeps no record).

<a id="a-row-remembers-paths"></a>

**A row remembers paths, nothing else**: the paths it was made of and the paths it made, never their content and never the key. What it made is looked at again and again (every two seconds while the window is open, and when it comes back to the front):

- **gone** (moved, renamed or deleted since): the row is greyed out and says *Gone*; what acts on what it made (copy, show in its folder, delete) is greyed out, saying why, and its menu offers **Regenerate**;
- **Regenerate** makes it again from the paths it was made of, **with the key typed now** (the app never kept the one it was made with): an encrypted file comes back under the name it had (a number beside it where that name is taken meanwhile); of what was put back, only the things that went missing come back, each where it was, and what is still there is neither touched nor put back twice. **What it was made of must all be there**: a path that is gone refuses the whole row, which says *What it was made of is no longer there* and which paths. A row that failed or was stopped is regenerated the same way;
- **the key changed since** (typed again, made, forgotten) and the row encrypts: asked first, as the file made again opens with the key now typed alone. The window knows the key changed by a count, holding nothing of the key; decrypting needs no such question (a wrong key is refused);
- **Delete from disk…** takes what the rows selected made away, asked first with its paths: into the Recycle Bin on Windows, where it is got back; **deleted for good on the other systems**. What it was made of is not touched; the rows stay, greyed out, to be regenerated.

<a id="settings"></a>

## Settings

`workspace/config.json` of the data folder (only what differs from its default, `core/src/config.rs`): the language; the algorithm; how the key is stretched; a file each or all in one; where encrypted files go; the default suffix of encrypted files (none); where things are put back; the kind and length of the keys made. **No key and nothing of what was encrypted is ever among them.**

<a id="the-data-folder"></a>

## The data folder

`FCPH_DATA_DIR`, else where `data-location.yaml` of the default folder says, else the default: `data/` beside the folder of the executable, `data-dev/` of the repository for a window developed here. What the app keeps is its `workspace/`: the settings, and nothing else.
