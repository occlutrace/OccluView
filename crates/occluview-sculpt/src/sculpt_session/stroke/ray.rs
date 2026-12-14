use super::*;

fn mesh_vertex(verts: &[f32], index: u32) -> DVec3 {
    let offset = index as usize * 3;
    DVec3::new(
        verts[offset] as f64,
        verts[offset + 1] as f64,
        verts[offset + 2] as f64,
    )
}

/// Möller–Trumbore, front and back faces; `dir` is unit length and `t` is the
/// distance along it. Near-parallel faces and hits with `t <= 1e-9` return `None`.
fn ray_triangle(origin: DVec3, dir: DVec3, a: DVec3, b: DVec3, c: DVec3) -> Option<f64> {
    let e1 = b - a;
    let e2 = c - a;
    let pv = dir.cross(e2);
    let det = e1.dot(pv);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let tv = origin - a;
    let u = tv.dot(pv) * inv;
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let qv = tv.cross(e1);
    let v = dir.dot(qv) * inv;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    let t = e2.dot(qv) * inv;
    if t > 1e-9 {
        Some(t)
    } else {
        None
    }
}

struct RayTest<'mesh, 'state, 'planes> {
    verts: &'mesh [f32],
    tris: &'mesh [u32],
    constraints: SculptRayConstraints<'planes>,
    origin: DVec3,
    dir: DVec3,
    epoch: u32,
    marks: &'state mut [u32],
    best: &'state mut Option<(f64, u32)>,
}

impl RayTest<'_, '_, '_> {
    /// Test one triangle once per epoch; ties keep the lower triangle id.
    fn test(&mut self, triangle: u32) {
        let mark = &mut self.marks[triangle as usize];
        if *mark == self.epoch {
            return;
        }
        *mark = self.epoch;
        let offset = triangle as usize * 3;
        let (a, b, c) = (
            mesh_vertex(self.verts, self.tris[offset]),
            mesh_vertex(self.verts, self.tris[offset + 1]),
            mesh_vertex(self.verts, self.tris[offset + 2]),
        );
        let Some(hit_t) = ray_triangle(self.origin, self.dir, a, b, c) else {
            return;
        };
        if hit_t < self.constraints.near
            || hit_t > self.constraints.far
            || !self.constraints.contains(self.origin + self.dir * hit_t)
        {
            return;
        }
        if (*self.best).is_none_or(|(best_t, best_triangle)| {
            hit_t < best_t || (hit_t == best_t && triangle < best_triangle)
        }) {
            *self.best = Some((hit_t, triangle));
        }
    }
}

impl SculptSession {
    /// Raycast the live surface: mesh-local hit point in millimeters and shading
    /// normal, blended from the hit face's shading normals with a face-normal
    /// fallback. `dir` is normalized internally. An invalid ray (non-finite value,
    /// or a direction length not finite or at most 1e-12) returns `None`; any call
    /// returning `None` clears the cached face.
    pub fn raycast(&mut self, origin: DVec3, dir: DVec3) -> Option<(DVec3, DVec3)> {
        self.raycast_visible(origin, dir, SculptRayConstraints::default())
    }

    /// [`Self::raycast`] restricted to the visible interval `near..=far` and the
    /// clip halfspaces. An invalid ray, a non-finite or negative `near`,
    /// `near > far`, a NaN or negative-infinite `far`, a non-finite plane
    /// coefficient, or a non-finite or zero plane normal returns `None`; a
    /// `None` result clears the cached hit face.
    pub fn raycast_visible(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
    ) -> Option<(DVec3, DVec3)> {
        self.raycast_visible_with_normal(origin, dir, constraints, false)
    }

    /// [`Self::raycast_visible`] with the hit normal blended from welded brush normals; test-only.
    #[cfg(test)]
    pub(in crate::sculpt_session) fn raycast_visible_for_brush(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
    ) -> Option<(DVec3, DVec3)> {
        self.raycast_visible_with_normal(origin, dir, constraints, true)
    }

    fn raycast_visible_with_normal(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
        brush_normal: bool,
    ) -> Option<(DVec3, DVec3)> {
        match self.raycast_visible_with_normal_inner(
            origin,
            dir,
            constraints,
            brush_normal,
            &NoCancellation,
        ) {
            Ok(hit) => hit,
            Err(never) => match never {},
        }
    }

    /// Cancellable [`Self::raycast_visible`] with welded brush normals; `Err` reports a stop.
    pub(super) fn raycast_visible_for_brush_with_cancel<C: Cancellation>(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
        cancel: &C,
    ) -> Result<Option<(DVec3, DVec3)>, C::Error> {
        self.raycast_visible_with_normal_inner(origin, dir, constraints, true, cancel)
    }

    /// Shared raycast for the public and brush entry points; `brush_normal` selects
    /// welded brush normals instead of display normals, and the hit face is cached.
    #[expect(
        clippy::too_many_lines,
        reason = "the DDA walk, exact fallback and normal reconstruction share one ray setup"
    )]
    fn raycast_visible_with_normal_inner<C: Cancellation>(
        &mut self,
        origin: DVec3,
        dir: DVec3,
        constraints: SculptRayConstraints<'_>,
        brush_normal: bool,
        cancel: &C,
    ) -> Result<Option<(DVec3, DVec3)>, C::Error> {
        ensure_not_cancelled(cancel, CancelCheckpoint::Entry)?;
        self.hit_triangle = None;
        if !constraints.valid(origin, dir) {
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
        // Epoch 0 marks untouched faces; reset the marks when the counter wraps.
        self.ray_test_epoch = self.ray_test_epoch.wrapping_add(1);
        if self.ray_test_epoch == 0 {
            self.ray_test_marks.fill(0);
            self.ray_test_epoch = 1;
        }
        let test_epoch = self.ray_test_epoch;
        let verts = self.verts.as_slice();
        let tris = self.tris.as_slice();
        let mut best: Option<(f64, u32)> = None;
        let mut ray_test = RayTest {
            verts,
            tris,
            constraints,
            origin,
            dir,
            epoch: test_epoch,
            marks: self.ray_test_marks.as_mut_slice(),
            best: &mut best,
        };
        // Spilled triangles may be broad or unrepresentable, so test them outside the walk.
        for &triangle in &self.rays.spilled_triangles {
            ensure_not_cancelled(cancel, CancelCheckpoint::Raycast)?;
            ray_test.test(triangle);
        }

        let mut exact_fallback = false;
        if !self.rays.cell_triangles.is_empty() {
            // Indices stay relative to the fixed grid origin `lo`, also the bucket key base.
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
                    0 => (origin.x, dir.x, box_lo.x, hi.x),
                    1 => (origin.y, dir.y, box_lo.y, hi.y),
                    _ => (origin.z, dir.z, box_lo.z, hi.z),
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
                // A start at the near limit is not nudged; a farther box entry gets
                // 1e-9 so the first cell lookup lands inside.
                let nudge = if t0 > constraints.near { 1e-9 } else { 0.0 };
                let start = origin + (dir * (t0 + nudge));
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
                let mut tmx = next_t(cx, origin.x, dir.x, lo.x);
                let mut tmy = next_t(cy, origin.y, dir.y, lo.y);
                let mut tmz = next_t(cz, origin.z, dir.z, lo.z);
                let (tdx, tdy, tdz) = (
                    (cell / dir.x.abs()).abs(),
                    (cell / dir.y.abs()).abs(),
                    (cell / dir.z.abs()).abs(),
                );
                // Bounded by cell span and face count; a cutover tests every unmarked face.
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
                            ray_test.test(triangle);
                        }
                    }
                    // A hit inside this cell ends the walk; later cells are farther.
                    if let Some((best_t, _)) = *ray_test.best {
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
                ray_test.test(triangle as u32);
            }
        }
        let Some((t, ti)) = best else {
            ensure_not_cancelled(cancel, CancelCheckpoint::Finish)?;
            return Ok(None);
        };
        let k = ti as usize * 3;
        let (a, b, c) = (
            mesh_vertex(verts, tris[k]),
            mesh_vertex(verts, tris[k + 1]),
            mesh_vertex(verts, tris[k + 2]),
        );
        let face = (b - a).cross(c - a);
        let face_normal = face.normalize_or_zero();
        let hit = origin + dir * t;
        // Barycentrics are unstable on a face this small; keep the face normal.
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
            // Reject a zero blend or one whose cosine with the face normal is at most 0.2.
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

#[cfg(test)]
mod tests;
