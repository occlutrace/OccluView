//! Cotangent weights on the intrinsic Delaunay triangulation of a local surface.

use std::collections::VecDeque;

use glam::DVec3;

use crate::hash::{FxHashMap, FxHashSet};

/// Neighbours, cotangent edge weights and vertex areas of a surface patch.
pub struct IntrinsicOperator {
    row_start: Vec<u32>,
    neighbor: Vec<u32>,
    weight: Vec<f64>,
    vertex_area: Vec<f64>,
}

type Edge = u64;

fn edge_key(a: u32, b: u32) -> Edge {
    let (low, high) = if a < b { (a, b) } else { (b, a) };
    (u64::from(low) << 32) | u64::from(high)
}

fn directed(a: u32, b: u32) -> u64 {
    (u64::from(a) << 32) | u64::from(b)
}

fn third(face: [u32; 3], a: u32, b: u32) -> u32 {
    face.into_iter()
        .find(|&vertex| vertex != a && vertex != b)
        .unwrap_or(face[0])
}

fn triangle_area(a: f64, b: f64, c: f64) -> f64 {
    let s = 0.5 * (a + b + c);
    (s * (s - a) * (s - b) * (s - c)).max(0.0).sqrt()
}

fn cotangent(a: f64, b: f64, c: f64) -> f64 {
    let area = triangle_area(a, b, c);
    if !(area > 0.0) {
        return 0.0;
    }
    (a * a + b * b - c * c) / (4.0 * area)
}

struct EdgeFlip {
    i: u32,
    j: u32,
    k: u32,
    l: u32,
    first: usize,
    second: usize,
    length: f64,
}

struct Delaunay<'a> {
    faces: &'a mut [[u32; 3]],
    length: &'a mut FxHashMap<Edge, f64>,
    owner: &'a mut FxHashMap<u64, u32>,
    fixed: &'a FxHashSet<Edge>,
    queue: &'a mut VecDeque<(u32, u32)>,
    queued: FxHashSet<Edge>,
    budget: usize,
}

impl Delaunay<'_> {
    fn run(&mut self) {
        while let Some((i, j)) = self.queue.pop_front() {
            self.queued.remove(&edge_key(i, j));
            if self.budget == 0 {
                break;
            }
            self.budget -= 1;
            if let Some(flip) = self.candidate(i, j) {
                self.apply(flip);
            }
        }
    }

    fn candidate(&self, i: u32, j: u32) -> Option<EdgeFlip> {
        if self.fixed.contains(&edge_key(i, j)) || !self.length.contains_key(&edge_key(i, j)) {
            return None;
        }
        let first = (*self.owner.get(&directed(i, j))?) as usize;
        let second = (*self.owner.get(&directed(j, i))?) as usize;
        let k = third(self.faces[first], i, j);
        let l = third(self.faces[second], i, j);
        if k == l || self.length.contains_key(&edge_key(k, l)) {
            return None;
        }
        let edge = |a: u32, b: u32| self.length.get(&edge_key(a, b)).copied();
        let ij = edge(i, j)?;
        let ik = edge(i, k)?;
        let jk = edge(j, k)?;
        let il = edge(i, l)?;
        let jl = edge(j, l)?;
        if cotangent(ik, jk, ij) + cotangent(il, jl, ij) >= -1.0e-12 {
            return None;
        }
        let xk = (ik * ik - jk * jk + ij * ij) / (2.0 * ij);
        let yk = (ik * ik - xk * xk).max(0.0).sqrt();
        let xl = (il * il - jl * jl + ij * ij) / (2.0 * ij);
        let yl = -(il * il - xl * xl).max(0.0).sqrt();
        let length = (xk - xl).hypot(yk - yl);
        if !length.is_finite() || length <= 0.0 {
            return None;
        }
        Some(EdgeFlip {
            i,
            j,
            k,
            l,
            first,
            second,
            length,
        })
    }

    fn apply(&mut self, flip: EdgeFlip) {
        for (a, b) in [
            (flip.i, flip.j),
            (flip.j, flip.k),
            (flip.k, flip.i),
            (flip.j, flip.i),
            (flip.i, flip.l),
            (flip.l, flip.j),
        ] {
            self.owner.remove(&directed(a, b));
        }
        self.length.remove(&edge_key(flip.i, flip.j));
        self.length.insert(edge_key(flip.k, flip.l), flip.length);
        self.faces[flip.first] = [flip.k, flip.i, flip.l];
        self.faces[flip.second] = [flip.l, flip.j, flip.k];
        for (a, b, face) in [
            (flip.k, flip.i, flip.first),
            (flip.i, flip.l, flip.first),
            (flip.l, flip.k, flip.first),
            (flip.l, flip.j, flip.second),
            (flip.j, flip.k, flip.second),
            (flip.k, flip.l, flip.second),
        ] {
            self.owner.insert(directed(a, b), face as u32);
        }
        for (a, b) in [
            (flip.k, flip.i),
            (flip.i, flip.l),
            (flip.l, flip.j),
            (flip.j, flip.k),
        ] {
            let outer = edge_key(a, b);
            if !self.fixed.contains(&outer) && self.queued.insert(outer) {
                self.queue.push_back((a.min(b), a.max(b)));
            }
        }
    }
}

impl IntrinsicOperator {
    /// Build the cotangent operator of `faces` over vertices `0..vertex_count`.
    /// Every face names three different vertices at three different places.
    #[must_use]
    pub fn new(vertex_count: usize, position: impl Fn(u32) -> DVec3, faces: &[[u32; 3]]) -> Self {
        let mut faces = faces.to_vec();
        let (mut length, mut owner, fixed, mut queue) = Self::edge_table(&faces, &position);
        Self::flip_to_delaunay(&mut faces, &mut length, &mut owner, &fixed, &mut queue);
        let (edge_weight, vertex_area) = Self::face_weights(&faces, &length, vertex_count);
        Self::assemble_topology(&length, &edge_weight, vertex_area, vertex_count)
    }

    fn edge_table(
        faces: &[[u32; 3]],
        position: &impl Fn(u32) -> DVec3,
    ) -> (
        FxHashMap<Edge, f64>,
        FxHashMap<u64, u32>,
        FxHashSet<Edge>,
        VecDeque<(u32, u32)>,
    ) {
        let mut length = FxHashMap::<Edge, f64>::default();
        let mut owner = FxHashMap::<u64, u32>::default();
        let mut fixed = FxHashSet::<Edge>::default();
        let mut queue = VecDeque::<(u32, u32)>::new();
        for (index, face) in faces.iter().enumerate() {
            for corner in 0..3 {
                let (a, b) = (face[corner], face[(corner + 1) % 3]);
                length.entry(edge_key(a, b)).or_insert_with(|| {
                    queue.push_back((a.min(b), a.max(b)));
                    (position(a) - position(b)).length()
                });
                if owner.insert(directed(a, b), index as u32).is_some() {
                    fixed.insert(edge_key(a, b));
                }
            }
        }
        (length, owner, fixed, queue)
    }

    fn flip_to_delaunay(
        faces: &mut [[u32; 3]],
        length: &mut FxHashMap<Edge, f64>,
        owner: &mut FxHashMap<u64, u32>,
        fixed: &FxHashSet<Edge>,
        queue: &mut VecDeque<(u32, u32)>,
    ) {
        let queued = queue
            .iter()
            .map(|&(a, b)| edge_key(a, b))
            .collect::<FxHashSet<_>>();
        let budget = 16 * length.len();
        let mut state = Delaunay {
            faces,
            length,
            owner,
            fixed,
            queue,
            queued,
            budget,
        };
        state.run();
    }

    fn face_weights(
        faces: &[[u32; 3]],
        length: &FxHashMap<Edge, f64>,
        vertex_count: usize,
    ) -> (FxHashMap<Edge, f64>, Vec<f64>) {
        let mut edge_weight = FxHashMap::<Edge, f64>::default();
        let mut vertex_area = vec![0.0; vertex_count];
        for &[a, b, c] in faces {
            let edge = |x: u32, y: u32| length.get(&edge_key(x, y)).copied().unwrap_or(0.0);
            let (ab, bc, ca) = (edge(a, b), edge(b, c), edge(c, a));
            let face_area = triangle_area(ab, bc, ca);
            for vertex in [a, b, c] {
                vertex_area[vertex as usize] += face_area / 3.0;
            }
            if face_area <= 0.0 {
                continue;
            }
            *edge_weight.entry(edge_key(a, b)).or_default() += 0.5 * cotangent(ca, bc, ab);
            *edge_weight.entry(edge_key(b, c)).or_default() += 0.5 * cotangent(ab, ca, bc);
            *edge_weight.entry(edge_key(c, a)).or_default() += 0.5 * cotangent(bc, ab, ca);
        }
        (edge_weight, vertex_area)
    }

    fn assemble_topology(
        length: &FxHashMap<Edge, f64>,
        edge_weight: &FxHashMap<Edge, f64>,
        vertex_area: Vec<f64>,
        vertex_count: usize,
    ) -> Self {
        let mut edges: Vec<Edge> = length.keys().copied().collect();
        edges.sort_unstable();
        let mut row_start = vec![0u32; vertex_count + 1];
        for &edge in &edges {
            let (a, b) = ((edge >> 32) as usize, (edge & 0xffff_ffff) as usize);
            row_start[a + 1] += 1;
            row_start[b + 1] += 1;
        }
        for vertex in 0..vertex_count {
            row_start[vertex + 1] += row_start[vertex];
        }
        let mut cursor = row_start.clone();
        let mut neighbor = vec![0u32; row_start[vertex_count] as usize];
        for &edge in &edges {
            let (a, b) = ((edge >> 32) as u32, (edge & 0xffff_ffff) as u32);
            neighbor[cursor[a as usize] as usize] = b;
            cursor[a as usize] += 1;
            neighbor[cursor[b as usize] as usize] = a;
            cursor[b as usize] += 1;
        }
        let mut weight = Vec::with_capacity(neighbor.len());
        for vertex in 0..vertex_count {
            let start = row_start[vertex] as usize;
            let end = row_start[vertex + 1] as usize;
            let row = &mut neighbor[start..end];
            row.sort_unstable();
            weight.extend(row.iter().map(|&other| {
                edge_weight
                    .get(&edge_key(vertex as u32, other))
                    .copied()
                    .unwrap_or(0.0)
                    .max(0.0)
            }));
        }
        Self {
            row_start,
            neighbor,
            weight,
            vertex_area,
        }
    }

    fn row(&self, vertex: u32) -> std::ops::Range<usize> {
        let vertex = vertex as usize;
        match (self.row_start.get(vertex), self.row_start.get(vertex + 1)) {
            (Some(&start), Some(&end)) => start as usize..end as usize,
            _ => 0..0,
        }
    }

    /// One entry per incident edge of `vertex`, in ascending id order.
    pub fn neighbors(&self, vertex: u32) -> &[u32] {
        &self.neighbor[self.row(vertex)]
    }

    /// Weight of `slot` in `vertex`'s row, or zero when the slot does not exist.
    pub fn weight(&self, vertex: u32, slot: usize) -> f64 {
        self.weight[self.row(vertex)]
            .get(slot)
            .copied()
            .unwrap_or(0.0)
    }

    /// Area of `vertex` in square millimeters, or zero when no face names it.
    pub fn vertex_area(&self, vertex: u32) -> f64 {
        self.vertex_area
            .get(vertex as usize)
            .copied()
            .unwrap_or(0.0)
    }
}
