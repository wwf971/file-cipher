//! The jobs (doc/fcph_impl.md#jobs): every encryption and decryption asked of the app is one, run in
//! the background (two at a time: stretching a key takes memory), its progress read by the page.
//! **Jobs are kept in memory alone**: the app keeps no record of what was encrypted, and a key is held
//! by its job only until the job ran.
//!
//! A job remembers the paths it was made of and the paths it made, nothing of their content. What it
//! made is looked at each time the job is read: moved, renamed or deleted since, it is **gone**, and
//! the job can be **made again** from the same paths, with the key given then (`regenerate`); what
//! it made can be **sent to the Recycle Bin** (`trash`).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once};
use std::time::Instant;

use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::archive::Top;
use crate::error::{CODE_CONFLICT, Result, conflict, not_found};
use crate::kdf::{KDF_LIST, Kdf};
use crate::suite::Suite;
use crate::util::{id_new, time_now};
use crate::work;

const WORKER_COUNT: usize = 2;

pub enum Ask {
    Encrypt { source_list: Vec<PathBuf>, suite: &'static Suite, kdf: &'static Kdf, out_dir: PathBuf, extension: String },
    Decrypt { file: PathBuf, out_dir: PathBuf },
}

/// a thing a job made: its path, whether it is a folder (looked at once, when it was made), and for
/// what was put back its name inside the encrypted file
#[derive(Default, Clone)]
struct Output {
    path: String,
    is_dir: bool,
    inside: String,
}

impl Output {
    /// moved, renamed or deleted since it was made
    fn is_gone(&self) -> bool {
        Path::new(&self.path).symlink_metadata().is_err()
    }
}

/// what a job is made of that went missing: refused before anything is read
pub const MISSING: &str = "What it was made of is no longer there.";

#[derive(Default, Clone)]
struct View {
    /// waiting | running | done | failed | stopped
    state: &'static str,
    output_list: Vec<Output>,
    /// what it was made of that was no longer there at its last run
    missing_list: Vec<String>,
    algorithm: String,
    kdf: String,
    bytes_total: u64,
    bytes_done: u64,
    /// the length of the encrypted file made, or of what was put back
    size: u64,
    file_count: u64,
    folder_count: u64,
    skip_list: Vec<String>,
    problem: String,
    time_start: String,
    time_end: String,
    ms: u64,
}

pub struct Job {
    pub id: String,
    ask: Ask,
    /// what it is made of, and whether each is a folder (looked at once, when it was asked: a list
    /// read many times a second never goes back to the disk)
    source_list: Vec<(PathBuf, bool)>,
    key: Mutex<Option<Zeroizing<Vec<u8>>>>,
    /// made again: the things it made that went missing, to be made (None: everything)
    again: Mutex<Option<Vec<Output>>>,
    is_stopped: AtomicBool,
    view: Mutex<View>,
}

fn name_of(path: &std::path::Path) -> String {
    path.file_name().map(|one| one.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string_lossy().to_string())
}

impl Job {
    pub fn view(&self) -> Value {
        let view = self.view.lock().unwrap().clone();
        let kind = match &self.ask {
            Ask::Encrypt { .. } => "encrypt",
            Ask::Decrypt { .. } => "decrypt",
        };
        // what it made, looked at now (a job going has made nothing yet)
        let is_over = matches!(view.state, "done" | "failed" | "stopped");
        let gone_list: Vec<bool> = view.output_list.iter().map(|one| is_over && one.is_gone()).collect();
        json!({
            "id": self.id,
            "kind": kind,
            "state": view.state,
            "sourceList": self.source_list.iter().map(|(path, is_dir)| json!({ "path": path.to_string_lossy(), "name": name_of(path), "isDir": is_dir })).collect::<Vec<Value>>(),
            "outputList": view.output_list.iter().zip(&gone_list).map(|(one, is_gone)| json!({ "path": one.path, "name": name_of(Path::new(&one.path)), "isDir": one.is_dir, "isGone": is_gone })).collect::<Vec<Value>>(),
            // done, and something it made is no longer where it was made
            "isLost": view.state == "done" && gone_list.iter().any(|one| *one),
            "missingList": view.missing_list,
            "algorithm": view.algorithm,
            "kdf": view.kdf,
            "bytesTotal": view.bytes_total,
            "bytesDone": view.bytes_done,
            "size": view.size,
            "fileCount": view.file_count,
            "folderCount": view.folder_count,
            "skipList": view.skip_list,
            "problem": view.problem,
            "timeStart": view.time_start,
            "timeEnd": view.time_end,
            "ms": view.ms,
        })
    }

    fn is_over(&self) -> bool {
        matches!(self.view.lock().unwrap().state, "done" | "failed" | "stopped")
    }
}

#[derive(Default)]
struct Inner {
    list: Mutex<Vec<Arc<Job>>>,
    queue: Mutex<VecDeque<Arc<Job>>>,
    wake: Condvar,
    /// the way of stretching the last file opened took: tried first for the next (in memory alone)
    kdf_last: Mutex<Option<&'static Kdf>>,
}

pub struct JobStore {
    inner: Arc<Inner>,
    worker_start: Once,
}

impl Default for JobStore {
    fn default() -> Self {
        JobStore { inner: Arc::new(Inner::default()), worker_start: Once::new() }
    }
}

fn run(inner: &Inner, job: &Job) {
    let Some(key) = job.key.lock().unwrap().take() else { return };
    if job.is_stopped.load(Ordering::Relaxed) {
        return;
    }
    {
        let mut view = job.view.lock().unwrap();
        view.state = "running";
        view.time_start = time_now();
    }
    let started = Instant::now();
    let progress = |done: u64, total: u64| {
        let mut view = job.view.lock().unwrap();
        view.bytes_done = done;
        view.bytes_total = total;
    };
    let is_stopped = || job.is_stopped.load(Ordering::Relaxed);
    let again = job.again.lock().unwrap().take();
    // what it is made of, all of it still there: else refused, said which
    let missing_list: Vec<String> = job.source_list.iter().filter(|(path, _)| path.symlink_metadata().is_err()).map(|(path, _)| path.to_string_lossy().to_string()).collect();
    let said: Result<()> = if !missing_list.is_empty() {
        job.view.lock().unwrap().missing_list = missing_list;
        Err(not_found(MISSING))
    } else {
        match &job.ask {
            Ask::Encrypt { source_list, suite, kdf, out_dir, extension } => {
                // made again: under the name it had, when that place is free
                let before = again.as_ref().and_then(|list| list.first()).map(|one| PathBuf::from(&one.path));
                work::encrypt(source_list, &key, suite, kdf, out_dir, extension, before.as_deref(), &progress, &is_stopped).map(|done| {
                    let mut view = job.view.lock().unwrap();
                    view.output_list = vec![Output { path: done.output.to_string_lossy().to_string(), is_dir: false, inside: String::new() }];
                    view.size = done.size;
                    view.file_count = done.file_count;
                    view.folder_count = done.folder_count;
                    view.skip_list = done.skip_list;
                })
            }
            Ask::Decrypt { file, out_dir } => {
                // the way that opened the last file first, then the others as they are listed
                let last = *inner.kdf_last.lock().unwrap();
                let order: Vec<&'static Kdf> = last.into_iter().chain(KDF_LIST.iter().filter(|one| last.is_none_or(|last| last.id != one.id))).collect();
                // made again: only what went missing, each where it was
                let only: Option<Vec<Top>> = again.map(|list| list.iter().map(|one| Top { inside: one.inside.clone(), path: PathBuf::from(&one.path) }).collect());
                let is_part = only.is_some();
                work::decrypt(file, &key, &order, out_dir, only.as_deref(), &progress, &is_stopped).map(|done| {
                    *inner.kdf_last.lock().unwrap() = Some(done.kdf);
                    let mut view = job.view.lock().unwrap();
                    let made: Vec<Output> = done.top_list.iter().map(|one| Output { path: one.path.to_string_lossy().to_string(), is_dir: one.path.is_dir(), inside: one.inside.clone() }).collect();
                    if is_part {
                        // what was there stays as it was; what was made again takes the place of what went missing
                        for one in made {
                            match view.output_list.iter_mut().find(|before| before.inside == one.inside) {
                                Some(before) => *before = one,
                                None => view.output_list.push(one),
                            }
                        }
                    } else {
                        view.output_list = made;
                    }
                    view.algorithm = done.suite.id.to_string();
                    view.kdf = done.kdf.id.to_string();
                    if !is_part {
                        view.size = done.byte_count;
                        view.file_count = done.file_count;
                        view.folder_count = done.folder_count;
                    }
                })
            }
        }
    };
    drop(key);
    let mut view = job.view.lock().unwrap();
    view.time_end = time_now();
    view.ms = started.elapsed().as_millis() as u64;
    match said {
        Ok(()) => view.state = "done",
        Err(error) if error.code == CODE_CONFLICT && job.is_stopped.load(Ordering::Relaxed) => view.state = "stopped",
        Err(error) => {
            view.state = "failed";
            view.problem = error.message;
        }
    }
}

impl JobStore {
    fn worker_ensure(&self) {
        self.worker_start.call_once(|| {
            for _ in 0..WORKER_COUNT {
                let inner = Arc::clone(&self.inner);
                std::thread::spawn(move || {
                    loop {
                        let job = {
                            let mut queue = inner.queue.lock().unwrap();
                            loop {
                                if let Some(job) = queue.pop_front() {
                                    break job;
                                }
                                queue = inner.wake.wait(queue).unwrap();
                            }
                        };
                        run(&inner, &job);
                    }
                });
            }
        });
    }

    /// a job asked: waiting until a worker takes it
    pub fn add(&self, ask: Ask, key: Zeroizing<Vec<u8>>) -> Arc<Job> {
        let mut view = View { state: "waiting", ..View::default() };
        if let Ask::Encrypt { suite, kdf, .. } = &ask {
            view.algorithm = suite.id.to_string();
            view.kdf = kdf.id.to_string();
        }
        let source_list: Vec<(PathBuf, bool)> = match &ask {
            Ask::Encrypt { source_list, .. } => source_list.iter().map(|one| (one.clone(), one.is_dir())).collect(),
            Ask::Decrypt { file, .. } => vec![(file.clone(), false)],
        };
        let job = Arc::new(Job { id: id_new(12), ask, source_list, key: Mutex::new(Some(key)), again: Mutex::new(None), is_stopped: AtomicBool::new(false), view: Mutex::new(view) });
        self.inner.list.lock().unwrap().push(Arc::clone(&job));
        self.inner.queue.lock().unwrap().push_back(Arc::clone(&job));
        self.worker_ensure();
        self.inner.wake.notify_one();
        job
    }

    pub fn list(&self) -> Vec<Value> {
        self.inner.list.lock().unwrap().iter().map(|one| one.view()).collect()
    }

    fn stop_one(&self, job: &Job) {
        job.is_stopped.store(true, Ordering::Relaxed);
        // one still waiting never runs: its key is dropped now
        self.inner.queue.lock().unwrap().retain(|one| one.id != job.id);
        let mut view = job.view.lock().unwrap();
        if view.state == "waiting" {
            job.key.lock().unwrap().take();
            view.state = "stopped";
            view.time_end = time_now();
        }
    }

    pub fn stop(&self, id_list: &[String]) -> Result<()> {
        let list = self.inner.list.lock().unwrap().clone();
        for id in id_list {
            let job = list.iter().find(|one| &one.id == id).ok_or_else(|| not_found(format!("there is no job {id}")))?;
            self.stop_one(job);
        }
        Ok(())
    }

    /// jobs taken off the list (one still going is stopped first). Nothing of what they made is touched
    pub fn remove(&self, id_list: &[String]) -> usize {
        let mut list = self.inner.list.lock().unwrap();
        let gone: Vec<Arc<Job>> = list.iter().filter(|one| id_list.contains(&one.id)).cloned().collect();
        list.retain(|one| !id_list.contains(&one.id));
        drop(list);
        for job in &gone {
            self.stop_one(job);
        }
        gone.len()
    }

    /// the jobs that are over taken off the list: of one kind (encrypt | decrypt), or of both ('')
    pub fn clear(&self, kind: &str) -> usize {
        let id_list: Vec<String> = self
            .inner
            .list
            .lock()
            .unwrap()
            .iter()
            .filter(|one| one.is_over() && (kind.is_empty() || matches!((&one.ask, kind), (Ask::Encrypt { .. }, "encrypt") | (Ask::Decrypt { .. }, "decrypt"))))
            .map(|one| one.id.clone())
            .collect();
        self.remove(&id_list)
    }

    /// jobs made again from the paths they were made of, with this key: a job done whose things went
    /// missing (only those are made, each where it was), or one that failed or was stopped. Answers how
    /// many; none of them: refused, said
    pub fn regenerate(&self, id_list: &[String], key: &Zeroizing<Vec<u8>>) -> Result<usize> {
        let list = self.inner.list.lock().unwrap().clone();
        let mut count = 0;
        for id in id_list {
            let job = list.iter().find(|one| &one.id == id).ok_or_else(|| not_found(format!("there is no job {id}")))?;
            let mut view = job.view.lock().unwrap();
            let gone: Vec<Output> = view.output_list.iter().filter(|one| one.is_gone()).cloned().collect();
            let is_due = matches!(view.state, "failed" | "stopped") || (view.state == "done" && !gone.is_empty());
            if !is_due {
                continue;
            }
            // what it made before, what of it went missing; nothing made before: everything
            *job.again.lock().unwrap() = if view.output_list.is_empty() { None } else { Some(gone) };
            *job.key.lock().unwrap() = Some(key.clone());
            job.is_stopped.store(false, Ordering::Relaxed);
            view.state = "waiting";
            view.problem.clear();
            view.missing_list.clear();
            view.bytes_done = 0;
            view.bytes_total = 0;
            view.time_start.clear();
            view.time_end.clear();
            view.ms = 0;
            drop(view);
            self.inner.queue.lock().unwrap().push_back(Arc::clone(job));
            count += 1;
        }
        if count == 0 {
            return Err(conflict("Nothing selected needs making again: what it made is where it was made."));
        }
        self.worker_ensure();
        self.inner.wake.notify_all();
        Ok(count)
    }

    /// what jobs done made, still where it was made, taken away: into the Recycle Bin on Windows,
    /// deleted elsewhere (`common_system::file_trash`). The jobs stay, what they made gone (made again
    /// at will). Answers how many were taken, whether to the Recycle Bin, and what could not be
    pub fn trash(&self, id_list: &[String]) -> Result<Value> {
        let list = self.inner.list.lock().unwrap().clone();
        let (mut count, mut is_recycled, mut problem_list) = (0, false, Vec::new());
        for id in id_list {
            let job = list.iter().find(|one| &one.id == id).ok_or_else(|| not_found(format!("there is no job {id}")))?;
            let output_list = {
                let view = job.view.lock().unwrap();
                if view.state != "done" {
                    continue;
                }
                view.output_list.clone()
            };
            for one in output_list.iter().filter(|one| !one.is_gone()) {
                match common_system::file_trash(Path::new(&one.path)) {
                    Ok(is_bin) => {
                        count += 1;
                        is_recycled |= is_bin;
                    }
                    Err(error) => problem_list.push(error.message),
                }
            }
        }
        if count == 0 && problem_list.is_empty() {
            return Err(conflict("Nothing selected is on the disk any more."));
        }
        Ok(json!({ "trashCount": count, "isRecycled": is_recycled, "problemList": problem_list }))
    }

    /// whether anything is still waiting or going (asked before the app ends)
    pub fn is_busy(&self) -> bool {
        self.inner.list.lock().unwrap().iter().any(|one| !one.is_over())
    }
}
