use std::fs;
use std::path::{Path, PathBuf};

use super::LoadError;
use super::load::read_json;
use crate::schema::LatestGuide;

#[derive(Clone, Debug)]
pub enum Source {
    Path(PathBuf),
    Newest,
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub change_dir: PathBuf,
    pub guide_dir: PathBuf,
}

pub fn locate(source: &Source, home: &Path) -> Result<Paths, LoadError> {
    match source {
        Source::Path(path) => at_path(path),
        Source::Newest => {
            let change_dir = newest_change(home).ok_or_else(|| LoadError::NoGuide {
                home: home.to_path_buf(),
            })?;
            in_change(change_dir)
        }
    }
}

fn at_path(path: &Path) -> Result<Paths, LoadError> {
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

fn in_change(change_dir: PathBuf) -> Result<Paths, LoadError> {
    let latest: LatestGuide = read_json(&change_dir.join("latest.json"))?;
    Ok(Paths {
        guide_dir: change_dir.join(latest.head_sha.as_str()),
        change_dir,
    })
}

/// The change dir under `<home>/guides/<repo>/<change>/` whose `latest.json` was modified last.
fn newest_change(home: &Path) -> Option<PathBuf> {
    let dirs = |dir: &Path| {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
    };
    dirs(&home.join("guides"))
        .flat_map(|repo| dirs(&repo).collect::<Vec<_>>())
        .filter_map(|change| {
            let modified = fs::metadata(change.join("latest.json"))
                .and_then(|m| m.modified())
                .ok()?;
            Some((modified, change))
        })
        .max()
        .map(|(_, change)| change)
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    use super::{LoadError, Source, locate};

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cicerone-locate-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::canonicalize(dir).unwrap()
    }

    fn change(home: &Path, name: &str, age: u64) -> PathBuf {
        let dir = home.join("guides/o__r").join(name);
        fs::create_dir_all(dir.join(HEAD)).unwrap();
        fs::write(dir.join(HEAD).join("guide.json"), "{}").unwrap();
        let latest = dir.join("latest.json");
        fs::write(&latest, format!(r#"{{"headSha":"{HEAD}"}}"#)).unwrap();
        let at = SystemTime::now() - Duration::from_secs(age);
        File::options()
            .write(true)
            .open(latest)
            .unwrap()
            .set_modified(at)
            .unwrap();
        dir
    }

    #[test]
    fn a_guide_dir_is_opened_with_its_parent_as_the_change_dir() {
        let home = scratch("guide-dir");
        let change = change(&home, "pr-1", 0);
        let paths = locate(&Source::Path(change.join(HEAD)), &home).unwrap();
        assert_eq!(paths.change_dir, change);
        assert_eq!(paths.guide_dir, change.join(HEAD));
    }

    #[test]
    fn a_change_dir_opens_the_head_latest_json_names() {
        let home = scratch("change-dir");
        let change = change(&home, "pr-1", 0);
        let paths = locate(&Source::Path(change.clone()), &home).unwrap();
        assert_eq!(paths.change_dir, change);
        assert_eq!(paths.guide_dir, change.join(HEAD));
    }

    #[test]
    fn no_argument_opens_the_change_whose_latest_json_is_newest() {
        let home = scratch("newest");
        change(&home, "pr-1", 60);
        let newest = change(&home, "pr-2", 0);
        change(&home, "pr-3", 120);
        let paths = locate(&Source::Newest, &home).unwrap();
        assert_eq!(paths.change_dir, newest);
        assert_eq!(paths.guide_dir, newest.join(HEAD));
    }

    #[test]
    fn no_argument_and_no_guide_is_no_guide() {
        let home = scratch("empty");
        fs::create_dir_all(home.join("guides/o__r/pr-1")).unwrap();
        let error = locate(&Source::Newest, &home).unwrap_err();
        assert!(matches!(error, LoadError::NoGuide { home: h } if h == home));
    }
}
