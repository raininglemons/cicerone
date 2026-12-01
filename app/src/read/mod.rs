mod marks;
mod writer;

pub use marks::{Marks, read_marks};
pub use writer::{Ack, Change, Writer};

#[cfg(test)]
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cicerone-read-{}-{name}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
