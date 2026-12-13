use super::kernel::{SectionPolyline, SectionResult, Segment};
use glam::DVec3;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// Stitching grid step is `1.0 / WELD_SCALE` in caller coordinate units.
const WELD_SCALE: f64 = 1.0e6;

/// Quantized endpoint key for welding coincident segment endpoints.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct WeldKey([u64; 3]);

/// Quantize a point to a [`WeldKey`]. `+ 0.0` collapses `-0.0` to `0.0`.
fn weld_key(point: DVec3) -> WeldKey {
    let quant = |value: f64| ((value * WELD_SCALE).round() + 0.0).to_bits();
    WeldKey([quant(point.x), quant(point.y), quant(point.z)])
}

/// Stitch loose segments into deterministically ordered polylines.
pub(super) fn stitch(mut segments: Vec<Segment>) -> SectionResult {
    if segments.is_empty() {
        return SectionResult::default();
    }
    segments.sort_by(compare_segments);
    Stitcher::build(&segments).run()
}

/// Total order over segment endpoints, so stitching does not depend on triangle order.
fn compare_segments(a: &Segment, b: &Segment) -> Ordering {
    let (a0, a1) = ordered_ends(a);
    let (b0, b1) = ordered_ends(b);
    cmp_point(a0, b0).then_with(|| cmp_point(a1, b1))
}

/// A segment's endpoints in canonical (sorted) order.
fn ordered_ends(segment: &Segment) -> (DVec3, DVec3) {
    if cmp_point(segment.a, segment.b) == Ordering::Greater {
        (segment.b, segment.a)
    } else {
        (segment.a, segment.b)
    }
}

/// Deterministic total order over points using `f64::total_cmp` per axis.
pub(super) fn cmp_point(a: DVec3, b: DVec3) -> Ordering {
    a.x.total_cmp(&b.x)
        .then_with(|| a.y.total_cmp(&b.y))
        .then_with(|| a.z.total_cmp(&b.z))
}

/// Graph walker that turns welded segments into polylines.
struct Stitcher {
    points: Vec<DVec3>,
    /// Segment indices incident to each node.
    incident: Vec<Vec<usize>>,
    seg_nodes: Vec<(usize, usize)>,
    /// Whether each live segment has been consumed by a walk.
    used: Vec<bool>,
}

impl Stitcher {
    /// Build the node graph from canonically sorted segments.
    fn build(segments: &[Segment]) -> Self {
        let mut index: HashMap<WeldKey, usize> = HashMap::new();
        let mut points = Vec::new();
        let mut incident: Vec<Vec<usize>> = Vec::new();
        let mut seg_nodes = Vec::new();
        let mut edges = HashSet::new();
        for segment in segments {
            let (first, second) = ordered_ends(segment);
            let a = intern_point(&mut index, &mut points, &mut incident, first);
            let b = intern_point(&mut index, &mut points, &mut incident, second);
            if a == b {
                continue; // sub-weld-scale segment; treat as a point and drop
            }
            if !edges.insert((a.min(b), a.max(b))) {
                continue;
            }
            let seg = seg_nodes.len();
            seg_nodes.push((a, b));
            incident[a].push(seg);
            incident[b].push(seg);
        }
        let used = vec![false; seg_nodes.len()];
        Self {
            points,
            incident,
            seg_nodes,
            used,
        }
    }

    /// Walk every polyline and return them in deterministic order.
    fn run(mut self) -> SectionResult {
        let mut polylines = Vec::new();
        // Pass 1: start at endpoints and non-manifold junctions (degree != 2).
        for node in 0..self.points.len() {
            if self.degree(node) == 2 {
                continue;
            }
            while let Some(seg) = self.first_unused(node) {
                polylines.push(self.walk(node, seg));
            }
        }
        // Pass 2: any remaining segments belong to pure loops (all degree 2).
        for seg in 0..self.seg_nodes.len() {
            if self.used[seg] {
                continue;
            }
            let (start, _) = self.seg_nodes[seg];
            polylines.push(self.walk(start, seg));
        }
        polylines.sort_by(cmp_first_point);
        SectionResult { polylines }
    }

    /// Number of segments incident to `node`.
    fn degree(&self, node: usize) -> usize {
        self.incident[node].len()
    }

    /// The node at the far end of `segment` from `node`.
    fn other(&self, segment: usize, node: usize) -> usize {
        let (a, b) = self.seg_nodes[segment];
        if a == node {
            b
        } else {
            a
        }
    }

    /// First unused segment incident to `node`.
    fn first_unused(&self, node: usize) -> Option<usize> {
        self.incident[node]
            .iter()
            .copied()
            .find(|seg| !self.used[*seg])
    }

    /// First unused segment incident to `node`, other than `exclude`.
    fn next_unused(&self, node: usize, exclude: usize) -> Option<usize> {
        self.incident[node]
            .iter()
            .copied()
            .find(|seg| *seg != exclude && !self.used[*seg])
    }

    /// Walk from `start` along `first`, following clean degree-2 pass-throughs.
    fn walk(&mut self, start: usize, first: usize) -> SectionPolyline {
        let mut path = vec![start];
        let mut current = start;
        let mut seg = first;
        loop {
            self.used[seg] = true;
            let next = self.other(seg, current);
            path.push(next);
            current = next;
            if self.degree(current) != 2 {
                break;
            }
            match self.next_unused(current, seg) {
                Some(next_seg) => seg = next_seg,
                None => break,
            }
        }
        finalize_path(&self.points, &path)
    }
}

/// Intern a point to a node id, creating it on first sight.
fn intern_point(
    index: &mut HashMap<WeldKey, usize>,
    points: &mut Vec<DVec3>,
    incident: &mut Vec<Vec<usize>>,
    point: DVec3,
) -> usize {
    let key = weld_key(point);
    if let Some(&id) = index.get(&key) {
        return id;
    }
    let id = points.len();
    points.push(point);
    incident.push(Vec::new());
    index.insert(key, id);
    id
}

/// Convert a node path to a polyline, dropping the repeated closing node.
fn finalize_path(points: &[DVec3], path: &[usize]) -> SectionPolyline {
    let closed = path.len() >= 3 && path.first() == path.last();
    let nodes = if closed {
        &path[..path.len() - 1]
    } else {
        path
    };
    let points = nodes.iter().map(|node| points[*node]).collect();
    SectionPolyline { points, closed }
}

/// Order polylines by their first point (empty polylines sort last).
fn cmp_first_point(a: &SectionPolyline, b: &SectionPolyline) -> Ordering {
    match (a.points.first(), b.points.first()) {
        (Some(pa), Some(pb)) => cmp_point(*pa, *pb),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}
