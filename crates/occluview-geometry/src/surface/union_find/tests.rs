use super::{join_components, root_of};

#[test]
fn root_of_compresses_the_walk_to_the_root() {
    let mut parent = [1, 2, 2];
    assert_eq!(root_of(&mut parent, 0), 2);
    assert_eq!(parent, [2, 2, 2]);
}

#[test]
fn join_components_merges_components_without_double_counting() {
    let mut parent = [0, 1, 2, 3];
    let mut sizes = [1, 1, 1, 1];
    join_components(&mut parent, &mut sizes, 0, 1);
    join_components(&mut parent, &mut sizes, 2, 3);
    join_components(&mut parent, &mut sizes, 1, 3);
    let root = root_of(&mut parent, 0);
    assert_eq!(root_of(&mut parent, 2), root);
    assert_eq!(sizes[root], 4);
    join_components(&mut parent, &mut sizes, 0, 2);
    assert_eq!(sizes[root_of(&mut parent, 0)], 4);
}

#[test]
fn join_components_keeps_the_larger_root() {
    let mut parent = [0, 1, 2, 3];
    let mut sizes = [1, 1, 3, 1];
    join_components(&mut parent, &mut sizes, 0, 2);
    assert_eq!(parent[0], 2);
    assert_eq!(parent[2], 2);
    assert_eq!(sizes[2], 4);
    assert_eq!(root_of(&mut parent, 0), 2);
    join_components(&mut parent, &mut sizes, 3, 1);
    assert_eq!(root_of(&mut parent, 3), 3);
    assert_eq!(sizes[3], 2);
}

#[test]
fn join_components_keeps_the_left_root_on_equal_sizes() {
    let mut parent = [0, 1];
    let mut sizes = [1, 1];
    join_components(&mut parent, &mut sizes, 0, 1);
    assert_eq!(parent, [0, 0]);
    assert_eq!(sizes[0], 2);
}
