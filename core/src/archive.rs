//! What is inside an encrypted file (doc/fcph_impl.md#what-is-inside): the files and folders that were
//! encrypted, one after another, with their names, their places under each other and their times.
//! All of it is encrypted: a folder of a thousand files and one file are both one encrypted file, and
//! nothing outside says which (doc/fcph_core.md#what-an-encrypted-file-never-tells).
//!
//! ```text
//! entry := kind (1: a file, 2: a folder) │ length of its path (2) │ its path │ its time (8, ms) │ its size (8) │ its bytes
//! what is inside := entry … entry │ 0
//! ```
//!
//! A path is relative, its parts joined by `/`, beginning with the name of what was encrypted
//! (`report.pdf`; `photos`, `photos/2026/a.jpg`). Numbers are little-endian.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::{Result, external, invalid};

const KIND_END: u8 = 0;
const KIND_FILE: u8 = 1;
const KIND_FOLDER: u8 = 2;
/// kind, length of the path, time, size
const ENTRY_FIXED: u64 = 1 + 2 + 8 + 8;

pub struct Entry {
    /// its path inside, parts joined by `/`
    pub path: String,
    pub source: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub mtime_ms: i64,
}

/// what will be encrypted, read before anything is written: its length is known to the byte
pub struct Plan {
    pub entry_list: Vec<Entry>,
    pub payload_len: u64,
    pub file_count: u64,
    pub folder_count: u64,
    /// what was left out, said: links (never followed)
    pub skip_list: Vec<String>,
}

fn ms_of(time: std::io::Result<SystemTime>) -> i64 {
    match time.ok().map(|one| one.duration_since(UNIX_EPOCH)) {
        Some(Ok(span)) => span.as_millis() as i64,
        Some(Err(before)) => -(before.duration().as_millis() as i64),
        None => 0,
    }
}

/// a name not taken yet: `name`, else `name (2)`, `name (3)` … (before the extension of a file)
fn name_free(name: &str, is_dir: bool, is_taken: &dyn Fn(&str) -> bool) -> String {
    if !is_taken(name) {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(at) if !is_dir && at > 0 => (&name[..at], &name[at..]),
        _ => (name, ""),
    };
    (2..).map(|count| format!("{stem} ({count}){ext}")).find(|one| !is_taken(one)).unwrap()
}

fn plan_add(plan: &mut Plan, source: &Path, path: String) -> Result<()> {
    let meta = std::fs::symlink_metadata(source).map_err(|error| external(format!("{} could not be read: {error}", source.display())))?;
    if meta.file_type().is_symlink() {
        plan.skip_list.push(source.to_string_lossy().to_string());
        return Ok(());
    }
    if path.len() > u16::MAX as usize {
        return Err(invalid(format!("{} lies too deep: its path is longer than {} bytes", source.display(), u16::MAX)));
    }
    plan.payload_len += ENTRY_FIXED + path.len() as u64;
    if meta.is_dir() {
        plan.folder_count += 1;
        plan.entry_list.push(Entry { path: path.clone(), source: source.to_path_buf(), is_dir: true, size: 0, mtime_ms: ms_of(meta.modified()) });
        let mut child_list: Vec<PathBuf> = std::fs::read_dir(source)
            .map_err(|error| external(format!("{} could not be listed: {error}", source.display())))?
            .filter_map(|one| one.ok().map(|one| one.path()))
            .collect();
        child_list.sort();
        for child in child_list {
            let Some(name) = child.file_name().map(|one| one.to_string_lossy().to_string()) else { continue };
            plan_add(plan, &child, format!("{path}/{name}"))?;
        }
    } else if meta.is_file() {
        plan.file_count += 1;
        plan.payload_len += meta.len();
        plan.entry_list.push(Entry { path, source: source.to_path_buf(), is_dir: false, size: meta.len(), mtime_ms: ms_of(meta.modified()) });
    } else {
        // a device, a socket: nothing a file holds
        plan.skip_list.push(source.to_string_lossy().to_string());
    }
    Ok(())
}

/// what the files and folders named hold, listed: each stands at the top of what is inside under its
/// own name (two of one name: the second as `name (2)`)
pub fn plan(source_list: &[PathBuf]) -> Result<Plan> {
    let mut plan = Plan { entry_list: Vec::new(), payload_len: 1, file_count: 0, folder_count: 0, skip_list: Vec::new() };
    let mut top_list: Vec<String> = Vec::new();
    for source in source_list {
        let name = source.file_name().map(|one| one.to_string_lossy().to_string()).ok_or_else(|| invalid(format!("{} has no name: a whole drive is not encrypted, the folders in it are", source.display())))?;
        let is_dir = source.is_dir();
        let top = name_free(&name, is_dir, &|one| top_list.iter().any(|taken| taken == one));
        top_list.push(top.clone());
        plan_add(&mut plan, source, top)?;
    }
    if plan.entry_list.is_empty() {
        return Err(invalid("There is nothing to encrypt: links are not followed."));
    }
    Ok(plan)
}

/// what was planned written out, a piece at a time. `sink`: where it goes (the encrypted file);
/// `is_stopped`: asked between pieces
pub fn write(plan: &Plan, sink: &mut dyn FnMut(&[u8]) -> Result<()>, is_stopped: &dyn Fn() -> bool) -> Result<()> {
    let mut piece = vec![0u8; 64 * 1024];
    for entry in &plan.entry_list {
        let mut head = Vec::with_capacity(ENTRY_FIXED as usize + entry.path.len());
        head.push(if entry.is_dir { KIND_FOLDER } else { KIND_FILE });
        head.extend_from_slice(&(entry.path.len() as u16).to_le_bytes());
        head.extend_from_slice(entry.path.as_bytes());
        head.extend_from_slice(&entry.mtime_ms.to_le_bytes());
        head.extend_from_slice(&entry.size.to_le_bytes());
        sink(&head)?;
        if entry.is_dir {
            continue;
        }
        let mut file = File::open(&entry.source).map_err(|error| external(format!("{} could not be opened: {error}", entry.source.display())))?;
        let mut left = entry.size;
        while left > 0 {
            if is_stopped() {
                return Err(crate::format::stopped());
            }
            let want = left.min(piece.len() as u64) as usize;
            let got = file.read(&mut piece[..want]).map_err(|error| external(format!("{} could not be read: {error}", entry.source.display())))?;
            if got == 0 {
                return Err(external(format!("{} became shorter while it was encrypted", entry.source.display())));
            }
            sink(&piece[..got])?;
            left -= got as u64;
        }
    }
    sink(&[KIND_END])
}

/// one part of a path as it may be written on this system; `None`: a part that may never be (it would
/// leave the folder things are restored into)
fn part_safe(part: &str) -> Option<String> {
    if part.is_empty() || part == "." || part == ".." || part.contains(['/', '\0']) {
        return None;
    }
    if cfg!(windows) {
        // what Windows refuses in a name is replaced; a name of a device is not taken
        let mut out: String = part.chars().map(|one| if matches!(one, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\\') || (one as u32) < 32 { '_' } else { one }).collect();
        while out.ends_with(['.', ' ']) {
            out.pop();
            out.push('_');
        }
        let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
        let is_device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
        if is_device {
            out.insert(0, '_');
        }
        return Some(out);
    }
    Some(part.to_string())
}

enum State {
    /// the head of an entry awaited
    Head,
    /// the bytes of a file going into it
    Body { file: File, path: PathBuf, left: u64, mtime_ms: i64 },
    /// the bytes of a file not put back (under a top not wanted): read past
    Skip { left: u64 },
    End,
}

/// a thing at the top of what was put back: its name inside the encrypted file, and where it stands now
#[derive(Debug, Clone, PartialEq)]
pub struct Top {
    pub inside: String,
    pub path: PathBuf,
}

/// what was restored
pub struct Restored {
    /// what now stands in the folder: the things that were encrypted, under their names (or `name (2)`
    /// where the name was taken)
    pub top_list: Vec<Top>,
    pub file_count: u64,
    pub folder_count: u64,
    pub byte_count: u64,
}

/// what is inside an encrypted file put back into a folder, fed a piece at a time. **Nothing already
/// there is ever written over**: a name taken at the top is given a number, and under a new top
/// nothing was there before.
pub struct Restorer {
    dest: PathBuf,
    state: State,
    pending: Vec<u8>,
    /// the name inside of each thing at the top, and where it goes (None: it is not put back)
    top_by_name: HashMap<String, Option<PathBuf>>,
    top_list: Vec<Top>,
    /// put back only these things at the top (their names inside, and where each was before): the
    /// ones that went missing, made again. None: everything
    wanted: Option<HashMap<String, PathBuf>>,
    /// the folders made and their times, set when everything is in them
    folder_time_list: Vec<(PathBuf, i64)>,
    file_count: u64,
    folder_count: u64,
    byte_count: u64,
}

fn time_set(file: &File, mtime_ms: i64) {
    if mtime_ms > 0 {
        let _ = file.set_modified(UNIX_EPOCH + Duration::from_millis(mtime_ms as u64));
    }
}

impl Restorer {
    pub fn new(dest: &Path) -> Result<Restorer> {
        std::fs::create_dir_all(dest).map_err(|error| external(format!("the folder {} could not be made: {error}", dest.display())))?;
        Ok(Restorer {
            dest: dest.to_path_buf(),
            state: State::Head,
            pending: Vec::new(),
            top_by_name: HashMap::new(),
            top_list: Vec::new(),
            wanted: None,
            folder_time_list: Vec::new(),
            file_count: 0,
            folder_count: 0,
            byte_count: 0,
        })
    }

    /// only the things at the top named are put back (by their names inside), each where it was
    /// before when that place is free, else under a number beside it; what else the file holds is read
    /// past. What a row that went missing is made again with
    pub fn only(mut self, wanted: &[Top]) -> Restorer {
        self.wanted = Some(wanted.iter().map(|one| (one.inside.clone(), one.path.clone())).collect());
        self
    }

    /// where a path inside goes in the folder; None: it is not put back
    fn place_of(&mut self, path: &str, is_dir: bool) -> Result<Option<PathBuf>> {
        let bad = || external("The file holds a path that may not be written: it was not made by this program.");
        let mut part_list = path.split('/');
        let top = part_safe(part_list.next().unwrap_or("")).ok_or_else(bad)?;
        let is_top = !path.contains('/');
        let top_place = match self.top_by_name.get(&top) {
            Some(place) => place.clone(),
            None => {
                let is_folder_name = is_top && is_dir || !is_top;
                let place = match &self.wanted {
                    // everything: under its own name in the folder, or a number where it is taken
                    None => {
                        let dest = &self.dest;
                        Some(dest.join(name_free(&top, is_folder_name, &|one| dest.join(one).symlink_metadata().is_ok())))
                    }
                    // a thing made again: where it was, else a number beside it
                    Some(wanted) => wanted.get(&top).map(|before| {
                        if before.symlink_metadata().is_err() {
                            return before.clone();
                        }
                        let folder = before.parent().map(Path::to_path_buf).unwrap_or_else(|| self.dest.clone());
                        folder.join(name_free(&top, is_folder_name, &|one| folder.join(one).symlink_metadata().is_ok()))
                    }),
                };
                self.top_by_name.insert(top.clone(), place.clone());
                if let Some(place) = &place {
                    self.top_list.push(Top { inside: top.clone(), path: place.clone() });
                }
                place
            }
        };
        let Some(mut place) = top_place else {
            // read past, every part still checked
            for part in part_list {
                part_safe(part).ok_or_else(bad)?;
            }
            return Ok(None);
        };
        for part in part_list {
            place.push(part_safe(part).ok_or_else(bad)?);
        }
        Ok(Some(place))
    }

    fn entry_begin(&mut self, kind: u8, path: &str, mtime_ms: i64, size: u64) -> Result<()> {
        let Some(place) = self.place_of(path, kind == KIND_FOLDER)? else {
            if kind == KIND_FILE && size > 0 {
                self.state = State::Skip { left: size };
            }
            return Ok(());
        };
        if kind == KIND_FOLDER {
            std::fs::create_dir_all(&place).map_err(|error| external(format!("the folder {} could not be made: {error}", place.display())))?;
            self.folder_count += 1;
            self.folder_time_list.push((place, mtime_ms));
            return Ok(());
        }
        if let Some(parent) = place.parent() {
            std::fs::create_dir_all(parent).map_err(|error| external(format!("the folder {} could not be made: {error}", parent.display())))?;
        }
        let file = File::options().write(true).create_new(true).open(&place).map_err(|error| external(format!("{} could not be written: {error}", place.display())))?;
        self.file_count += 1;
        if size == 0 {
            time_set(&file, mtime_ms);
        } else {
            self.state = State::Body { file, path: place, left: size, mtime_ms };
        }
        Ok(())
    }

    pub fn feed(&mut self, mut data: &[u8]) -> Result<()> {
        while !data.is_empty() {
            match &mut self.state {
                State::End => return Err(external("The file holds more than it says: it was not made by this program.")),
                State::Skip { left } => {
                    let take = (*left).min(data.len() as u64) as usize;
                    data = &data[take..];
                    *left -= take as u64;
                    if *left == 0 {
                        self.state = State::Head;
                    }
                }
                State::Body { file, path, left, mtime_ms } => {
                    let take = (*left).min(data.len() as u64) as usize;
                    file.write_all(&data[..take]).map_err(|error| external(format!("{} could not be written: {error}", path.display())))?;
                    data = &data[take..];
                    *left -= take as u64;
                    self.byte_count += take as u64;
                    if *left == 0 {
                        time_set(file, *mtime_ms);
                        self.state = State::Head;
                    }
                }
                State::Head => {
                    // the head of an entry may come in pieces: gathered until it is whole
                    let need = match self.pending.len() {
                        0 => 1,
                        _ if self.pending[0] == KIND_END => 1,
                        1 | 2 => 3,
                        _ => 3 + u16::from_le_bytes([self.pending[1], self.pending[2]]) as usize + 16,
                    };
                    let take = (need - self.pending.len()).min(data.len());
                    self.pending.extend_from_slice(&data[..take]);
                    data = &data[take..];
                    if self.pending.len() < need || (need == 1 && self.pending[0] != KIND_END) || need == 3 {
                        continue;
                    }
                    let head = std::mem::take(&mut self.pending);
                    match head[0] {
                        KIND_END => self.state = State::End,
                        kind @ (KIND_FILE | KIND_FOLDER) => {
                            let path_end = head.len() - 16;
                            let path = std::str::from_utf8(&head[3..path_end]).map_err(|_| external("The file holds a name that is no text: it was not made by this program."))?.to_string();
                            let mtime_ms = i64::from_le_bytes(head[path_end..path_end + 8].try_into().unwrap());
                            let size = u64::from_le_bytes(head[path_end + 8..].try_into().unwrap());
                            self.entry_begin(kind, &path, mtime_ms, size)?;
                        }
                        other => return Err(external(format!("The file holds something of a kind this version does not know ({other})."))),
                    }
                }
            }
        }
        Ok(())
    }

    /// everything was fed: the folders given their times; what stands in the folder answered
    pub fn finish(self) -> Result<Restored> {
        if !matches!(self.state, State::End) {
            return Err(external("The file ends before what it holds does."));
        }
        // the deepest first: a folder's time changes when something is put into it
        for (folder, mtime_ms) in self.folder_time_list.iter().rev() {
            if let Ok(file) = File::open(folder) {
                time_set(&file, *mtime_ms);
            }
        }
        Ok(Restored { top_list: self.top_list, file_count: self.file_count, folder_count: self.folder_count, byte_count: self.byte_count })
    }

    /// a restoring given up: what it made is taken away again (only what it made: every top is new)
    pub fn undo(self) {
        drop(self.state);
        for top in &self.top_list {
            let _ = if top.path.is_dir() { std::fs::remove_dir_all(&top.path) } else { std::fs::remove_file(&top.path) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fcph-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tree_make(dir: &Path) {
        std::fs::create_dir_all(dir.join("photos/2026/empty")).unwrap();
        std::fs::write(dir.join("photos/a.jpg"), vec![1u8; 70_000]).unwrap();
        std::fs::write(dir.join("photos/2026/b.txt"), b"hello").unwrap();
        std::fs::write(dir.join("photos/2026/zero"), b"").unwrap();
        std::fs::write(dir.join("report.pdf"), b"%PDF-1.7 report").unwrap();
    }

    fn bytes_of(plan: &Plan) -> Vec<u8> {
        let mut out = Vec::new();
        write(plan, &mut |piece| { out.extend_from_slice(piece); Ok(()) }, &|| false).unwrap();
        out
    }

    #[test]
    fn a_folder_and_a_file_come_back_as_they_were() {
        let dir = scratch("archive-back");
        tree_make(&dir);
        let plan = plan(&[dir.join("photos"), dir.join("report.pdf")]).unwrap();
        assert_eq!((plan.file_count, plan.folder_count), (4, 3));
        let bytes = bytes_of(&plan);
        assert_eq!(bytes.len() as u64, plan.payload_len);
        // fed in pieces of every small length: a head cut anywhere is put together
        for piece_len in [1usize, 2, 3, 7, 19, 1000, bytes.len()] {
            let dest = dir.join(format!("out-{piece_len}"));
            let mut restorer = Restorer::new(&dest).unwrap();
            for piece in bytes.chunks(piece_len) {
                restorer.feed(piece).unwrap();
            }
            let restored = restorer.finish().unwrap();
            assert_eq!(restored.top_list.iter().map(|one| one.path.clone()).collect::<Vec<_>>(), vec![dest.join("photos"), dest.join("report.pdf")]);
            assert_eq!((restored.file_count, restored.folder_count, restored.byte_count), (4, 3, 70_000 + 5 + 15));
            assert_eq!(std::fs::read(dest.join("photos/a.jpg")).unwrap(), vec![1u8; 70_000]);
            assert_eq!(std::fs::read(dest.join("photos/2026/b.txt")).unwrap(), b"hello");
            assert_eq!(std::fs::read(dest.join("photos/2026/zero")).unwrap(), b"");
            assert!(dest.join("photos/2026/empty").is_dir());
            let (was, is) = (std::fs::metadata(dir.join("report.pdf")).unwrap().modified().unwrap(), std::fs::metadata(dest.join("report.pdf")).unwrap().modified().unwrap());
            assert!(was.duration_since(is).unwrap_or_else(|error| error.duration()) < Duration::from_millis(2), "the time of a file is kept");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_there_is_written_over() {
        let dir = scratch("archive-over");
        tree_make(&dir);
        let bytes = bytes_of(&plan(&[dir.join("photos"), dir.join("report.pdf")]).unwrap());
        // restored where they came from: beside the originals
        let mut restorer = Restorer::new(&dir).unwrap();
        restorer.feed(&bytes).unwrap();
        let restored = restorer.finish().unwrap();
        assert_eq!(restored.top_list.iter().map(|one| one.path.clone()).collect::<Vec<_>>(), vec![dir.join("photos (2)"), dir.join("report (2).pdf")]);
        assert_eq!(std::fs::read(dir.join("photos (2)/2026/b.txt")).unwrap(), b"hello");
        assert_eq!(std::fs::read(dir.join("report.pdf")).unwrap(), b"%PDF-1.7 report");
        // given up half way: what it made is taken away, the rest stays
        let mut restorer = Restorer::new(&dir).unwrap();
        restorer.feed(&bytes[..bytes.len() / 2]).unwrap();
        assert!(dir.join("photos (3)").exists());
        restorer.undo();
        assert!(!dir.join("photos (3)").exists());
        assert!(dir.join("photos (2)").exists() && dir.join("photos").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// a row whose things went missing (moved, renamed, deleted): only those are put back, where they
    /// were; what is still there is neither touched nor put back twice
    #[test]
    fn only_what_went_missing_is_put_back() {
        let dir = scratch("archive-only");
        tree_make(&dir);
        let bytes = bytes_of(&plan(&[dir.join("photos"), dir.join("report.pdf")]).unwrap());
        let dest = dir.join("out");
        let mut restorer = Restorer::new(&dest).unwrap();
        restorer.feed(&bytes).unwrap();
        let first = restorer.finish().unwrap().top_list;
        // photos moved away; report.pdf changed by hand where it is
        std::fs::rename(dest.join("photos"), dir.join("moved")).unwrap();
        std::fs::write(dest.join("report.pdf"), b"changed by hand").unwrap();
        let gone: Vec<Top> = first.iter().filter(|one| one.path.symlink_metadata().is_err()).cloned().collect();
        assert_eq!(gone.iter().map(|one| one.inside.as_str()).collect::<Vec<_>>(), vec!["photos"]);
        let mut restorer = Restorer::new(&dest).unwrap().only(&gone);
        for piece in bytes.chunks(7) {
            restorer.feed(piece).unwrap();
        }
        let again = restorer.finish().unwrap();
        assert_eq!(again.top_list, vec![Top { inside: "photos".into(), path: dest.join("photos") }]);
        assert_eq!(std::fs::read(dest.join("photos/2026/b.txt")).unwrap(), b"hello");
        assert_eq!(std::fs::read(dest.join("report.pdf")).unwrap(), b"changed by hand");
        assert!(!dest.join("report (2).pdf").exists());
        // its place taken meanwhile: beside it, under a number
        std::fs::rename(dest.join("photos"), dir.join("moved again")).unwrap();
        std::fs::write(dest.join("photos"), b"another thing").unwrap();
        let mut restorer = Restorer::new(&dest).unwrap().only(&gone);
        restorer.feed(&bytes).unwrap();
        assert_eq!(restorer.finish().unwrap().top_list[0].path, dest.join("photos (2)"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_things_of_one_name_both_fit() {
        let dir = scratch("archive-same");
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        std::fs::write(dir.join("a/note.txt"), b"one").unwrap();
        std::fs::write(dir.join("b/note.txt"), b"two").unwrap();
        let plan = plan(&[dir.join("a/note.txt"), dir.join("b/note.txt")]).unwrap();
        assert_eq!(plan.entry_list.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), vec!["note.txt", "note (2).txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_leaving_the_folder_is_refused() {
        let dir = scratch("archive-leave");
        for path in ["../evil", "a/../../evil", "/etc/evil", "a//b", "a/./b"] {
            let mut bytes = vec![KIND_FILE];
            bytes.extend_from_slice(&(path.len() as u16).to_le_bytes());
            bytes.extend_from_slice(path.as_bytes());
            bytes.extend_from_slice(&0i64.to_le_bytes());
            bytes.extend_from_slice(&0u64.to_le_bytes());
            bytes.push(KIND_END);
            let mut restorer = Restorer::new(&dir.join("in")).unwrap();
            assert!(restorer.feed(&bytes).is_err(), "{path} was written");
            restorer.undo();
        }
        assert!(!dir.join("evil").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_ends_early_or_goes_on_is_refused() {
        let dir = scratch("archive-end");
        tree_make(&dir);
        let bytes = bytes_of(&plan(&[dir.join("report.pdf")]).unwrap());
        let mut restorer = Restorer::new(&dir.join("early")).unwrap();
        restorer.feed(&bytes[..bytes.len() - 1]).unwrap();
        assert!(restorer.finish().is_err());
        let mut restorer = Restorer::new(&dir.join("more")).unwrap();
        restorer.feed(&bytes).unwrap();
        assert!(restorer.feed(&[1]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_left_out_and_said() {
        let dir = scratch("archive-link");
        tree_make(&dir);
        std::os::unix::fs::symlink(dir.join("report.pdf"), dir.join("photos/link.pdf")).unwrap();
        let plan = plan(&[dir.join("photos")]).unwrap();
        assert_eq!(plan.skip_list.len(), 1);
        assert!(plan.entry_list.iter().all(|one| !one.path.ends_with("link.pdf")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
