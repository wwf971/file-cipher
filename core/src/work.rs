//! One encryption and one decryption, from the files to the files (doc/fcph_impl.md#the-work): what a
//! job of the app runs (`job.rs`) and what the command line runs itself.

use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::archive::{self, Restorer, Top};
use crate::error::{Result, external};
use crate::format::{self, Writer};
use crate::kdf::Kdf;
use crate::suite::Suite;
use crate::util::id_new;

/// how many characters the random name of an encrypted file has
const NAME_LEN: usize = 16;

pub struct EncryptDone {
    pub output: PathBuf,
    pub size: u64,
    pub file_count: u64,
    pub folder_count: u64,
    pub skip_list: Vec<String>,
}

/// a name no file of the folder has: random, never made of what is encrypted
fn output_place(out_dir: &Path, extension: &str) -> PathBuf {
    loop {
        let name = if extension.is_empty() { id_new(NAME_LEN) } else { format!("{}.{extension}", id_new(NAME_LEN)) };
        let place = out_dir.join(name);
        if place.symlink_metadata().is_err() {
            return place;
        }
    }
}

/// the files and folders named encrypted into one file of `out_dir`. `again`: the file made before, made
/// again (its name kept when its place is free). `progress(done, total)`: bytes of what is inside;
/// `is_stopped`: asked between pieces (stopped, nothing is left behind)
#[allow(clippy::too_many_arguments)]
pub fn encrypt(
    source_list: &[PathBuf],
    key: &[u8],
    suite: &'static Suite,
    kdf: &'static Kdf,
    out_dir: &Path,
    extension: &str,
    again: Option<&Path>,
    progress: &dyn Fn(u64, u64),
    is_stopped: &dyn Fn() -> bool,
) -> Result<EncryptDone> {
    let plan = archive::plan(source_list)?;
    progress(0, plan.payload_len);
    std::fs::create_dir_all(out_dir).map_err(|error| external(format!("the folder {} could not be made: {error}", out_dir.display())))?;
    let output = match again {
        Some(before) if before.symlink_metadata().is_err() => before.to_path_buf(),
        _ => output_place(out_dir, extension),
    };
    // written under another random name, put under its own when whole: a file with the name is a whole file
    let partial = out_dir.join(format!("{}.part", id_new(NAME_LEN)));
    let done = (|| {
        let file = File::options().write(true).create_new(true).open(&partial).map_err(|error| external(format!("nothing could be written in {}: {error}", out_dir.display())))?;
        let mut writer = Writer::start(BufWriter::with_capacity(1 << 20, file), key, suite, kdf, plan.payload_len)?;
        let size = writer.file_len();
        let mut given = 0u64;
        archive::write(
            &plan,
            &mut |piece| {
                writer.write(piece)?;
                given += piece.len() as u64;
                progress(given, plan.payload_len);
                Ok(())
            },
            is_stopped,
        )?;
        let mut out = writer.finish()?;
        out.flush()?;
        let file = out.into_inner().map_err(|error| external(format!("the file could not be written: {}", error.error())))?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&partial, &output).map_err(|error| external(format!("the file could not be put in place: {error}")))?;
        Ok(size)
    })();
    match done {
        Ok(size) => Ok(EncryptDone { output, size, file_count: plan.file_count, folder_count: plan.folder_count, skip_list: plan.skip_list }),
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            Err(error)
        }
    }
}

pub struct DecryptDone {
    /// what now stands in the folder (made again: what was put back this time)
    pub top_list: Vec<Top>,
    pub suite: &'static Suite,
    pub kdf: &'static Kdf,
    pub file_count: u64,
    pub folder_count: u64,
    pub byte_count: u64,
}

/// an encrypted file opened with a key and what it holds put back into `out_dir`. `kdf_order`: the
/// ways of stretching, in the order they are tried. `only`: put back only these things at the top
/// (what went missing, made again). `progress(done, total)`: bytes of the file read. Refused or
/// stopped, what was put back so far is taken away again
#[allow(clippy::too_many_arguments)]
pub fn decrypt(
    file: &Path,
    key: &[u8],
    kdf_order: &[&'static Kdf],
    out_dir: &Path,
    only: Option<&[Top]>,
    progress: &dyn Fn(u64, u64),
    is_stopped: &dyn Fn() -> bool,
) -> Result<DecryptDone> {
    let input = File::open(file).map_err(|error| external(format!("{} could not be opened: {error}", file.display())))?;
    let len = input.metadata()?.len();
    progress(0, len);
    let mut opened = format::open(BufReader::with_capacity(1 << 20, input), len, key, kdf_order, is_stopped)?;
    let (suite, kdf) = (opened.suite, opened.kdf);
    let mut restorer = Restorer::new(out_dir)?;
    if let Some(only) = only {
        restorer = restorer.only(only);
    }
    let fed = (|| {
        while let Some(piece) = opened.next()? {
            restorer.feed(piece)?;
            if is_stopped() {
                return Err(format::stopped());
            }
            progress(opened.read_len(), len);
        }
        Ok(())
    })();
    if let Err(error) = fed {
        restorer.undo();
        return Err(error);
    }
    let restored = restorer.finish()?;
    progress(len, len);
    Ok(DecryptDone { top_list: restored.top_list, suite, kdf, file_count: restored.file_count, folder_count: restored.folder_count, byte_count: restored.byte_count })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kdf::{KDF_LIST, kdf_of};
    use crate::suite::{SUITE_LIST, suite_of};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fcph-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn order() -> Vec<&'static Kdf> {
        KDF_LIST.iter().collect()
    }

    #[test]
    fn a_folder_goes_into_one_file_and_comes_back() {
        let dir = scratch("work-folder");
        std::fs::create_dir_all(dir.join("in/photos/2026")).unwrap();
        std::fs::write(dir.join("in/photos/a.jpg"), vec![0xffu8; 200_000]).unwrap();
        std::fs::write(dir.join("in/photos/2026/b.txt"), b"hello").unwrap();
        std::fs::write(dir.join("in/report.pdf"), b"%PDF-1.7").unwrap();
        let done = encrypt(&[dir.join("in/photos"), dir.join("in/report.pdf")], b"key", suite_of("aes-256-gcm").unwrap(), kdf_of("argon2id-64m").unwrap(), &dir.join("sealed"), "bin", None, &|_, _| {}, &|| false).unwrap();
        // one file, of a random name that says nothing of what it holds, and nothing else beside it
        let name = done.output.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name.len(), 16 + 4);
        assert!(name.ends_with(".bin") && !name.contains("photos") && !name.contains("report"));
        assert_eq!(std::fs::read_dir(dir.join("sealed")).unwrap().count(), 1);
        assert_eq!(std::fs::metadata(&done.output).unwrap().len(), done.size);
        assert_eq!((done.file_count, done.folder_count), (3, 2));
        // no name and no byte of what it holds is readable in it
        let bytes = std::fs::read(&done.output).unwrap();
        let has = |needle: &[u8]| bytes.windows(needle.len()).any(|one| one == needle);
        assert!(!has(b"photos") && !has(b"report.pdf") && !has(b"%PDF") && !has(b"hello") && !has(&[0xffu8; 8]));
        let back = decrypt(&done.output, b"key", &order(), &dir.join("out"), None, &|_, _| {}, &|| false).unwrap();
        assert_eq!(back.top_list.iter().map(|one| one.path.clone()).collect::<Vec<_>>(), vec![dir.join("out/photos"), dir.join("out/report.pdf")]);
        assert_eq!((back.suite.id, back.kdf.id), ("aes-256-gcm", "argon2id-64m"));
        assert_eq!(std::fs::read(dir.join("out/photos/a.jpg")).unwrap(), vec![0xffu8; 200_000]);
        assert_eq!(std::fs::read(dir.join("out/photos/2026/b.txt")).unwrap(), b"hello");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wrong_key_leaves_nothing_behind() {
        let dir = scratch("work-wrong");
        std::fs::write(dir.join("note.txt"), b"a note").unwrap();
        let done = encrypt(&[dir.join("note.txt")], b"key", suite_of("chacha20-poly1305").unwrap(), kdf_of("pbkdf2-sha512-600k").unwrap(), &dir, "", None, &|_, _| {}, &|| false).unwrap();
        assert!(!done.output.file_name().unwrap().to_string_lossy().contains('.'));
        let error = decrypt(&done.output, b"another key", &order(), &dir.join("out"), None, &|_, _| {}, &|| false).err().unwrap();
        assert_eq!(error, format::not_opened());
        assert!(!dir.join("out").exists() || std::fs::read_dir(dir.join("out")).unwrap().count() == 0);
        // a file that is no encrypted file answers the same
        std::fs::write(dir.join("plain.bin"), vec![0u8; 10_000]).unwrap();
        assert_eq!(decrypt(&dir.join("plain.bin"), b"key", &order(), &dir.join("out"), None, &|_, _| {}, &|| false).err().unwrap(), format::not_opened());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stopped_nothing_is_left_behind() {
        let dir = scratch("work-stop");
        std::fs::write(dir.join("big"), vec![1u8; 3_000_000]).unwrap();
        let stop_at = std::sync::atomic::AtomicU64::new(0);
        let error = encrypt(&[dir.join("big")], b"key", suite_of("aes-256-gcm").unwrap(), kdf_of("pbkdf2-sha512-600k").unwrap(), &dir.join("sealed"), "bin", None, &|done, _| stop_at.store(done, std::sync::atomic::Ordering::Relaxed), &|| {
            stop_at.load(std::sync::atomic::Ordering::Relaxed) > 1_000_000
        })
        .err()
        .unwrap();
        assert_eq!(error, format::stopped());
        assert_eq!(std::fs::read_dir(dir.join("sealed")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// the files of `tests/fixture/`: one of every algorithm and of every way of stretching, encrypted
    /// by the first version. **They open for good**: a change that makes this fail makes the files
    /// people already encrypted unreadable. A new algorithm gets its file (FCPH_FIXTURE_WRITE=1 writes
    /// the ones missing, never one that is there)
    #[test]
    fn what_was_encrypted_once_opens_for_good() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture");
        let dir = scratch("work-fixture");
        std::fs::write(dir.join("fixture.txt"), b"File Cipher: what was encrypted once opens for good.\n").unwrap();
        let pair_list: Vec<(&'static Suite, &'static Kdf)> =
            SUITE_LIST.iter().map(|suite| (suite, kdf_of("argon2id-64m").unwrap())).chain(KDF_LIST.iter().skip(1).map(|kdf| (suite_of("aes-256-gcm").unwrap(), kdf))).collect();
        for (suite, kdf) in pair_list {
            let place = fixture.join(format!("{}.{}.bin", suite.id, kdf.id));
            if !place.exists() {
                assert!(std::env::var_os("FCPH_FIXTURE_WRITE").is_some(), "{} is missing: run once with FCPH_FIXTURE_WRITE=1 and keep the file", place.display());
                let done = encrypt(&[dir.join("fixture.txt")], b"fixture key", suite, kdf, &dir.join("new"), "bin", None, &|_, _| {}, &|| false).unwrap();
                std::fs::create_dir_all(&fixture).unwrap();
                std::fs::copy(&done.output, &place).unwrap();
            }
            let out = dir.join(format!("out-{}-{}", suite.id, kdf.id));
            let back = decrypt(&place, b"fixture key", &order(), &out, None, &|_, _| {}, &|| false).unwrap_or_else(|error| panic!("{}: {}", place.display(), error.message));
            assert_eq!((back.suite.id, back.kdf.id), (suite.id, kdf.id));
            assert_eq!(std::fs::read(out.join("fixture.txt")).unwrap(), b"File Cipher: what was encrypted once opens for good.\n");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
