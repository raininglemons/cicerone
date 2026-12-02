pub mod context;
mod highlight;
mod load;
mod loaded;
mod locate;
#[cfg(test)]
mod sample;
pub mod selection;
pub mod threads;

use std::path::PathBuf;

pub use load::load;
pub use loaded::{FragmentView, Loaded, SectionRef};
pub use locate::{Paths, Source, is_latest, locate};

#[derive(Debug)]
pub enum LoadError {
    Missing { path: PathBuf },
    Invalid { path: PathBuf, why: String },
    HeadMismatch { path: PathBuf },
}
