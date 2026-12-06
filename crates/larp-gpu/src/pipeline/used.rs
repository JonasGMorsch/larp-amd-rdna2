//! The graphics pipelines draws have asked for, across runs, made and kept
//! at the start (`LARP_KEEP_USED=1`; off unless asked for).
//!
//! A graphics pipeline made at the menu with nothing asking for it is
//! released, its blob on disk (`super::make`, [`super::make::Pending`]'s
//! making), and the first draw with it makes it again on the thread that
//! asks. Loaded from a blob that is milliseconds for one; a place seen for
//! the first time in a run draws with hundreds in a frame, one after the
//! other on that thread, and a blob the host refuses is compiled there.
//!
//! So the key of every graphics pipeline a draw asks for is written to
//! `used-pipelines.txt`, a line each, as it is first asked in a run: also
//! one an earlier run wrote, so the file's order is that of last use. At
//! the next start the workers make the most recently used of them at the
//! menu, with the others, and they are kept.
//!
//! Kept pipelines stay in the PC's and the driver's memory for the run,
//! so the list has a limit: the `LARP_KEEP_USED_MAX` most recently used
//! (4096 unless set), the others forgotten when a start reads the file and
//! writes it again without them.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const FILE: &str = "used-pipelines.txt";
/// The keys kept without `LARP_KEEP_USED_MAX`.
const MAX: usize = 4096;

/// `LARP_KEEP_USED=1`: off unless asked for.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_KEEP_USED").is_ok_and(|v| v.trim() == "1"))
}

/// `LARP_KEEP_USED_MAX`: how many keys are kept ([`MAX`] unless it is a
/// number above 0).
fn max() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("LARP_KEEP_USED_MAX").ok().and_then(|v| v.trim().parse().ok()).filter(|n| *n > 0).unwrap_or(MAX)
    })
}

/// The `max` most recently used keys of the file's text, the most recent
/// last: its whole lines of a key's form (a line cut short by a run that
/// ended while writing is left out), each key at its last line.
fn recent(text: &str, max: usize) -> Vec<&str> {
    let mut seen = HashSet::new();
    let mut keys: Vec<&str> = text
        .lines()
        .rev()
        .filter(|l| l.len() == 32 && l.bytes().all(|b| b.is_ascii_hexdigit()))
        .filter(|l| seen.insert(*l))
        .take(max)
        .collect();
    keys.reverse();
    keys
}

/// What a run knows of the list.
struct Used {
    /// The keys earlier runs left, as this start kept them.
    earlier: HashSet<String>,
    /// Those this run has written.
    noted: HashSet<String>,
    /// The file, to append to.
    file: Option<std::fs::File>,
}

impl Used {
    /// Reads the list in `dir`, keeps its `max` most recent keys and, when
    /// the file held more lines than those, writes it again with them alone.
    fn open(dir: &Path, max: usize) -> Used {
        let path = dir.join(FILE);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let kept = recent(&text, max);
        if text.lines().count() > kept.len() {
            let whole: String = kept.iter().map(|k| format!("{k}\n")).collect();
            let tmp = dir.join(format!("{FILE}.tmp"));
            if std::fs::write(&tmp, whole).and_then(|()| std::fs::rename(&tmp, &path)).is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
        }
        let earlier = kept.into_iter().map(str::to_owned).collect();
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok();
        Used { earlier, noted: HashSet::new(), file }
    }

    /// A draw asked for `key`: written once a run, at the file's end.
    fn note(&mut self, key: &str) {
        if !self.noted.insert(key.to_owned()) {
            return;
        }
        if let Some(file) = self.file.as_mut() {
            let _ = file.write_all(format!("{key}\n").as_bytes());
        }
    }
}

/// The list, once the blobs' folder is known ([`with`]).
static USED: Mutex<Option<Used>> = Mutex::new(None);

/// `f` with the list, read at the first call that finds the blobs' folder;
/// `None` while there is none.
fn with<T>(dir: impl FnOnce() -> Option<PathBuf>, f: impl FnOnce(&mut Used) -> T) -> Option<T> {
    let mut used = USED.lock().unwrap_or_else(|e| e.into_inner());
    if used.is_none() {
        let dir = dir()?;
        let read = Used::open(&dir, max());
        tracing::info!(
            keys = read.earlier.len(),
            at_most = max(),
            folder = %dir.display(),
            "pipelines: the graphics pipelines draws of earlier runs asked for are made at the start and kept (LARP_KEEP_USED, LARP_KEEP_USED_MAX)"
        );
        *used = Some(read);
    }
    used.as_mut().map(f)
}

/// Whether a draw of an earlier run asked for the pipeline with `key`: it
/// is made at the start and kept.
pub(crate) fn wanted(key: &str) -> bool {
    on() && with(super::blobs::scoped, |used| used.earlier.contains(key)).unwrap_or(false)
}

/// A draw asked for the graphics pipeline with `key` for the first time in
/// this run.
pub(crate) fn note(key: &str) {
    if on() {
        with(super::blobs::scoped, |used| used.note(key));
    }
}
