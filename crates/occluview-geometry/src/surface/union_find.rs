//! Disjoint-set forest over vertex indices: welds coincident positions and groups components.

/// Root of `node`'s component, compressing its path; `parent` must be a forest containing `node`.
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

/// Join the components of `left` and `right`, smaller under larger; `size` counts members by root.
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
mod tests {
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
}
