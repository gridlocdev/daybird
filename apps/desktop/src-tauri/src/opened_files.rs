//! `.ics` files opened from the Finder, the Explorer or the command line (PRD §14): they wait here until the page has
//! a calendar folder open and asks for them, then the page offers to import each (§11).

use serde_json::{Value, json};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::lock;

/// A calendar file is read whole into the page; anything larger isn't one.
const MAX_OPENED_BYTES: u64 = 20 * 1024 * 1024;

fn is_ics(file: &Path) -> bool {
    file.extension().is_some_and(|e| e.eq_ignore_ascii_case("ics"))
}

/// The `.ics` files among a launch's arguments (Windows and Linux pass opened files this way).
pub fn ics_arguments(args: &[String], cwd: &Path) -> Vec<PathBuf> {
    let named = args.iter().filter(|a| !a.starts_with('-') && is_ics(Path::new(a)));
    named.map(|a| std::path::absolute(cwd.join(a)).unwrap_or_else(|_| cwd.join(a))).collect()
}

/// A file as the page offers it for import, or why it couldn't be read. One picked in a dialog may be any size.
pub fn read_opened(file: &Path, limit: Option<u64>) -> Value {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let failed = |message: String| json!({ "ok": false, "name": name, "message": message });
    match fs::metadata(file) {
        Ok(about) if !about.is_file() => return failed("it isn’t a file".into()),
        Ok(about) if limit.is_some_and(|most| about.len() > most) => {
            return failed("it’s too large for a calendar".into());
        }
        _ => {}
    }
    match fs::read(file) {
        Ok(bytes) => json!({ "ok": true, "name": name, "text": String::from_utf8_lossy(&bytes) }),
        Err(e) if e.kind() == ErrorKind::NotFound => failed("it’s gone".into()),
        Err(e) => failed(e.to_string()),
    }
}

/// Opened files waiting for the page.
#[derive(Default)]
pub struct OpenedFiles(Mutex<Vec<PathBuf>>);

impl OpenedFiles {
    /// Adds the calendar files among `files`; true when one is new.
    pub fn add(&self, files: impl IntoIterator<Item = PathBuf>) -> bool {
        let mut waiting = lock(&self.0);
        let before = waiting.len();
        for file in files {
            if is_ics(&file) && !waiting.contains(&file) {
                waiting.push(file);
            }
        }
        waiting.len() > before
    }

    /// Reads and forgets every waiting file.
    pub fn take(&self) -> Vec<Value> {
        let files = std::mem::take(&mut *lock(&self.0));
        files.iter().map(|f| read_opened(f, Some(MAX_OPENED_BYTES))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::temp_dir;

    #[test]
    fn finds_the_calendar_files_among_the_arguments() {
        // Absolute paths on every system: on Windows one starting with "/" has no drive.
        let (cwd, other) = (std::env::temp_dir().join("me"), std::env::temp_dir().join("x").join("B.ICS"));
        let args =
            ["--flag.ics", "a.ics", other.to_str().unwrap(), "notes.txt", "../c.ics"].map(String::from);
        // Windows takes out "..", as its file APIs would; elsewhere ".." may follow a link, so it stays.
        let parent = if cfg!(windows) { std::env::temp_dir().join("c.ics") } else { cwd.join("../c.ics") };
        assert_eq!(ics_arguments(&args, &cwd), [cwd.join("a.ics"), other, parent]);
    }

    #[test]
    fn each_file_is_read_once_and_says_why_it_could_not_be() {
        let temp = temp_dir();
        let (good, folder) = (temp.path().join("Good.ics"), temp.path().join("Folder.ics"));
        fs::write(&good, "BEGIN:VCALENDAR").unwrap();
        fs::create_dir(&folder).unwrap();
        let big = temp.path().join("Big.ics");
        fs::File::create(&big).unwrap().set_len(MAX_OPENED_BYTES + 1).unwrap();
        let opened = OpenedFiles::default();
        assert!(!opened.add([temp.path().join("notes.txt")]));
        assert!(opened.add([good.clone(), good.clone(), folder, big, temp.path().join("Gone.ics")]));
        assert!(!opened.add([good]));
        assert_eq!(
            opened.take(),
            [
                json!({ "ok": true, "name": "Good.ics", "text": "BEGIN:VCALENDAR" }),
                json!({ "ok": false, "name": "Folder.ics", "message": "it isn’t a file" }),
                json!({ "ok": false, "name": "Big.ics", "message": "it’s too large for a calendar" }),
                json!({ "ok": false, "name": "Gone.ics", "message": "it’s gone" }),
            ]
        );
        assert!(opened.take().is_empty());
    }
}
