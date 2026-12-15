//! Files written whole (PRD §3.4), as `packages/node-files` writes them for the NAS server and the CLI: beside the
//! real one, flushed, then renamed over it, so a crash never leaves half.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The SHA-256 of `bytes`, in hex: a file's version (PRD §3.5).
pub fn version_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Twelve hex digits no other write in this or another process is using.
fn unique() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let seed = format!("{} {} {now}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
    version_of(seed.as_bytes())[..12].to_string()
}

/// Our own temporary files, `.<name>.<12 hex>.tmp`: never listed, and left by a crash at worst.
pub fn is_temp_file(name: &str) -> bool {
    let Some((start, digits)) = name.strip_suffix(".tmp").and_then(|n| n.rsplit_once('.')) else {
        return false;
    };
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    start.len() > 1 && start.starts_with('.') && digits.len() == 12 && digits.bytes().all(hex)
}

/// The file a path really names: a symlink's target, so saving replaces the target and keeps the link.
pub fn real_file(file: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(file.to_path_buf()),
        other => other,
    }
}

/// Windows refuses a rename while another program (a virus scanner, a sync client) has the file open.
fn rename_retrying(from: &Path, to: &Path) -> io::Result<()> {
    let mut attempt = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if cfg!(windows) && attempt < 6 && is_busy(&e) => {
                std::thread::sleep(std::time::Duration::from_millis(20 << attempt));
                attempt += 1;
            }
            done => return done,
        }
    }
}

fn is_busy(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::ResourceBusy)
        // ERROR_SHARING_VIOLATION
        || e.raw_os_error() == Some(32)
}

/// Flushes a folder so a rename in it survives a crash. Windows can't open folders and some file systems (network
/// shares, FAT) can't flush them; the rename has happened either way, so that isn't an error.
pub fn sync_folder(folder: &Path) -> io::Result<()> {
    if cfg!(windows) {
        return Ok(());
    }
    match File::open(folder).and_then(|f| f.sync_all()) {
        Err(e) if cannot_flush(&e) => Ok(()),
        done => done,
    }
}

fn cannot_flush(e: &io::Error) -> bool {
    // EBADF is 9 on every Unix.
    e.raw_os_error() == Some(9)
        || matches!(
            e.kind(),
            ErrorKind::InvalidInput
                | ErrorKind::Unsupported
                | ErrorKind::IsADirectory
                | ErrorKind::PermissionDenied
        )
}

/// Writes `bytes` to `file` atomically, making its folder if needed.
pub fn write_atomic(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = real_file(file)?;
    let folder = target.parent().ok_or(ErrorKind::InvalidInput)?;
    let name = target.file_name().ok_or(ErrorKind::InvalidInput)?.to_string_lossy();
    fs::create_dir_all(folder)?;
    let temp = folder.join(format!(".{name}.{}.tmp", unique()));
    let written = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o644);
        let mut handle = options.open(&temp)?;
        handle.write_all(bytes)?;
        handle.sync_all()?;
        drop(handle);
        rename_retrying(&temp, &target)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
        return written;
    }
    sync_folder(folder)
}

/// Reads a JSON file; None when it is missing or damaged, so the app starts with its defaults.
pub fn read_json(file: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

pub fn write_json(file: &Path, value: &impl serde::Serialize) -> io::Result<()> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    write_atomic(file, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::temp_dir;

    #[test]
    fn temporary_files_are_told_from_the_users() {
        assert!(is_temp_file(&format!(".Home.ics.{}.tmp", unique())));
        for name in ["Home.ics", "Home.ics.0123456789ab.tmp", ".Home.0123456789AB.tmp", ".a.tmp", "..tmp"] {
            assert!(!is_temp_file(name), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn saving_a_linked_file_keeps_the_link() {
        let temp = temp_dir();
        let (real, link) = (temp.path().join("real.ics"), temp.path().join("link.ics"));
        fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_atomic(&link, b"new").unwrap();
        assert_eq!(fs::read_to_string(&real).unwrap(), "new");
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);
    }
}
