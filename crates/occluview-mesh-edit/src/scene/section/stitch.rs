//! Stitching and welding of section segments into closed contours.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use glam::DVec3;

use super::kernel::{ContourSide, SectionPolyline, SectionResult, Segment};

/// Quantization cells across the section extent: coordinates round to 1e-6 of the extent.
const WELD_QUANTIZATION: f64 = 1.0e6;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct WeldKey([u64; 3]);

#[derive(Clone, Copy)]
struct WeldGrid {
    origin: DVec3,
    scale: f64,
}

impl WeldGrid {
    fn for_segments(segments: &[Segment]) -> Self {
        let mut low = DVec3::splat(f64::INFINITY);
        let mut high = DVec3::splat(f64::NEG_INFINITY);
        for segment in segments {
            low = low.min(segment.a).min(segment.b);
            high = high.max(segment.a).max(segment.b);
        }
        let extent = (high - low).max_element();
        let scale = if extent.is_finite() && extent > 0.0 {
            WELD_QUANTIZATION / extent
        } else {
            WELD_QUANTIZATION
        };
        Self { origin: low, scale }
    }

    /// Quantize a point to a [`WeldKey`]; `+ 0.0` collapses `-0.0`.
    fn key(self, point: DVec3) -> WeldKey {
        let quant = |value: f64| ((value * self.scale).round() + 0.0).to_bits();
        let relative = point - self.origin;
        WeldKey([quant(relative.x), quant(relative.y), quant(relative.z)])
    }
}

/// Stitch loose segments into ordered polylines, dropping duplicates and degenerate welds.
pub(super) fn stitch(mut segments: Vec<Segment>) -> SectionResult {
    if segments.is_empty() {
        return SectionResult::default();
    }
    segments.sort_by(compare_segments);
    let grid = WeldGrid::for_segments(&segments);
    Stitcher::build(&segments, grid).run()
}

fn compare_segments(a: &Segment, b: &Segment) -> Ordering {
    let (a0, a1) = ordered_ends(a);
    let (b0, b1) = ordered_ends(b);
    cmp_point(a0, b0).then_with(|| cmp_point(a1, b1))
}

fn ordered_ends(segment: &Segment) -> (DVec3, DVec3) {
    if cmp_point(segment.a, segment.b) == Ordering::Greater {
        (segment.b, segment.a)
    } else {
        (segment.a, segment.b)
    }
}

/// Lexicographic total order on coordinates; canonicalizes segment endpoints and polyline order.
pub(super) fn cmp_point(a: DVec3, b: DVec3) -> Ordering {
    a.x.total_cmp(&b.x)
        .then_with(|| a.y.total_cmp(&b.y))
        .then_with(|| a.z.total_cmp(&b.z))
}

struct Stitcher {
    points: Vec<DVec3>,
    incident: Vec<Vec<usize>>,
    seg_nodes: Vec<(usize, usize)>,
    /// Whether each segment runs from its first node to its second one.
    seg_forward: Vec<bool>,
    used: Vec<bool>,
}

impl Stitcher {
    /// Build the node graph; `segments` must already be sorted.
    fn build(segments: &[Segment], grid: WeldGrid) -> Self {
        let mut index: HashMap<WeldKey, usize> = HashMap::new();
        let mut points = Vec::new();
        let mut incident: Vec<Vec<usize>> = Vec::new();
        let mut seg_nodes = Vec::new();
        let mut seg_forward = Vec::new();
        let mut edges = HashSet::new();
        for segment in segments {
            let (first, second) = ordered_ends(segment);
            let a = intern_point(&mut index, &mut points, &mut incident, grid, first);
            let b = intern_point(&mut index, &mut points, &mut incident, grid, second);
            if a == b {
                continue; // sub-weld-scale segment; treat as a point and drop
            }
            if !edges.insert((a.min(b), a.max(b))) {
                continue;
            }
            let seg = seg_nodes.len();
            seg_nodes.push((a, b));
            seg_forward.push(first == segment.a);
            incident[a].push(seg);
            incident[b].push(seg);
        }
        let used = vec![false; seg_nodes.len()];
        Self {
            points,
            incident,
            seg_nodes,
            seg_forward,
            used,
        }
    }

    fn run(mut self) -> SectionResult {
        let mut polylines = Vec::new();
        for node in 0..self.points.len() {
            if self.degree(node) == 2 {
                continue;
            }
            while let Some(seg) = self.first_unused(node) {
                polylines.push(self.walk(node, seg));
            }
        }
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

    fn degree(&self, node: usize) -> usize {
        self.incident[node].len()
    }

    fn other(&self, segment: usize, node: usize) -> usize {
        let (a, b) = self.seg_nodes[segment];
        if a == node { b } else { a }
    }

    fn first_unused(&self, node: usize) -> Option<usize> {
        self.incident[node]
            .iter()
            .copied()
            .find(|seg| !self.used[*seg])
    }

    fn next_unused(&self, node: usize, exclude: usize) -> Option<usize> {
        self.incident[node]
            .iter()
            .copied()
            .find(|seg| *seg != exclude && !self.used[*seg])
    }

    fn walk(&mut self, start: usize, first: usize) -> SectionPolyline {
        let mut path = vec![start];
        let mut current = start;
        let mut seg = first;
        let (mut along, mut against) = (0_usize, 0_usize);
        loop {
            self.used[seg] = true;
            if (self.seg_nodes[seg].0 == current) == self.seg_forward[seg] {
                along += 1;
            } else {
                against += 1;
            }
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
        let material = match along.cmp(&against) {
            Ordering::Greater => Some(ContourSide::Left),
            Ordering::Less => Some(ContourSide::Right),
            Ordering::Equal => None,
        };
        finalize_path(&self.points, &path, material)
    }
}

fn intern_point(
    index: &mut HashMap<WeldKey, usize>,
    points: &mut Vec<DVec3>,
    incident: &mut Vec<Vec<usize>>,
    grid: WeldGrid,
    point: DVec3,
) -> usize {
    let key = grid.key(point);
    if let Some(&id) = index.get(&key) {
        return id;
    }
    let id = points.len();
    points.push(point);
    incident.push(Vec::new());
    index.insert(key, id);
    id
}

fn finalize_path(
    points: &[DVec3],
    path: &[usize],
    material: Option<ContourSide>,
) -> SectionPolyline {
    let closed = path.len() >= 3 && path.first() == path.last();
    let nodes = if closed {
        &path[..path.len() - 1]
    } else {
        path
    };
    let points = nodes.iter().map(|node| points[*node]).collect();
    SectionPolyline {
        points,
        closed,
        material,
    }
}

fn cmp_first_point(a: &SectionPolyline, b: &SectionPolyline) -> Ordering {
    match (a.points.first(), b.points.first()) {
        (Some(pa), Some(pb)) => cmp_point(*pa, *pb),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}
