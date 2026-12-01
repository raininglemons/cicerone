pub mod context;
mod highlight;
mod load;
mod loaded;
mod locate;
#[cfg(test)]
mod sample;

use std::path::PathBuf;

pub use load::load;
pub use loaded::{FragmentView, Loaded, SectionRef};
pub use locate::{Paths, Source, locate};

#[derive(Debug)]
pub enum LoadError {
    NoGuide { home: PathBuf },
    Missing { path: PathBuf },
    Invalid { path: PathBuf, why: String },
    HeadMismatch { path: PathBuf },
}
