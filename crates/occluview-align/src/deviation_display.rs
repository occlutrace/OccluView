//! Deviation-map display smoothing: neighbor-averaged copy for rendering, validity unchanged.

use std::sync::atomic::{AtomicU32, Ordering};

use rayon::prelude::*;

use occluview_geometry::coincident_position_key;
use occluview_geometry::surface::{CancelFlag, KeyGroups, Soup};

use crate::{DeviationMap, PointGroups, Validity};

/// Neighbor-averaging passes; each pass reaches one triangle-edge ring farther.
pub const DISPLAY_PASSES: usize = 3;

/// Softened copy of `map` for display; a vertex-count mismatch returns a clone, and
/// `validity` is copied unchanged.
#[must_use]
pub fn display_map(map: &DeviationMap, moving: Soup<'_>) -> DeviationMap {
    display_map_cancellable(map, moving, &CancelFlag::new()).unwrap_or_else(|| map.clone())
}

/// Softened copy of `map`, or `None` when `cancel` fires; a vertex-count mismatch
/// returns a clone and `validity` is copied unchanged.
#[must_use]
pub fn display_map_cancellable(
    map: &DeviationMap,
    moving: Soup<'_>,
    cancel: &CancelFlag,
) -> Option<DeviationMap> {
    display_map_from_points(map, moving, None, cancel)
}

/// [`display_map_cancellable`] welding the points the measurement already found; the result is
/// the same with and without them.
#[must_use]
pub fn display_map_from_points(
    map: &DeviationMap,
    moving: Soup<'_>,
    points: Option<&PointGroups>,
    cancel: &CancelFlag,
) -> Option<DeviationMap> {
    if cancel.is_cancelled() {
        return None;
    }
    let count = moving.vertex_count();
    if map.signed_mm.len() != count || map.validity.len() != count || count == 0 {
        let copy = map.clone();
        return (!cancel.is_cancelled()).then_some(copy);
    }
    let sites = PositionSites::build(moving, map, points, cancel)?;
    let mut shown = sites.values.clone();
    let mut next = shown.clone();
    for _ in 0..DISPLAY_PASSES {
        next.par_iter_mut().enumerate().for_each(|(site, out)| {
            if cancel.is_cancelled() || !sites.measured[site] {
                return;
            }
            let mut sum = f64::from(shown[site]);
            let mut members = 1.0_f64;
            for &other in sites.neighbour_sites(site) {
                let other = other as usize;
                if sites.measured[other] {
                    sum += f64::from(shown[other]);
                    members += 1.0;
                }
            }
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a mean of finite f32 values stays in the f32 range"
            )]
            {
                *out = (sum / members) as f32;
            }
        });
        if cancel.is_cancelled() {
            return None;
        }
        std::mem::swap(&mut shown, &mut next);
    }
    let displayed = DeviationMap {
        signed_mm: map
            .signed_mm
            .par_iter()
            .zip(&sites.vertex_site)
            .zip(&map.validity)
            .map(|((raw, &site), state)| {
                if *state == Validity::Measured && raw.is_finite() {
                    shown[site as usize]
                } else {
                    *raw
                }
            })
            .collect(),
        validity: map.validity.clone(),
    };
    (!cancel.is_cancelled()).then_some(displayed)
}

/// Marks a site without a measured vertex.
const NO_VERTEX: u32 = u32::MAX;

/// Sites whose neighbours one task lists.
const TASK: usize = 1 << 12;

/// Vertices welded by position into sites, and the sites that share a triangle edge.
struct PositionSites {
    vertex_site: Vec<u32>,
    values: Vec<f32>,
    measured: Vec<bool>,
    offsets: Vec<usize>,
    /// Neighbours of every site, ascending by position: the averages are summed in this order.
    edges: Vec<u32>,
}

impl PositionSites {
    fn build(
        moving: Soup<'_>,
        map: &DeviationMap,
        points: Option<&PointGroups>,
        cancel: &CancelFlag,
    ) -> Option<Self> {
        let key = |vertex: usize| {
            let at = vertex * 3;
            coincident_position_key([
                moving.positions[at],
                moving.positions[at + 1],
                moving.positions[at + 2],
            ])
        };
        let cancelled = || cancel.is_cancelled();
        let weld = |count: usize, vertex_of: &(dyn Fn(usize) -> usize + Sync)| {
            KeyGroups::build(
                count,
                |item| Some(key(vertex_of(item)).map(i32::cast_unsigned)),
                cancelled,
            )
            .ok()
            .map(KeyGroups::into_first_and_groups)
        };
        let (first, vertex_site) =
            match points.filter(|points| points.point_of.len() == moving.vertex_count()) {
                // Equal bits give equal keys and points are numbered by their first vertex, so
                // welding the points names the same sites in the same order.
                Some(points) => {
                    let (leaders, site_of) =
                        weld(points.first.len(), &|point| points.first[point] as usize)?;
                    let first: Vec<u32> = leaders
                        .into_par_iter()
                        .map(|point| points.first[point as usize])
                        .collect();
                    let vertex_site: Vec<u32> = points
                        .point_of
                        .par_iter()
                        .map(|&point| site_of[point as usize])
                        .collect();
                    (first, vertex_site)
                }
                None => weld(moving.vertex_count(), &|vertex| vertex)?,
            };
        let (values, measured) = Self::site_values(map, &vertex_site, first.len());
        if cancel.is_cancelled() {
            return None;
        }
        let site_keys: Vec<[i32; 3]> = first
            .par_iter()
            .map(|&vertex| key(vertex as usize))
            .collect();
        let corners = SiteCorners::build(moving.indices, &vertex_site, first.len(), cancel)?;
        let (offsets, edges) = corners.neighbours(&site_keys, cancel)?;
        Some(Self {
            vertex_site,
            values,
            measured,
            offsets,
            edges,
        })
    }

    /// The value of the first measured vertex at every site, and whether there is one.
    fn site_values(map: &DeviationMap, vertex_site: &[u32], sites: usize) -> (Vec<f32>, Vec<bool>) {
        let speaker: Vec<AtomicU32> = (0..sites)
            .into_par_iter()
            .map(|_| AtomicU32::new(NO_VERTEX))
            .collect();
        (0u32..NO_VERTEX)
            .into_par_iter()
            .zip(vertex_site)
            .zip(map.signed_mm.par_iter().zip(&map.validity))
            .for_each(|((vertex, &site), (value, state))| {
                if *state == Validity::Measured && value.is_finite() {
                    speaker[site as usize].fetch_min(vertex, Ordering::Relaxed);
                }
            });
        speaker
            .into_par_iter()
            .map(|vertex| match vertex.into_inner() {
                NO_VERTEX => (0.0, false),
                vertex => (map.signed_mm[vertex as usize], true),
            })
            .unzip()
    }

    fn neighbour_sites(&self, site: usize) -> &[u32] {
        &self.edges[self.offsets[site]..self.offsets[site + 1]]
    }
}

/// Triangle corners filed under the site they stand on, in no set order within a site.
struct SiteCorners<'a> {
    indices: &'a [u32],
    vertex_site: &'a [u32],
    starts: Vec<usize>,
    corners: Vec<AtomicU32>,
}

impl<'a> SiteCorners<'a> {
    fn build(
        indices: &'a [u32],
        vertex_site: &'a [u32],
        sites: usize,
        cancel: &CancelFlag,
    ) -> Option<Self> {
        let indices = indices.as_chunks::<3>().0.as_flattened();
        let corner_total = u32::try_from(indices.len()).ok()?;
        let zeros = |count: usize| -> Vec<AtomicU32> {
            (0..count)
                .into_par_iter()
                .map(|_| AtomicU32::new(0))
                .collect()
        };
        let site_of = |vertex: u32| vertex_site.get(vertex as usize).map(|&site| site as usize);
        let left = zeros(sites);
        indices.par_iter().for_each(|&vertex| {
            if let Some(site) = site_of(vertex) {
                left[site].fetch_add(1, Ordering::Relaxed);
            }
        });
        if cancel.is_cancelled() {
            return None;
        }
        let mut starts = Vec::with_capacity(sites + 1);
        let mut total = 0;
        starts.push(total);
        for count in &left {
            total += count.load(Ordering::Relaxed) as usize;
            starts.push(total);
        }
        let corners = zeros(total);
        (0..corner_total)
            .into_par_iter()
            .zip(indices)
            .for_each(|(corner, &vertex)| {
                if let Some(site) = site_of(vertex) {
                    let place = left[site].fetch_sub(1, Ordering::Relaxed) as usize - 1;
                    corners[starts[site] + place].store(corner, Ordering::Relaxed);
                }
            });
        (!cancel.is_cancelled()).then_some(Self {
            indices,
            vertex_site,
            starts,
            corners,
        })
    }

    /// Other sites on the triangles at `site`, each once and ascending by position.
    fn list_neighbours(&self, site: usize, site_keys: &[[i32; 3]], found: &mut Vec<u32>) {
        found.clear();
        for corner in &self.corners[self.starts[site]..self.starts[site + 1]] {
            let corner = corner.load(Ordering::Relaxed) as usize;
            let first = corner - corner % 3;
            for step in 1..3 {
                let other = self.indices[first + (corner + step) % 3] as usize;
                if let Some(&other) = self.vertex_site.get(other)
                    && other as usize != site
                {
                    found.push(other);
                }
            }
        }
        // Two sites never share a key, so equal neighbours end up side by side.
        found.sort_unstable_by_key(|&other| site_keys[other as usize]);
        found.dedup();
    }

    /// Where the neighbours of every site start, and the neighbours.
    fn neighbours(
        &self,
        site_keys: &[[i32; 3]],
        cancel: &CancelFlag,
    ) -> Option<(Vec<usize>, Vec<u32>)> {
        let sites = site_keys.len();
        let lists: Vec<(Vec<usize>, Vec<u32>)> = (0..sites.div_ceil(TASK))
            .into_par_iter()
            .map(|task| {
                let (mut lengths, mut edges, mut found) = (Vec::new(), Vec::new(), Vec::new());
                if !cancel.is_cancelled() {
                    for site in task * TASK..((task + 1) * TASK).min(sites) {
                        self.list_neighbours(site, site_keys, &mut found);
                        lengths.push(found.len());
                        edges.extend_from_slice(&found);
                    }
                }
                (lengths, edges)
            })
            .collect();
        if cancel.is_cancelled() {
            return None;
        }
        let mut offsets = Vec::with_capacity(sites + 1);
        let mut edges = Vec::with_capacity(lists.iter().map(|(_, edges)| edges.len()).sum());
        let mut end = 0;
        offsets.push(end);
        for (lengths, listed) in lists {
            for length in lengths {
                end += length;
                offsets.push(end);
            }
            edges.extend_from_slice(&listed);
        }
        Some((offsets, edges))
    }
}

#[cfg(test)]
mod tests;
