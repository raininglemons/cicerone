use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::LoadError;
use super::load::read_json;
use crate::schema::LatestGuide;

#[derive(Clone, Debug)]
pub enum Source {
    Path(PathBuf),
    Home,
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub change_dir: PathBuf,
    pub guide_dir: PathBuf,
}

/// `path` is a guide directory, or a change directory whose `latest.json` names one.
pub fn locate(path: &Path) -> Result<Paths, LoadError> {
    let missing = || LoadError::Missing {
        path: path.join("guide.json"),
    };
    // Canonical, so `.` still has a parent and a head-named file name.
    let path = fs::canonicalize(path).map_err(|_| missing())?;
    if path.join("guide.json").is_file() {
        let change_dir = path.parent().ok_or_else(missing)?.to_path_buf();
        return Ok(Paths {
            change_dir,
            guide_dir: path,
        });
    }
    if path.join("latest.json").is_file() {
        return in_change(path);
    }
    Err(missing())
}

/// Whether `latest.json` names this guide's head; with no readable `latest.json` nothing is newer.
pub fn is_latest(paths: &Paths) -> bool {
    match read_json::<LatestGuide>(&paths.change_dir.join("latest.json")) {
        Ok(latest) => paths.guide_dir.file_name() == Some(OsStr::new(latest.head_sha.as_str())),
        Err(_) => true,
    }
}

fn in_change(change_dir: PathBuf) -> Result<Paths, LoadError> {
    let latest: LatestGuide = read_json(&change_dir.join("latest.json"))?;
    Ok(Paths {
        guide_dir: change_dir.join(latest.head_sha.as_str()),
        change_dir,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{is_latest, locate};

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
    const OLDER: &str = "89abcdef0123456789abcdef0123456789abcdef";

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cicerone-locate-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::canonicalize(dir).unwrap()
    }

    fn change(home: &Path, name: &str) -> PathBuf {
        let dir = home.join("guides/github/o__r").join(name);
        fs::create_dir_all(dir.join(HEAD)).unwrap();
        fs::write(dir.join(HEAD).join("guide.json"), "{}").unwrap();
        fs::write(
            dir.join("latest.json"),
            format!(r#"{{"headSha":"{HEAD}"}}"#),
        )
        .unwrap();
        dir
    }

    #[test]
    fn a_guide_dir_is_opened_with_its_parent_as_the_change_dir() {
        let home = scratch("guide-dir");
        let change = change(&home, "pr-1");
        let paths = locate(&change.join(HEAD)).unwrap();
        assert_eq!(paths.change_dir, change);
        assert_eq!(paths.guide_dir, change.join(HEAD));
    }

    #[test]
    fn a_change_dir_opens_the_head_latest_json_names() {
        let home = scratch("change-dir");
        let change = change(&home, "pr-1");
        let paths = locate(&change).unwrap();
        assert_eq!(paths.change_dir, change);
        assert_eq!(paths.guide_dir, change.join(HEAD));
    }

    #[test]
    fn a_guide_is_the_latest_only_when_latest_json_names_its_head() {
        let home = scratch("latest");
        let change = change(&home, "pr-1");
        fs::create_dir_all(change.join(OLDER)).unwrap();
        fs::write(change.join(OLDER).join("guide.json"), "{}").unwrap();
        assert!(is_latest(&locate(&change.join(HEAD)).unwrap()));
        assert!(!is_latest(&locate(&change.join(OLDER)).unwrap()));
    }
}
