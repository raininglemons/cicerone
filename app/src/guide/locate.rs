use std::path::{Path, PathBuf};

use super::LoadError;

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

pub fn locate(_source: &Source, _home: &Path) -> Result<Paths, LoadError> {
    todo!()
}
