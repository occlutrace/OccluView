use super::*;

fn square() -> Vec<u8> {
    let mut bytes = vec![0_u8; 80];
    bytes.extend(2_u32.to_le_bytes());
    let (a, b, c, d) = (
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    );
    for corners in [[a, b, c], [a, c, d]] {
        for value in [[0.0_f32, 0.0, 1.0], corners[0], corners[1], corners[2]].concat() {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend([0_u8; 2]);
    }
    bytes
}

#[test]
fn only_a_file_the_soup_path_would_refuse_is_read_welded() {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("square.stl");
    std::fs::write(&path, square()).expect("write");
    let budget = scene_import_memory_budget_bytes();

    assert_eq!(oversized(&path, 0, u64::MAX), None);
    assert_eq!(oversized(&path, budget, u64::MAX), Some(2));
    assert_eq!(oversized(&path, 0, 100), Some(2));
    assert_eq!(
        oversized(&directory.path().join("none.stl"), budget, 0),
        None
    );

    let mesh = read(&path, 2, 0).expect("welded");
    assert_eq!(mesh.vertices().len(), 4);
    assert_eq!(mesh.indices().len(), 6);
}
