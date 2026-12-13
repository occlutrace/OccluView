use super::*;

fn test_ray_triangle(
    triangle: u32,
    verts: &[f32],
    tris: &[u32],
    marks: &mut [u32],
    test_epoch: u32,
    orig: DVec3,
    dir: DVec3,
    constraints: SculptRayConstraints<'_>,
    best: &mut Option<(f64, u32)>,
) {
    let mark = &mut marks[triangle as usize];
    if *mark == test_epoch {
        return;
    }
    *mark = test_epoch;
    let offset = triangle as usize * 3;
    let vertex = |index: u32| {
        let offset = index as usize * 3;
        DVec3::new(
            verts[offset] as f64,
            verts[offset + 1] as f64,
            verts[offset + 2] as f64,
        )
    };
    let (a, b, c) = (
        vertex(tris[offset]),
        vertex(tris[offset + 1]),
        vertex(tris[offset + 2]),
    );
    let Some(hit_t) = ray_triangle(orig, dir, a, b, c) else {
        return;
    };
    if hit_t < constraints.near
        || hit_t > constraints.far
        || !constraints.contains(orig + dir * hit_t)
    {
        return;
    }
    // Exact equal-distance hits are resolved by dense triangle id, regardless
    // of bucket visitation or topology-history insertion order.
    if best.is_none_or(|(best_t, best_triangle)| {
        hit_t < best_t || (hit_t == best_t && triangle < best_triangle)
    }) {
        *best = Some((hit_t, triangle));
    }
}


impl SculptSession {
    /// Raycast the current deformed surface (3D-DDA through the triangle
    /// buckets). Returns the hit point and a shading normal: corner normals
    /// blended where they agree with the face normal, else the face normal.
    /// Both winding sides hit (the ray decides the brush anchor, frontface
    /// culling is per-vertex). Exact hit-distance ties select the lower live
    /// triangle id.
    pub fn raycast(&mut self, orig: DVec3, dir: DVec3) -> Option<(DVec3, DVec3)> {
        self.raycast_visible(orig, dir, SculptRayConstraints::default())
    }

    /// Like [`Self::raycast`], restricted to a camera interval and halfspaces.
    /// Its normal is the split display normal; brush path continuity uses the
    /// welded-normal picker below.
    pub fn raycast_visible(
        &mut self,
        orig: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
    ) -> Option<(DVec3, DVec3)> {
        self.raycast_visible_with_normal(orig, dir, constraints, false)
    }

    pub(in crate::sculpt_session) fn raycast_visible_for_brush(
        &mut self,
        orig: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
    ) -> Option<(DVec3, DVec3)> {
        self.raycast_visible_with_normal(orig, dir, constraints, true)
    }

    fn raycast_visible_with_normal(
        &mut self,
        orig: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
        brush_normal: bool,
    ) -> Option<(DVec3, DVec3)> {
        match self.raycast_visible_with_normal_inner(
            orig,
            dir,
            constraints,
            brush_normal,
            &NoCancellation,
        ) {
            Ok(hit) => hit,
            Err(never) => match never {},
        }
    }

    pub(super) fn raycast_visible_for_brush_with_cancel<C: Cancellation>(
        &mut self,
        orig: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
        cancel: &C,
    ) -> Result<Option<(DVec3, DVec3)>, C::Error> {
        self.raycast_visible_with_normal_inner(orig, dir, constraints, true, cancel)
    }

    #[allow(clippy::too_many_lines)]
    fn raycast_visible_with_normal_inner<C: Cancellation>(
        &mut self,
        orig: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
        brush_normal: bool,
        cancel: &C,
    ) -> Result<Option<(DVec3, DVec3)>, C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        self.hit_triangle = None;
        if !constraints.valid(orig, dir) {
            return Ok(None);
        }
        let dir = dir.normalize_or_zero();
        let cell = self.rays.cell_size_mm;
        let lo = self.rays.origin_mm;
        let (min_cell, max_cell) = (self.rays.min_cell, self.rays.max_cell);
        let min_cell = (
            i64::from(min_cell.0),
            i64::from(min_cell.1),
            i64::from(min_cell.2),
        );
        let max_cell = (
            i64::from(max_cell.0),
            i64::from(max_cell.1),
            i64::from(max_cell.2),
        );
        self.ray_test_epoch = self.ray_test_epoch.wrapping_add(1);
        if self.ray_test_epoch == 0 {
            self.ray_test_marks.fill(0);
            self.ray_test_epoch = 1;
        }
        let test_epoch = self.ray_test_epoch;
        let verts = &self.verts;
        let tris = &self.tris;
        let mut best: Option<(f64, u32)> = None;
        // Broad and unrepresentable triangle spans are tested even when the
        // regular-grid slab misses. All tests share the same ray, camera and
        // clipping predicates and use a dense id tie-break below.
        for &triangle in &self.rays.spilled_triangles {
            ensure_not_cancelled(cancel, CancelCheckpoint::Raycast)?;
            test_ray_triangle(
                triangle,
                verts,
                tris,
                &mut self.ray_test_marks,
                test_epoch,
                orig,
                dir,
                constraints,
                &mut best,
            );
        }

        let mut exact_fallback = false;
        if !self.rays.cell_triangles.is_empty() {
            // The grid bounds grow with the geometry while cell indices remain
            // relative to its fixed origin `lo`, also the bucket key base.
            let box_lo = DVec3::new(
                lo.x + min_cell.0 as f64 * cell,
                lo.y + min_cell.1 as f64 * cell,
                lo.z + min_cell.2 as f64 * cell,
            );
            let hi = DVec3::new(
                lo.x + (max_cell.0 + 1) as f64 * cell,
                lo.y + (max_cell.1 + 1) as f64 * cell,
                lo.z + (max_cell.2 + 1) as f64 * cell,
            );
            let mut t0 = constraints.near;
            let mut t1 = constraints.far;
            let mut intersects_grid = true;
            for k in 0..3 {
                let (o, d, l, h) = match k {
                    0 => (orig.x, dir.x, box_lo.x, hi.x),
                    1 => (orig.y, dir.y, box_lo.y, hi.y),
                    _ => (orig.z, dir.z, box_lo.z, hi.z),
                };
                if d.abs() < 1e-12 {
                    if o < l || o > h {
                        intersects_grid = false;
                        break;
                    }
                } else {
                    let (a, b) = ((l - o) / d, (h - o) / d);
                    t0 = t0.max(a.min(b));
                    t1 = t1.min(a.max(b));
                }
            }
            if t0 > t1 {
                intersects_grid = false;
            }
            if intersects_grid {
                let start = orig + (dir * (t0 + 1e-9));
                let mut cx = ((start.x - lo.x) / cell).floor() as i64;
                let mut cy = ((start.y - lo.y) / cell).floor() as i64;
                let mut cz = ((start.z - lo.z) / cell).floor() as i64;
                let step = (
                    if dir.x > 0.0 { 1i64 } else { -1 },
                    if dir.y > 0.0 { 1i64 } else { -1 },
                    if dir.z > 0.0 { 1i64 } else { -1 },
                );
                let next_t = |c: i64, o: f64, d: f64, l: f64| -> f64 {
                    if d.abs() < 1e-12 {
                        return f64::INFINITY;
                    }
                    let edge = l + (c as f64 + f64::from(u8::from(d > 0.0))) * cell;
                    (edge - o) / d
                };
                let mut tmx = next_t(cx, orig.x, dir.x, lo.x);
                let mut tmy = next_t(cy, orig.y, dir.y, lo.y);
                let mut tmz = next_t(cz, orig.z, dir.z, lo.z);
                let (tdx, tdy, tdz) = (
                    (cell / dir.x.abs()).abs(),
                    (cell / dir.y.abs()).abs(),
                    (cell / dir.z.abs()).abs(),
                );
                // The guard keeps traversal O(live faces): it cannot exceed three
                // times the face count plus fixed slack. A cutover exact-tests
                // every face the walk has not marked, so the bound cannot become a
                // ray miss.
                let cell_span = (max_cell.0 - min_cell.0)
                    .max(max_cell.1 - min_cell.1)
                    .max(max_cell.2 - min_cell.2);
                let cell_guard = cell_span.saturating_mul(3).saturating_add(16);
                let face_guard = (self.rays.triangle_cells.len() as i64)
                    .saturating_mul(3)
                    .saturating_add(16);
                let guard_limit = cell_guard.min(face_guard);
                let mut guard = 0i64;
                loop {
                    guard += 1;
                    ensure_not_cancelled(cancel, CancelCheckpoint::Raycast)?;
                    if guard > guard_limit {
                        exact_fallback = true;
                        break;
                    }
                    if cx < min_cell.0 - 1
                        || cy < min_cell.1 - 1
                        || cz < min_cell.2 - 1
                        || cx > max_cell.0 + 1
                        || cy > max_cell.1 + 1
                        || cz > max_cell.2 + 1
                    {
                        break;
                    }
                    let list = match [cx, cy, cz].map(i32::try_from) {
                        [Ok(x), Ok(y), Ok(z)] => self.rays.cell_triangles.get(&(x, y, z)),
                        _ => None,
                    };
                    if let Some(list) = list {
                        for &triangle in list {
                            ensure_not_cancelled(cancel, CancelCheckpoint::Raycast)?;
                            test_ray_triangle(
                                triangle,
                                verts,
                                tris,
                                &mut self.ray_test_marks,
                                test_epoch,
                                orig,
                                dir,
                                constraints,
                                &mut best,
                            );
                        }
                    }
                    // The first cell with a confirmed hit INSIDE it ends the
                    // walk; later cells cannot have a nearer regular hit.
                    if let Some((best_t, _)) = best {
                        let cell_exit = tmx.min(tmy).min(tmz);
                        if best_t < cell_exit {
                            break;
                        }
                    }
                    if tmx <= tmy && tmx <= tmz {
                        if tmx > t1 {
                            break;
                        }
                        cx += step.0;
                        tmx += tdx;
                    } else if tmy <= tmz {
                        if tmy > t1 {
                            break;
                        }
                        cy += step.1;
                        tmy += tdy;
                    } else {
                        if tmz > t1 {
                            break;
                        }
                        cz += step.2;
                        tmz += tdz;
                    }
                }
            }
        }
        if exact_fallback {
            for triangle in 0..self.rays.triangle_cells.len() {
                ensure_not_cancelled(cancel, CancelCheckpoint::ExactFallback)?;
                test_ray_triangle(
                    triangle as u32,
                    verts,
                    tris,
                    &mut self.ray_test_marks,
                    test_epoch,
                    orig,
                    dir,
                    constraints,
                    &mut best,
                );
            }
        }
        let v = |i: u32| {
            let offset = i as usize * 3;
            DVec3::new(
                verts[offset] as f64,
                verts[offset + 1] as f64,
                verts[offset + 2] as f64,
            )
        };
        let Some((t, ti)) = best else {
            ensure_not_cancelled(cancel, CancelCheckpoint::Finish)?;
            return Ok(None);
        };
        let k = ti as usize * 3;
        let (a, b, c) = (v(tris[k]), v(tris[k + 1]), v(tris[k + 2]));
        let face = (b - a).cross(c - a);
        let face_normal = face.normalize_or_zero();
        let hit = orig + dir * t;
        let normal = if face.length_squared() > 1e-24 {
            let wa = (c - b).cross(hit - b).dot(face) / face.length_squared();
            let wb = (a - c).cross(hit - c).dot(face) / face.length_squared();
            let wc = 1.0 - wa - wb;
            let corner_normal = |vertex| {
                if brush_normal {
                    let offset = vertex as usize * 3;
                    DVec3::new(
                        self.brush_normals[offset] as f64,
                        self.brush_normals[offset + 1] as f64,
                        self.brush_normals[offset + 2] as f64,
                    )
                } else {
                    self.display_n(vertex)
                }
            };
            let smooth = (corner_normal(tris[k]) * wa
                + corner_normal(tris[k + 1]) * wb
                + corner_normal(tris[k + 2]) * wc)
                .normalize_or_zero();
            if smooth.length() > 0.5 && smooth.dot(face_normal) > 0.2 {
                smooth
            } else {
                face_normal
            }
        } else {
            face_normal
        };
        ensure_not_cancelled(cancel, CancelCheckpoint::Finish)?;
        self.hit_triangle = Some(ti);
        Ok(Some((hit, normal)))
    }
}
