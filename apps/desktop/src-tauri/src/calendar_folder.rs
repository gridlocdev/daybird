//! The calendar folder the app has open (PRD §3.4, §3.7, §14), and the page's file calls on it. Paths are relative to
//! the folder with `/` between parts; one that would leave it is refused. Versions are the SHA-256 of the bytes. A
//! save holds the file's lock file while it checks the version and writes, as the NAS server and the CLI do
//! (`packages/node-files`), so none of them writes over another.

use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant, UNIX_EPOCH};

use crate::files::{is_temp_file, read_json, real_file, sync_folder, version_of, write_atomic, write_json};
use crate::lock;

/// A lock file older than this was left by a process that died.
const STALE_LOCK: Duration = Duration::from_secs(10);
/// How long a save waits for another's lock before giving up.
const LOCK_WAIT: Duration = Duration::from_secs(12);
/// The waits between looks at a lock: the first, then twice as long each time up to the longest.
const LOCK_POLL: (Duration, Duration) = (Duration::from_millis(5), Duration::from_millis(100));

/// A refused call. `code` is one the page acts on (`changed`, `deleted` and `exists` are conflicts, `not-found`,
/// `outside`, `busy`), or `failed`, which the page shows with its message.
#[derive(Debug)]
pub struct FolderError {
    pub code: &'static str,
    pub message: String,
}

impl FolderError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }

    pub fn reply(&self) -> Value {
        json!({ "ok": false, "code": self.code, "message": self.message })
    }
}

impl From<io::Error> for FolderError {
    fn from(e: io::Error) -> Self {
        Self::new("failed", e.to_string())
    }
}

type Result<T> = std::result::Result<T, FolderError>;

/// The last part of a folder path, for messages.
fn base(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

fn gone(path: &str) -> FolderError {
    FolderError::new("not-found", format!("“{}” isn’t in the folder any more.", base(path)))
}

/// What a save expects to find.
#[derive(Debug, Default, PartialEq)]
pub struct WriteOptions {
    /// The version last read or written: another on disk is `changed`, none is `deleted`.
    pub expected: Option<String>,
    /// The file must not exist yet.
    pub create: bool,
}

impl WriteOptions {
    pub fn from_page(options: &Value) -> Self {
        Self { expected: options["expected"].as_str().map(Into::into), create: options["create"] == true }
    }
}

pub struct CalendarFolder {
    root: PathBuf,
}

impl CalendarFolder {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn resolve(&self, relative: &str) -> Result<PathBuf> {
        let parts = || relative.split('/').filter(|p| !p.is_empty());
        let bad = |p: &str| p == "." || p == ".." || (cfg!(windows) && p.contains(':'));
        if relative.starts_with('/') || relative.contains(['\\', '\0']) || parts().any(bad) {
            return Err(FolderError::new("outside", format!("“{relative}” isn’t in the calendar folder.")));
        }
        Ok(parts().fold(self.root.clone(), |path, part| path.join(part)))
    }

    pub fn list(&self, dir: &str) -> Result<Value> {
        let entries = match fs::read_dir(self.resolve(dir)?) {
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                return Ok(json!([]));
            }
            other => other?,
        };
        let mut found = Vec::new();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_temp_file(&name) || is_lock_file(&name) {
                continue;
            }
            // Gone since the folder was read, or a socket or device.
            let Ok(about) = entry.metadata() else { continue };
            if !(about.is_file() || about.is_dir() || about.is_symlink()) {
                continue;
            }
            let modified = about.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            found.push(json!({
                "path": if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") },
                "name": name,
                "kind": if about.is_dir() { "dir" } else { "file" },
                "size": if about.is_dir() { 0 } else { about.len() },
                "modified": modified.unwrap_or_default().as_secs_f64() * 1000.0,
            }));
        }
        Ok(Value::Array(found))
    }

    /// The file's bytes, or None when it isn't there.
    fn bytes(&self, relative: &str) -> Result<Option<Vec<u8>>> {
        match fs::read(self.resolve(relative)?) {
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
            other => Ok(Some(other?)),
        }
    }

    /// The file's bytes and their version.
    pub fn read(&self, relative: &str) -> Result<(Vec<u8>, String)> {
        let bytes = self.bytes(relative)?.ok_or_else(|| gone(relative))?;
        let version = version_of(&bytes);
        Ok((bytes, version))
    }

    /// Saves atomically, overwriting unless `options` says what to expect. Returns the new version.
    pub fn write(&self, relative: &str, bytes: &[u8], options: &WriteOptions) -> Result<String> {
        let file = real_file(&self.resolve(relative)?)?;
        let name = base(relative);
        let deleted = || FolderError::new("deleted", format!("“{name}” was deleted since it was read."));
        let folder = file.parent().ok_or_else(|| io::Error::from(ErrorKind::InvalidInput))?;
        // A write that expects the file doesn't make its folders: they'd come back before the check could refuse.
        if options.expected.is_none() {
            fs::create_dir_all(folder)?;
        } else if fs::symlink_metadata(folder).is_err() {
            return Err(deleted());
        }
        let _lock = LockFile::take(&file)?;
        let version = self.bytes(relative)?.map(|b| version_of(&b));
        if options.create && version.is_some() {
            return Err(FolderError::new("exists", format!("“{name}” already exists.")));
        }
        if options.expected.is_some() {
            if version.is_none() {
                return Err(deleted());
            }
            if version != options.expected {
                return Err(FolderError::new("changed", format!("“{name}” changed since it was read.")));
            }
        }
        write_atomic(&file, bytes)?;
        Ok(version_of(bytes))
    }

    /// Renames a file; a taken name is `exists`.
    pub fn rename(&self, from: &str, to: &str) -> Result<()> {
        if from == to {
            return Ok(());
        }
        let (source, target) = (self.resolve(from)?, self.resolve(to)?);
        if fs::symlink_metadata(&source).is_err() {
            return Err(gone(from));
        }
        let invalid = || io::Error::from(ErrorKind::InvalidInput);
        let (old, new) = (source.parent().ok_or_else(invalid)?, target.parent().ok_or_else(invalid)?);
        fs::create_dir_all(new)?;
        {
            let _lock = LockFile::take(&target)?;
            if fs::symlink_metadata(&target).is_ok() {
                return Err(FolderError::new("exists", format!("“{}” already exists.", base(to))));
            }
            fs::rename(&source, &target)?;
        }
        sync_folder(new)?;
        if old != new {
            sync_folder(old)?;
        }
        Ok(())
    }

    pub fn remove(&self, relative: &str) -> Result<()> {
        let file = self.resolve(relative)?;
        if fs::symlink_metadata(&file).is_err() {
            return Err(gone(relative));
        }
        fs::remove_file(&file)?;
        Ok(file.parent().map_or(Ok(()), sync_folder)?)
    }

    /// One of the page's calls that takes and gives only names: `list`, `move` or `remove`.
    fn run(&self, op: &str, args: &[Value]) -> Result<Value> {
        let text = |i: usize| {
            args.get(i)
                .and_then(Value::as_str)
                .ok_or_else(|| FolderError::new("failed", "A file name was expected."))
        };
        match op {
            "list" => self.list(text(0)?),
            "move" => self.rename(text(0)?, text(1)?).map(|()| Value::Null),
            "remove" => self.remove(text(0)?).map(|()| Value::Null),
            _ => Err(FolderError::new("failed", format!("Unknown file call: {op}"))),
        }
    }
}

/// `.<name>.lock`: never listed.
fn is_lock_file(name: &str) -> bool {
    name.len() > ".".len() + ".lock".len() && name.starts_with('.') && name.ends_with(".lock")
}

/// The lock file beside a file being saved, removed when dropped.
struct LockFile(PathBuf);

impl LockFile {
    /// Waits for the lock on `file`, whose folder must exist.
    fn take(file: &Path) -> Result<Self> {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let path = file.with_file_name(format!(".{name}.lock"));
        let deadline = Instant::now() + LOCK_WAIT;
        let mut wait = LOCK_POLL.0;
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut handle) => {
                    let lock = Self(path);
                    writeln!(handle, "{}", std::process::id())?;
                    return Ok(lock);
                }
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e.into()),
                Err(_) => {}
            }
            let age = fs::metadata(&path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            if age.is_some_and(|age| age > STALE_LOCK) {
                let _ = fs::remove_file(&path);
                continue;
            }
            if Instant::now() > deadline {
                return Err(FolderError::new("busy", format!("“{name}” is being saved by another program.")));
            }
            sleep(wait);
            wait = (wait * 2).min(LOCK_POLL.1);
        }
    }
}

impl Drop for LockFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Holds the open folder. The one chosen last is read once at start; opening another remembers it, unless the folder
/// was given for this run only (DAYBIRD_FOLDER).
pub struct Folders {
    choice_file: PathBuf,
    fixed: bool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    open: Option<Arc<CalendarFolder>>,
    /// The folder chosen last time, when it isn't there now.
    missing: Option<PathBuf>,
}

fn info(path: &Path, missing: bool) -> Value {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    json!({ "path": path.to_string_lossy(), "name": name, "missing": missing })
}

impl Folders {
    /// Opens the remembered folder, or `fixed`. A remembered folder that's gone is reported, not made.
    pub fn start(choice_file: PathBuf, fixed: Option<PathBuf>) -> io::Result<Self> {
        let is_fixed = fixed.is_some();
        let mut state = State::default();
        if let Some(folder) = fixed {
            fs::create_dir_all(&folder)?;
            state.open = Some(Arc::new(CalendarFolder::new(folder)));
        } else if let Some(folder) = remembered(&choice_file) {
            if folder.is_dir() {
                state.open = Some(Arc::new(CalendarFolder::new(folder)));
            } else {
                state.missing = Some(folder);
            }
        }
        Ok(Self { choice_file, fixed: is_fixed, state: Mutex::new(state) })
    }

    /// The open folder as the page sees it; with none, the one that went missing, if any.
    pub fn current(&self) -> Value {
        let state = lock(&self.state);
        match (&state.open, &state.missing) {
            (Some(folder), _) => info(&folder.root, false),
            (None, Some(folder)) => info(folder, true),
            (None, None) => Value::Null,
        }
    }

    /// Opens `folder`, making it if needed (the first start's offer), and remembers it.
    pub fn open(&self, folder: PathBuf) -> io::Result<Value> {
        fs::create_dir_all(&folder)?;
        let opened = info(&folder, false);
        *lock(&self.state) = State { open: Some(Arc::new(CalendarFolder::new(folder))), ..State::default() };
        if !self.fixed {
            write_json(&self.choice_file, &json!({ "path": opened["path"] }))?;
        }
        Ok(opened)
    }

    /// Runs `task` on the open folder.
    pub fn with<T>(&self, task: impl FnOnce(&CalendarFolder) -> Result<T>) -> Result<T> {
        let folder = lock(&self.state).open.clone();
        task(&*folder.ok_or_else(|| FolderError::new("failed", "No calendar folder is open."))?)
    }

    /// Answers `list`, `move` or `remove`. Errors are values, so the page gets their code.
    pub fn call(&self, op: &str, args: &[Value]) -> Value {
        match self.with(|folder| folder.run(op, args)) {
            Ok(value) => json!({ "ok": true, "value": value }),
            Err(e) => e.reply(),
        }
    }
}

/// The folder `folder.json` names, which the CLI reads too.
fn remembered(choice_file: &Path) -> Option<PathBuf> {
    let path = PathBuf::from(read_json(choice_file)?["path"].as_str()?);
    path.is_absolute().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TempDir, temp_dir};

    fn folder() -> (TempDir, CalendarFolder) {
        let temp = temp_dir();
        let folder = CalendarFolder::new(temp.path().join("Calendars"));
        (temp, folder)
    }

    fn code<T: std::fmt::Debug>(result: Result<T>) -> &'static str {
        result.unwrap_err().code
    }

    fn create() -> WriteOptions {
        WriteOptions { create: true, ..WriteOptions::default() }
    }

    fn expecting(version: &str) -> WriteOptions {
        WriteOptions { expected: Some(version.into()), create: false }
    }

    #[test]
    fn writes_read_back_byte_for_byte_with_their_sha_256() {
        let (_temp, folder) = folder();
        assert_eq!(folder.list("").unwrap(), json!([]));
        assert_eq!(code(folder.read("Home.ics")), "not-found");
        // Not UTF-8: bytes Daybird doesn't understand are kept.
        let bytes = b"SUMMARY:caf\xe9\r\n";
        let version = folder.write("Home.ics", bytes, &create()).unwrap();
        assert_eq!(folder.read("Home.ics").unwrap(), (bytes.to_vec(), version));
        assert_eq!(version_of(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        folder.write(".daybird/trash/Old.ics", b"x", &WriteOptions::default()).unwrap();
        // Neither the lock nor the temporary file is left, nor would either be listed.
        fs::write(folder.root.join(".Home.ics.lock"), "1").unwrap();
        fs::write(folder.root.join(".Home.ics.0123456789ab.tmp"), "1").unwrap();
        let mut listed = folder.list("").unwrap().as_array().unwrap().clone();
        listed.sort_by_key(|e| e["name"].to_string());
        assert_eq!(listed.len(), 2);
        assert_eq!((&listed[0]["name"], &listed[0]["kind"]), (&json!(".daybird"), &json!("dir")));
        assert_eq!((&listed[1]["size"], &listed[1]["kind"]), (&json!(14), &json!("file")));
        assert!(listed[1]["modified"].as_f64().unwrap() > 1.6e12);
        assert_eq!(folder.list(".daybird/trash").unwrap()[0]["path"], ".daybird/trash/Old.ics");
    }

    #[test]
    fn a_save_against_another_version_is_a_conflict() {
        let (_temp, folder) = folder();
        let version = folder.write("a.ics", b"mine", &create()).unwrap();
        assert_eq!(code(folder.write("a.ics", b"again", &create())), "exists");
        let next = folder.write("a.ics", b"mine 2", &expecting(&version)).unwrap();
        fs::write(folder.root.join("a.ics"), "theirs").unwrap();
        assert_eq!(code(folder.write("a.ics", b"mine 3", &expecting(&next))), "changed");
        assert_eq!(folder.read("a.ics").unwrap().0, b"theirs");
        folder.remove("a.ics").unwrap();
        assert_eq!(code(folder.write("a.ics", b"mine 3", &expecting(&next))), "deleted");
        // A save that expects the file doesn't bring its folder back.
        assert_eq!(code(folder.write("gone/a.ics", b"x", &expecting(&next))), "deleted");
        assert!(!folder.root.join("gone").exists());
        assert_eq!(code(folder.remove("a.ics")), "not-found");
    }

    #[test]
    fn a_move_never_replaces_a_file() {
        let (_temp, folder) = folder();
        folder.write("a.ics", b"a", &create()).unwrap();
        folder.write("b.ics", b"b", &create()).unwrap();
        assert_eq!(code(folder.rename("a.ics", "b.ics")), "exists");
        assert_eq!(code(folder.rename("gone.ics", "c.ics")), "not-found");
        folder.rename("a.ics", ".daybird/trash/a.ics").unwrap();
        assert_eq!(folder.read(".daybird/trash/a.ics").unwrap().0, b"a");
        folder.rename("b.ics", "b.ics").unwrap();
        assert_eq!(folder.read("b.ics").unwrap().0, b"b");
    }

    #[test]
    fn paths_that_leave_the_folder_are_refused() {
        let (_temp, folder) = folder();
        for path in ["../a.ics", "/etc/passwd", "a/../../b", "./a", "a\\b", "a\0b"] {
            assert_eq!(code(folder.read(path)), "outside", "{path:?}");
            assert_eq!(code(folder.write(path, b"", &create())), "outside", "{path:?}");
            assert_eq!(code(folder.rename(path, "b.ics")), "outside", "{path:?}");
            assert_eq!(code(folder.remove(path)), "outside", "{path:?}");
        }
    }

    #[test]
    fn a_save_waits_for_a_lock_and_takes_over_a_stale_one() {
        let (_temp, folder) = folder();
        folder.write("a.ics", b"a", &create()).unwrap();
        let lock = folder.root.join(".a.ics.lock");
        fs::write(&lock, "1").unwrap();
        std::thread::scope(|s| {
            let save = s.spawn(|| folder.write("a.ics", b"b", &WriteOptions::default()));
            sleep(Duration::from_millis(60));
            assert_eq!(folder.read("a.ics").unwrap().0, b"a");
            fs::remove_file(&lock).unwrap();
            save.join().unwrap().unwrap();
        });
        fs::write(&lock, "1").unwrap();
        let old = std::time::SystemTime::now() - STALE_LOCK * 2;
        fs::File::options().write(true).open(&lock).unwrap().set_modified(old).unwrap();
        folder.write("a.ics", b"c", &WriteOptions::default()).unwrap();
        assert!(!lock.exists());
    }

    #[test]
    fn the_chosen_folder_is_remembered_and_a_missing_one_reported() {
        let temp = temp_dir();
        let file = temp.path().join("folder.json");
        let folders = Folders::start(file.clone(), None).unwrap();
        assert_eq!(folders.current(), Value::Null);
        assert_eq!(folders.call("list", &[json!("")])["message"], "No calendar folder is open.");
        let chosen = temp.path().join("Daybird");
        let opened = folders.open(chosen.clone()).unwrap();
        assert_eq!(opened, json!({ "path": chosen, "name": "Daybird", "missing": false }));
        assert_eq!(folders.call("list", &[json!("")]), json!({ "ok": true, "value": [] }));
        assert_eq!(folders.call("list", &[json!(1)])["message"], "A file name was expected.");
        assert_eq!(folders.call("chmod", &[])["code"], "failed");
        // What the Electron versions wrote, and the CLI reads.
        assert_eq!(fs::read_to_string(&file).unwrap(), format!("{{\n  \"path\": {}\n}}\n", json!(chosen)));
        assert_eq!(Folders::start(file.clone(), None).unwrap().current(), opened);
        fs::remove_dir(&chosen).unwrap();
        assert_eq!(Folders::start(file.clone(), None).unwrap().current()["missing"], true);
        assert!(!chosen.exists());

        // A folder for one run is made, and neither it nor another chosen in that run is remembered.
        let fixed = temp.path().join("Fixed");
        let run = Folders::start(file.clone(), Some(fixed.clone())).unwrap();
        assert_eq!(run.current()["path"], json!(fixed));
        run.open(temp.path().join("Other")).unwrap();
        assert_eq!(read_json(&file).unwrap()["path"], json!(chosen));
        fs::write(&file, r#"{ "path": "relative" }"#).unwrap();
        assert_eq!(Folders::start(file, None).unwrap().current(), Value::Null);
    }

    #[test]
    fn the_pages_write_options_are_read_strictly() {
        assert_eq!(
            WriteOptions::from_page(&json!({ "expected": 4, "create": "yes" })),
            WriteOptions::default()
        );
        assert_eq!(WriteOptions::from_page(&json!({ "expected": "v" })), expecting("v"));
        assert_eq!(WriteOptions::from_page(&json!({ "create": true })), create());
    }
}
