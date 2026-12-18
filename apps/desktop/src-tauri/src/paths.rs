//! Where the desktop app keeps its own files (PRD §14).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The start of the name of each headless run's profile folder in the system's temporary folder.
pub const HEADLESS_PREFIX: &str = "daybird-headless-";
/// A profile younger than this may belong to a run that is still going.
const STALE: Duration = Duration::from_secs(60 * 60);

/// The environment variables the app reads, gathered once so tests can pass their own.
pub type Env = HashMap<String, String>;

/// DAYBIRD_HEADLESS=1, for automated checks: nothing is ever shown on the owner's screen.
pub fn is_headless(env: &Env) -> bool {
    env.get("DAYBIRD_HEADLESS").is_some_and(|v| v == "1")
}

/// Where this run keeps things. For checks, which must never touch the owner's files, DAYBIRD_USER_DATA moves the
/// app's own files (window place, settings, the folder choice), DAYBIRD_DOCUMENTS the folder it offers Daybird in,
/// and DAYBIRD_FOLDER opens a calendar folder for one run.
#[derive(Debug, PartialEq)]
pub struct DataPaths {
    /// The folder for the app's own files.
    pub data: PathBuf,
    /// True when `data` isn't the owner's.
    pub own_data: bool,
    /// The folder to offer Daybird in, in place of the real Documents.
    pub documents: Option<PathBuf>,
    /// The calendar folder for this run, not remembered.
    pub folder: Option<PathBuf>,
    /// A check: iCloud Drive isn't looked at.
    pub checked: bool,
}

/// `config` is the system's folder for app settings: `Daybird` inside it is where the Electron versions kept theirs.
/// A headless run with no DAYBIRD_USER_DATA gets a fresh folder from `make_temp`.
pub fn data_paths(
    env: &Env,
    headless: bool,
    config: &Path,
    make_temp: impl FnOnce() -> PathBuf,
) -> DataPaths {
    let at = |name: &str| {
        let value = env.get(name).filter(|v| !v.is_empty())?;
        Some(std::path::absolute(value).unwrap_or_else(|_| value.into()))
    };
    let (given, documents, folder) = (at("DAYBIRD_USER_DATA"), at("DAYBIRD_DOCUMENTS"), at("DAYBIRD_FOLDER"));
    let own_data = given.is_some() || headless;
    let checked = own_data || documents.is_some() || folder.is_some();
    let data = given.unwrap_or_else(|| if headless { make_temp() } else { config.join("Daybird") });
    let documents = documents.or_else(|| headless.then(|| data.join("Documents")));
    DataPaths { data, own_data, documents, folder, checked }
}

/// Where the first start offers to make the Daybird folder, and the name the dialog gives it (PRD §3.7).
#[derive(Debug, PartialEq)]
pub struct DefaultParent {
    pub path: PathBuf,
    pub label: &'static str,
}

/// The root of iCloud Drive on a Mac that has it turned on (Finder's iCloud Drive/Daybird), else Documents. A check
/// always gets Documents.
pub fn default_parent(
    mac: bool,
    home: &Path,
    documents: &Path,
    paths: &DataPaths,
    exists: impl Fn(&Path) -> bool,
) -> DefaultParent {
    let icloud = home.join("Library/Mobile Documents/com~apple~CloudDocs");
    if mac && !paths.checked && exists(&icloud) {
        return DefaultParent { path: icloud, label: "iCloud Drive" };
    }
    let documents = paths.documents.as_deref().unwrap_or(documents);
    DefaultParent { path: documents.to_path_buf(), label: "Documents" }
}

/// Removes earlier headless runs' profiles from `temp`: folders named for them that are over an hour old.
pub fn remove_stale_profiles(temp: &Path, now: SystemTime) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(temp) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(HEADLESS_PREFIX))
        .filter(|e| {
            e.metadata().is_ok_and(|m| {
                m.is_dir() && m.modified().is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > STALE))
            })
        })
        .map(|e| e.path())
        .filter(|folder| std::fs::remove_dir_all(folder).is_ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Env {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn paths(pairs: &[(&str, &str)]) -> DataPaths {
        let env = env(pairs);
        data_paths(&env, is_headless(&env), Path::new("/config"), || PathBuf::from("/temp/run"))
    }

    /// An absolute path on every system: on Windows "/profile" has no drive and would gain the current one.
    fn absolute(name: &str) -> PathBuf {
        std::env::temp_dir().join(name)
    }

    #[test]
    fn a_check_never_uses_the_owners_files() {
        let own = paths(&[("DAYBIRD_HEADLESS", "0"), ("DAYBIRD_FOLDER", "")]);
        assert_eq!(own.data, Path::new("/config/Daybird"));
        assert!(!own.own_data && !own.checked);
        let headless = paths(&[("DAYBIRD_HEADLESS", "1")]);
        assert_eq!(headless.data, Path::new("/temp/run"));
        assert_eq!(headless.documents.as_deref(), Some(Path::new("/temp/run/Documents")));
        assert!(headless.own_data && headless.checked);
        let (profile, documents, calendars) =
            (absolute("profile"), absolute("documents"), absolute("calendars"));
        let named = paths(&[
            ("DAYBIRD_HEADLESS", "1"),
            ("DAYBIRD_USER_DATA", profile.to_str().unwrap()),
            ("DAYBIRD_DOCUMENTS", documents.to_str().unwrap()),
            ("DAYBIRD_FOLDER", calendars.to_str().unwrap()),
        ]);
        assert_eq!((&*named.data, named.folder.as_deref()), (&*profile, Some(&*calendars)));
        assert_eq!(named.documents, Some(documents));
    }

    #[test]
    fn the_daybird_folder_goes_in_icloud_drive_only_for_the_owner() {
        let parent = |p: &DataPaths, mac, cloud: bool| {
            default_parent(mac, Path::new("/home"), Path::new("/home/Documents"), p, |_| cloud)
        };
        let own = paths(&[]);
        assert_eq!(parent(&own, true, true).label, "iCloud Drive");
        assert_eq!(
            parent(&own, true, true).path,
            Path::new("/home/Library/Mobile Documents/com~apple~CloudDocs")
        );
        assert_eq!(parent(&own, true, false).path, Path::new("/home/Documents"));
        assert_eq!(parent(&own, false, true).label, "Documents");
        for name in ["DAYBIRD_USER_DATA", "DAYBIRD_DOCUMENTS", "DAYBIRD_FOLDER"] {
            assert_eq!(parent(&paths(&[(name, "/x")]), true, true).label, "Documents", "{name}");
        }
        let documents = absolute("documents");
        let check = paths(&[("DAYBIRD_DOCUMENTS", documents.to_str().unwrap())]);
        assert_eq!(parent(&check, true, true).path, documents);
    }

    #[test]
    fn only_old_headless_profiles_are_removed() {
        let temp = crate::testing::temp_dir();
        let old = temp.path().join("daybird-headless-1");
        std::fs::create_dir(&old).unwrap();
        std::fs::create_dir(temp.path().join("other")).unwrap();
        assert!(remove_stale_profiles(temp.path(), SystemTime::now()).is_empty());
        let later = SystemTime::now() + STALE * 2;
        assert_eq!(remove_stale_profiles(temp.path(), later), [old]);
        assert!(temp.path().join("other").exists());
    }
}
