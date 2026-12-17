//! Disjoint-set forest over vertex indices for welding and grouping components.

/// Root of `node`'s component; `parent` must be a forest containing `node`.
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

/// Join the components of `left` and `right`; `size` counts members by root.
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

#[cfg(test)]
mod tests;
