/// Component root with two-pass path compression. Iterative because a
/// recursive form needs a frame per level and a stack overflow aborts the
/// process, so `catch_unwind` around a worker body would never see it.
pub(super) fn root_of(parent: &mut [usize], node: usize) -> usize {
    let mut root = node;
    while parent[root] != root {
        root = parent[root];
    }
    let mut current = node;
    while parent[current] != current {
        let next = parent[current];
        parent[current] = root;
        current = next;
    }
    root
}

/// Join two vertices' components, attaching the smaller tree under the larger.
pub(super) fn join_components(parent: &mut [usize], size: &mut [usize], left: usize, right: usize) {
    let left_root = root_of(parent, left);
    let right_root = root_of(parent, right);
    if left_root == right_root {
        return;
    }
    let (large, small) = if size[left_root] >= size[right_root] {
        (left_root, right_root)
    } else {
        (right_root, left_root)
    };
    parent[small] = large;
    size[large] += size[small];
}
