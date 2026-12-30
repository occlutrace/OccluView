//! Lazy triangle BVH for mesh-local ray picking and refit.

#![allow(
    clippy::cast_possible_truncation,
    clippy::many_single_char_names,
    reason = "triangle ordinals fit u32 and ray-math notation uses a/b/c and u/v"
)]

use glam::{DVec3, Vec3};
use rayon::prelude::*;

use crate::bbox::normalized_direction;

use super::{LiveRayPick, Vertex};

const MAX_TRIANGLES_PER_LEAF: usize = 8;

const MAX_TRAVERSAL_DEPTH: usize = 64;

/// Most nodes a tree over `triangle_count` triangles can have: a node is halved only above
/// eight triangles, so every leaf of a split tree holds four or more.
fn node_limit(triangle_count: usize) -> usize {
    (triangle_count / 2).max(1)
}

pub(super) struct BvhHit {
    pub(super) triangle_index: usize,
    pub(super) point: Vec3,
    pub(super) distance: f32,
}

#[derive(Clone, Copy)]
pub(super) struct DirtyVertexRay<'a> {
    pub(super) query: LiveRayPick<'a>,
    pub(super) indices: &'a [u32],
}

#[derive(Clone, Copy)]
pub(super) struct PickRay<'a> {
    pub(super) vertices: &'a [Vertex],
    pub(super) indices: &'a [u32],
    pub(super) origin: Vec3,
    pub(super) direction: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    min: Vec3,
    max: Vec3,
    left_or_start: u32,
    right_or_count: u32,
    is_leaf: bool,
}

#[derive(Clone, Debug)]
pub(super) struct TriangleBvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

/// Upward links of a tree, so that a moved triangle updates only the boxes above it.
#[derive(Debug)]
pub(super) struct BvhLinks {
    parents: Vec<u32>,
    /// Lowest triangle ordinal of the tree.
    first: usize,
    /// Leaf of each triangle, indexed by its ordinal minus `first`.
    leaf_of: Vec<u32>,
    /// Scratch flags, all clear between calls.
    marked: Vec<bool>,
}

impl TriangleBvh {
    pub(super) fn estimated_memory_bytes(&self) -> u64 {
        let node_bytes = self.nodes.capacity().saturating_mul(size_of::<Node>());
        let order_bytes = self.order.capacity().saturating_mul(size_of::<u32>());
        u64::try_from(node_bytes.saturating_add(order_bytes)).unwrap_or(u64::MAX)
    }

    pub(super) fn peak_memory_bytes_for_triangles(triangle_count: usize) -> u64 {
        let node_bytes = node_limit(triangle_count).saturating_mul(size_of::<Node>());
        let order_bytes = triangle_count.saturating_mul(size_of::<u32>());
        let bounds_bytes = triangle_count.saturating_mul(size_of::<TriangleBounds>());
        u64::try_from(node_bytes)
            .unwrap_or(u64::MAX)
            .saturating_add(u64::try_from(order_bytes).unwrap_or(u64::MAX))
            .saturating_add(u64::try_from(bounds_bytes).unwrap_or(u64::MAX))
    }

    /// Builds over `vertices` and `indices`; a trailing partial triangle is ignored. Panics on an
    /// out-of-range index.
    pub(super) fn build(vertices: &[Vertex], indices: &[u32]) -> Self {
        let triangle_count = indices.len() / 3;
        let bounds: Vec<TriangleBounds> = (0..triangle_count)
            .into_par_iter()
            .map(|triangle| {
                let base = triangle * 3;
                let a = vertex_position(vertices, indices[base]);
                let b = vertex_position(vertices, indices[base + 1]);
                let c = vertex_position(vertices, indices[base + 2]);
                let centroid = ((a.as_dvec3() + b.as_dvec3() + c.as_dvec3()) / 3.0).as_vec3();
                TriangleBounds {
                    min: a.min(b).min(c),
                    max: a.max(b).max(c),
                    centroid,
                }
            })
            .collect();

        let mut order: Vec<u32> = (0..triangle_count as u32).collect();
        let mut nodes: Vec<Node> = Vec::with_capacity(node_limit(triangle_count));
        if triangle_count > 0 {
            build_recursive(&mut nodes, &mut order, &bounds, 0, triangle_count);
        }
        Self { nodes, order }
    }

    /// Recomputes node bounds; `indices` must match the build list. Panics on an out-of-range
    /// corner index.
    pub(super) fn refit(&mut self, vertices: &[Vertex], indices: &[u32]) {
        for node_index in (0..self.nodes.len()).rev() {
            self.refit_node(node_index, vertices, indices);
        }
    }

    /// Children must be current: they sit after their parent in `nodes`.
    fn refit_node(&mut self, node_index: usize, vertices: &[Vertex], indices: &[u32]) {
        let node = self.nodes[node_index];
        let (min, max) = if node.is_leaf {
            let start = node.left_or_start as usize;
            let end = start + node.right_or_count as usize;
            let mut bounds: Option<(Vec3, Vec3)> = None;
            for &triangle in &self.order[start..end] {
                let base = triangle as usize * 3;
                let Some(corners) = indices.get(base..base + 3) else {
                    continue;
                };
                let a = vertex_position(vertices, corners[0]);
                let b = vertex_position(vertices, corners[1]);
                let c = vertex_position(vertices, corners[2]);
                let triangle_min = a.min(b).min(c);
                let triangle_max = a.max(b).max(c);
                bounds = Some(match bounds {
                    Some((min, max)) => (min.min(triangle_min), max.max(triangle_max)),
                    None => (triangle_min, triangle_max),
                });
            }
            bounds.unwrap_or((Vec3::ZERO, Vec3::ZERO))
        } else {
            let left = self.nodes[node.left_or_start as usize];
            let right = self.nodes[node.right_or_count as usize];
            (left.min.min(right.min), left.max.max(right.max))
        };
        self.nodes[node_index].min = min;
        self.nodes[node_index].max = max;
    }

    /// Build over the triangles of `indices` from ordinal `first` on; hits keep the ordinals of
    /// the whole list. Panics on an out-of-range index.
    pub(super) fn build_tail(vertices: &[Vertex], indices: &[u32], first: usize) -> Self {
        let mut tail = Self::build(vertices, &indices[first * 3..]);
        for triangle in &mut tail.order {
            *triangle += first as u32;
        }
        tail
    }

    pub(super) fn triangle_count(&self) -> usize {
        self.order.len()
    }

    /// Links for a tree whose lowest triangle ordinal is `first`.
    pub(super) fn links(&self, first: usize) -> BvhLinks {
        let mut parents = vec![0u32; self.nodes.len()];
        let mut leaf_of = vec![0u32; self.order.len()];
        for (node_index, node) in self.nodes.iter().enumerate() {
            if node.is_leaf {
                let start = node.left_or_start as usize;
                let end = start + node.right_or_count as usize;
                for &triangle in &self.order[start..end] {
                    leaf_of[triangle as usize - first] = node_index as u32;
                }
            } else {
                parents[node.left_or_start as usize] = node_index as u32;
                parents[node.right_or_count as usize] = node_index as u32;
            }
        }
        BvhLinks {
            parents,
            first,
            leaf_of,
            marked: vec![false; self.nodes.len()],
        }
    }

    /// Update the boxes above `triangles`; ordinals outside this tree are ignored. Cost follows
    /// the number of triangles given, not the size of the tree.
    pub(super) fn refit_triangles(
        &mut self,
        links: &mut BvhLinks,
        vertices: &[Vertex],
        indices: &[u32],
        triangles: &[usize],
    ) {
        let mut stale: Vec<u32> = Vec::new();
        for &triangle in triangles {
            let Some(&leaf) = triangle
                .checked_sub(links.first)
                .and_then(|slot| links.leaf_of.get(slot))
            else {
                continue;
            };
            let mut node = leaf;
            while !links.marked[node as usize] {
                links.marked[node as usize] = true;
                stale.push(node);
                if node == 0 {
                    break;
                }
                node = links.parents[node as usize];
            }
        }
        stale.sort_unstable_by(|a, b| b.cmp(a));
        for node in stale {
            self.refit_node(node as usize, vertices, indices);
            links.marked[node as usize] = false;
        }
    }

    /// One tree over both triangle sets, under a new root.
    pub(super) fn joined(&self, other: Option<&Self>) -> Self {
        let Some(other) = other.filter(|other| !other.nodes.is_empty()) else {
            return self.clone();
        };
        if self.nodes.is_empty() {
            return other.clone();
        }
        let first_root = 1u32;
        let second_root = first_root + self.nodes.len() as u32;
        let order_shift = self.order.len() as u32;
        let (a, b) = (self.nodes[0], other.nodes[0]);
        let mut nodes = Vec::with_capacity(1 + self.nodes.len() + other.nodes.len());
        nodes.push(Node {
            min: a.min.min(b.min),
            max: a.max.max(b.max),
            left_or_start: first_root,
            right_or_count: second_root,
            is_leaf: false,
        });
        nodes.extend(self.nodes.iter().map(|&node| {
            let mut node = node;
            if !node.is_leaf {
                node.left_or_start += first_root;
                node.right_or_count += first_root;
            }
            node
        }));
        nodes.extend(other.nodes.iter().map(|&node| {
            let mut node = node;
            if node.is_leaf {
                node.left_or_start += order_shift;
            } else {
                node.left_or_start += second_root;
                node.right_or_count += second_root;
            }
            node
        }));
        let mut order = Vec::with_capacity(self.order.len() + other.order.len());
        order.extend_from_slice(&self.order);
        order.extend_from_slice(&other.order);
        Self { nodes, order }
    }

    pub(super) fn pick<K>(&self, ray: PickRay<'_>, keep: K) -> Option<BvhHit>
    where
        K: Fn(Vec3) -> bool,
    {
        self.pick_unchanged(
            DirtyVertexRay {
                indices: ray.indices,
                query: LiveRayPick::new(ray.vertices, &[], ray.origin, ray.direction),
            },
            keep,
        )
    }

    fn pick_unchanged<K>(&self, ray: DirtyVertexRay<'_>, keep: K) -> Option<BvhHit>
    where
        K: Fn(Vec3) -> bool,
    {
        let direction = normalized_direction(ray.query.direction)?;
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = DVec3::new(
            reciprocal(direction.x),
            reciprocal(direction.y),
            reciprocal(direction.z),
        );

        let mut best: Option<BvhHit> = None;
        let mut stack = [0u32; MAX_TRAVERSAL_DEPTH];
        let mut depth = 1usize;
        stack[0] = 0;
        while depth > 0 {
            depth -= 1;
            let node = self.nodes[stack[depth] as usize];
            let Some(entry) = ray_box_entry(ray.query.origin, inv_dir, node.min, node.max) else {
                continue;
            };
            if best
                .as_ref()
                .is_some_and(|hit| entry > f64::from(hit.distance))
            {
                continue;
            }
            if node.is_leaf {
                let start = node.left_or_start as usize;
                let end = start + node.right_or_count as usize;
                for &triangle in &self.order[start..end] {
                    if ray
                        .query
                        .dirty_triangles
                        .binary_search(&(triangle as usize))
                        .is_ok()
                    {
                        continue;
                    }
                    let Some((distance, point)) = hit_triangle(
                        ray.query.vertices,
                        ray.indices,
                        triangle as usize,
                        ray.query.origin,
                        direction,
                    ) else {
                        continue;
                    };
                    let nearer = best.as_ref().is_none_or(|hit| distance < hit.distance);
                    if nearer && keep(point) {
                        best = Some(BvhHit {
                            triangle_index: triangle as usize,
                            point,
                            distance,
                        });
                    }
                }
            } else if depth + 2 <= stack.len() {
                stack[depth] = node.left_or_start;
                stack[depth + 1] = node.right_or_count;
                depth += 2;
            }
        }
        best
    }

    pub(super) fn pick_with_dirty_vertices<K>(
        &self,
        ray: DirtyVertexRay<'_>,
        keep: K,
    ) -> Option<BvhHit>
    where
        K: Fn(Vec3) -> bool,
    {
        let mut best = self.pick_unchanged(ray, &keep);
        let Some(direction) = normalized_direction(ray.query.direction) else {
            return best;
        };
        for &triangle in ray.query.dirty_triangles {
            let Some((distance, point)) = hit_triangle(
                ray.query.vertices,
                ray.indices,
                triangle,
                ray.query.origin,
                direction,
            ) else {
                continue;
            };
            if keep(point) && best.as_ref().is_none_or(|hit| distance < hit.distance) {
                best = Some(BvhHit {
                    triangle_index: triangle,
                    point,
                    distance,
                });
            }
        }
        best
    }
}

fn hit_triangle(
    vertices: &[Vertex],
    indices: &[u32],
    triangle: usize,
    origin: Vec3,
    direction: Vec3,
) -> Option<(f32, Vec3)> {
    let base = triangle.checked_mul(3)?;
    let end = base.checked_add(3)?;
    let corners = indices.get(base..end)?;
    if corners
        .iter()
        .any(|&vertex| vertex as usize >= vertices.len())
    {
        return None;
    }
    let a = vertex_position(vertices, corners[0]);
    let b = vertex_position(vertices, corners[1]);
    let c = vertex_position(vertices, corners[2]);
    ray_triangle(origin, direction, a, b, c)
}

struct TriangleBounds {
    min: Vec3,
    max: Vec3,
    centroid: Vec3,
}

fn build_recursive(
    nodes: &mut Vec<Node>,
    order: &mut [u32],
    bounds: &[TriangleBounds],
    start: usize,
    end: usize,
) -> u32 {
    let node_index = nodes.len() as u32;
    nodes.push(Node {
        min: Vec3::ZERO,
        max: Vec3::ZERO,
        left_or_start: 0,
        right_or_count: 0,
        is_leaf: true,
    });

    let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let (mut cmin, mut cmax) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for &triangle in &order[start..end] {
        let tri = &bounds[triangle as usize];
        min = min.min(tri.min);
        max = max.max(tri.max);
        cmin = cmin.min(tri.centroid);
        cmax = cmax.max(tri.centroid);
    }

    let count = end - start;
    if count <= MAX_TRIANGLES_PER_LEAF {
        nodes[node_index as usize] = Node {
            min,
            max,
            left_or_start: start as u32,
            right_or_count: count as u32,
            is_leaf: true,
        };
        return node_index;
    }

    let extent = cmax - cmin;
    let axis = if extent.x >= extent.y && extent.x >= extent.z {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };
    let median = start + count / 2;
    order[start..end].select_nth_unstable_by(count / 2, |&l, &r| {
        bounds[l as usize].centroid[axis].total_cmp(&bounds[r as usize].centroid[axis])
    });

    let left = build_recursive(nodes, order, bounds, start, median);
    let right = build_recursive(nodes, order, bounds, median, end);
    nodes[node_index as usize] = Node {
        min,
        max,
        left_or_start: left,
        right_or_count: right,
        is_leaf: false,
    };
    node_index
}

fn vertex_position(vertices: &[Vertex], raw: u32) -> Vec3 {
    Vec3::from_array(vertices[raw as usize].position)
}

/// `1 / value`, or infinity for a zero of either sign.
fn reciprocal(value: f32) -> f64 {
    if value == 0.0 {
        f64::INFINITY
    } else {
        1.0 / f64::from(value)
    }
}

fn ray_box_entry(origin: Vec3, inv_dir: DVec3, min: Vec3, max: Vec3) -> Option<f64> {
    let origin = origin.as_dvec3();
    let (min, max) = (min.as_dvec3(), max.as_dvec3());
    let mut enter = f64::NEG_INFINITY;
    let mut exit = f64::INFINITY;
    for axis in 0..3 {
        if inv_dir[axis].is_infinite() {
            // The ray runs along this slab: it is inside it everywhere, borders included, or
            // nowhere.
            if origin[axis] < min[axis] || origin[axis] > max[axis] {
                return None;
            }
            continue;
        }
        let near = (min[axis] - origin[axis]) * inv_dir[axis];
        let far = (max[axis] - origin[axis]) * inv_dir[axis];
        enter = enter.max(near.min(far));
        exit = exit.min(near.max(far));
    }
    // Three rounded operations bound each slab parameter; the slack keeps the box from
    // refusing a ray the triangle test accepts on the box border.
    let slack = 4.0 * f64::EPSILON * enter.abs().max(exit.abs());
    (exit + slack >= enter.max(0.0)).then(|| (enter - slack).max(0.0))
}

fn ray_triangle(origin: Vec3, direction: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, Vec3)> {
    const EPSILON: f64 = 1e-6;
    let origin = origin.as_dvec3();
    let direction = direction.as_dvec3();
    let a = a.as_dvec3();
    let edge0 = b.as_dvec3() - a;
    let edge1 = c.as_dvec3() - a;
    let determinant_cross = direction.cross(edge1);
    let determinant = edge0.dot(determinant_cross);
    let edge_scale = edge0.length() * edge1.length();
    if !determinant.is_finite() || determinant.abs() <= EPSILON * edge_scale {
        return None;
    }
    let inv_determinant = 1.0_f64 / determinant;
    let origin_to_a = origin - a;
    let u = origin_to_a.dot(determinant_cross) * inv_determinant;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let barycentric_cross = origin_to_a.cross(edge0);
    let v = direction.dot(barycentric_cross) * inv_determinant;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let distance = edge1.dot(barycentric_cross) * inv_determinant;
    if distance <= 0.0 || !distance.is_finite() || distance > f64::from(f32::MAX) {
        return None;
    }
    let point = origin + direction * distance;
    let point = point.to_array();
    if point
        .iter()
        .any(|value| !value.is_finite() || value.abs() > f64::from(f32::MAX))
    {
        return None;
    }
    let distance = distance as f32;
    if distance <= 0.0 {
        return None;
    }
    Some((distance, Vec3::from_array(point.map(|value| value as f32))))
}

#[cfg(test)]
mod tests;
