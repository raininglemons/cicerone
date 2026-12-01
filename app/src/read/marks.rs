use std::path::Path;

use crate::schema::ReadMark;

/// Line marks as read at launch plus this session's changes.
pub struct Marks {}

pub fn read_marks(_path: &Path) -> (Marks, Option<String>) {
    todo!()
}

impl Marks {
    pub fn is_read<'a>(&self, _keys: impl IntoIterator<Item = &'a str>) -> bool {
        todo!()
    }

    pub fn set<'a>(&mut self, _keys: impl IntoIterator<Item = &'a str>, _mark: &ReadMark) {
        todo!()
    }
}
