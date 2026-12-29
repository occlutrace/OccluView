//! The path cache answers before a file is decoded, so its key covers every byte.

use std::fs;
use std::io::{Seek, SeekFrom, Write};

use super::*;
use crate::render_thumb::preflight::prepare_file_thumbnail_render;

/// 4000 facets make 84 + 4000 * 50 = 200 084 bytes, so byte 100 096, the first coordinate of
/// facet 2000, is far from both ends.
#[test]
fn a_change_in_the_middle_of_a_file_changes_its_path_key() {
    let bytes = fixtures::dense_binary_stl_strip(4000);
    assert_eq!(bytes.len(), 200_084);
    let path = fixtures::write_temp_fixture("middle.stl", &bytes);
    let modified = fs::metadata(&path)
        .and_then(|metadata| metadata.modified())
        .expect("timestamp");
    let before = prepare_file_thumbnail_render(&path)
        .expect("plan")
        .cache_key;

    let mut file = fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("reopen");
    file.seek(SeekFrom::Start(100_096)).expect("interior");
    file.write_all(&1234.5_f32.to_le_bytes())
        .expect("move one coordinate");
    file.set_modified(modified).expect("restore the timestamp");
    drop(file);

    let after = prepare_file_thumbnail_render(&path)
        .expect("plan")
        .cache_key;
    assert_ne!(before, after);
    drop(fs::remove_file(path));
}
