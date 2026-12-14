/// Union-find over element indices with path compression and union by rank.
pub(super) struct DisjointSet {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl DisjointSet {
    /// Create `length` singleton elements.
    pub(super) fn new(length: usize) -> Self {
        Self {
            parent: (0..length).collect(),
            rank: vec![0; length],
        }
    }

    /// Return the representative of `value` and compress the path to it; panics if `value >= length`.
    pub(super) fn root(&mut self, value: usize) -> usize {
        let mut root = value;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        let mut current = value;
        while self.parent[current] != current {
            let next = self.parent[current];
            self.parent[current] = root;
            current = next;
        }
        root
    }

    /// Merge the sets containing `left` and `right`; panics if either index is out of range.
    pub(super) fn union(&mut self, left: usize, right: usize) {
        let left = self.root(left);
        let right = self.root(right);
        if left != right {
            match self.rank[left].cmp(&self.rank[right]) {
                std::cmp::Ordering::Less => self.parent[left] = right,
                std::cmp::Ordering::Greater => self.parent[right] = left,
                std::cmp::Ordering::Equal => {
                    self.parent[right] = left;
                    self.rank[left] = self.rank[left].saturating_add(1);
                }
            }
        }
    }
}
