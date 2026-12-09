//! What makes each point of the boundary of a body's sweep under a rigid motion, exactly.
//!
//! A point of the boundary is touched by the body at some instant t, in one of four ways: by a
//! face where the motion starts (t = 0, the face trailing there) or stops (t = 1, leading); by
//! a face in between, where its own point there moves along it (g = n · w = 0, n the face's
//! outward normal and w the point's velocity in the body's frame: the face's contact, whose
//! locus over t is a sheet of the envelope); or by an edge whose two faces lead and trail
//! there. [`Env::maker`] finds which for a point near the boundary and moves the point onto
//! it: the nearest point of that maker's sheet.

// Not yet called by the sweep (docs/work/kernel.md, the faceted stand-ins).
#![allow(dead_code)]

use super::math::*;
use super::mesh_distance::MeshDistance;
use super::sweep_tube::Motion;
use super::tol;
use super::topo::Body;

type M3 = nalgebra::Matrix3<f64>;

/// What touches a point of a sweep's boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Maker {
    /// The face where the motion starts, at its (u, v).
    Start { face: usize, uv: P2 },
    /// The face where the motion stops, at its (u, v).
    End { face: usize, uv: P2 },
    /// The face's contact at t, at its (u, v).
    Face { face: usize, uv: P2, t: f64 },
    /// The edge's point of parameter s at t.
    Edge { edge: usize, s: f64, t: f64 },
}

/// How many instants the motion is sampled at for a point's nearest.
const SAMPLES: usize = 2048;

/// A body and its motion, prepared for [`Env::maker`].
pub(crate) struct Env<'a> {
    b: &'a Body,
    motion: &'a Motion<'a>,
    md: MeshDistance,
    size: f64,
    /// How far the mesh may be off the body.
    defl: f64,
    places: Vec<(M3, V3)>,
    edge_faces: super::topo::EdgeFaces,
    /// Each face's loops in its (u, v).
    polys: Vec<Vec<Vec<P2>>>,
}

impl<'a> Env<'a> {
    /// None for a body whose mesh doesn't close.
    pub(crate) fn new(b: &'a Body, motion: &'a Motion<'a>) -> Option<Self> {
        let size = b.bbox().diagonal().max(tol::point());
        let defl = tol::REL_POINT.sqrt() * size;
        Some(Env {
            b,
            motion,
            md: MeshDistance::new(b, defl)?,
            size,
            defl,
            places: (0..=SAMPLES)
                .map(|i| motion.place(i as f64 / SAMPLES as f64))
                .collect(),
            edge_faces: b.edge_faces(),
            polys: b
                .faces
                .iter()
                .map(|f| super::classify::face_polygons(b, f))
                .collect(),
        })
    }

    /// x in the body's frame at a place.
    fn seat(pl: &(M3, V3), x: &P3) -> P3 {
        P3::from(pl.0.tr_mul(&(x.coords - pl.1)))
    }

    /// A point of the body's frame, its velocity in that frame at t.
    fn speed(&self, t: f64, p: &P3) -> V3 {
        let j = self.motion.jet(t);
        j.r[0].tr_mul(&(j.r[1] * p.coords + j.d[1]))
    }

    /// The instants at which the body's mesh comes nearest x, each a dip of its distance over
    /// the motion no farther than `reach`: (distance, t), the nearest first.
    pub(crate) fn dips(&self, x: &P3, reach: f64) -> Vec<(f64, f64)> {
        let vals: Vec<f64> = self
            .places
            .iter()
            .map(|pl| self.md.distance(&Self::seat(pl, x)))
            .collect();
        let n = vals.len();
        let f = |t: f64| self.md.distance(&Self::seat(&self.motion.place(t), x));
        let g = 0.5 * (5f64.sqrt() - 1.0);
        let mut out = Vec::new();
        for i in 0..n {
            if (i > 0 && vals[i] > vals[i - 1]) || (i + 1 < n && vals[i] >= vals[i + 1]) {
                continue;
            }
            if vals[i] > reach + self.size {
                continue;
            }
            let dt = 1.0 / SAMPLES as f64;
            let (mut a, mut z) = (
                (i as f64 - 1.0).max(0.0) * dt,
                ((i + 1) as f64).min(SAMPLES as f64) * dt,
            );
            let (mut c, mut d) = (z - g * (z - a), a + g * (z - a));
            let (mut fc, mut fd) = (f(c), f(d));
            for _ in 0..40 {
                if fc < fd {
                    (z, d, fd) = (d, c, fc);
                    c = z - g * (z - a);
                    fc = f(c);
                } else {
                    (a, c, fc) = (c, d, fd);
                    d = a + g * (z - a);
                    fd = f(d);
                }
            }
            let (v, t) = [(fc, c), (fd, d), (vals[i], i as f64 * dt)]
                .into_iter()
                .min_by(|p, q| p.0.total_cmp(&q.0))
                .unwrap_or((vals[i], i as f64 * dt));
            if v <= reach {
                out.push((v, t));
            }
        }
        out.sort_by(|p, q| p.0.total_cmp(&q.0));
        out
    }

    /// The face's outward normal at (u, v), in the body's frame.
    fn out(&self, face: usize, uv: P2) -> V3 {
        let f = &self.b.faces[face];
        f.surf.normal(uv.x, uv.y) * if f.sense { 1.0 } else { -1.0 }
    }

    /// g of a face at its (u, v) and t: how fast its point there moves outward.
    fn lead(&self, face: usize, uv: P2, t: f64) -> f64 {
        let p = self.b.faces[face].surf.eval(uv.x, uv.y);
        self.out(face, uv).dot(&self.speed(t, &p))
    }

    /// The way a maker's sheet faces at its point, in the world: a face's outward normal, or
    /// across an edge and its velocity (either way round).
    pub(crate) fn normal(&self, m: &Maker) -> V3 {
        match *m {
            Maker::Start { face, uv } => self.motion.place(0.0).0 * self.out(face, uv),
            Maker::End { face, uv } => self.motion.place(1.0).0 * self.out(face, uv),
            Maker::Face { face, uv, t } => self.motion.place(t).0 * self.out(face, uv),
            Maker::Edge { edge, s, t } => {
                let (p, d) = self.b.edges[edge].curve.d1(s);
                let j = self.motion.jet(t);
                (j.r[0] * d)
                    .cross(&(j.r[1] * p.coords + j.d[1]))
                    .try_normalize(tol::TINY)
                    .unwrap_or(V3::zeros())
            }
        }
    }

    /// Whether the face, touching x at t at its (u, v), has x outside it just before and just
    /// after: else the instants beside t cover x, and the contact is inside the sweep.
    fn touches_from_inside(&self, face: usize, x: &P3, uv: P2, t: f64) -> bool {
        let surf = &self.b.faces[face].surf;
        let dt = 1.0 / SAMPLES as f64;
        [t - dt, t + dt].iter().all(|&tt| {
            let p = Self::seat(&self.motion.place(tt), x);
            let (u, v) = surf.project(&p, Some((uv.x, uv.y)));
            (p - surf.eval(u, v)).dot(&self.out(face, P2::new(u, v))) >= -tol::REL * self.size
        })
    }

    /// The point of a face's envelope sheet nearest x, from (u, v, t): the face's point whose
    /// velocity lies along it and from which x lies along the normal.
    fn on_sheet(&self, face: usize, x: &P3, mut q: [f64; 3]) -> Option<([f64; 3], P3)> {
        let s = &self.b.faces[face].surf;
        let res = |q: &[f64; 3]| -> ([f64; 3], P3) {
            let (p, su, sv) = s.d1(q[0], q[1]);
            let j = self.motion.jet(q[2]);
            let w = j.r[0] * p.coords + j.d[0];
            let off = w - x.coords;
            let n = su.cross(&sv);
            let vel = j.r[0].tr_mul(&(j.r[1] * p.coords + j.d[1]));
            (
                [
                    n.dot(&vel) / n.norm().max(tol::TINY),
                    off.dot(&(j.r[0] * su)) / su.norm().max(tol::TINY),
                    off.dot(&(j.r[0] * sv)) / sv.norm().max(tol::TINY),
                ],
                P3::from(w),
            )
        };
        // (The unknowns' scales: a step of each that moves the point about as far.)
        let (_, su, sv) = s.d1(q[0], q[1]);
        let p0 = s.eval(q[0], q[1]);
        let scale = [
            1.0 / su.norm().max(tol::TINY),
            1.0 / sv.norm().max(tol::TINY),
            1.0 / self.speed(q[2], &p0).norm().max(tol::TINY),
        ];
        for _ in 0..40 {
            let (r, w) = res(&q);
            let speed = self
                .speed(q[2], &P3::from(s.eval(q[0], q[1]).coords))
                .norm();
            if r[0].abs() <= tol::REL * speed.max(tol::TINY)
                && r[1].abs().max(r[2].abs()) <= tol::REL_FINE * self.size
            {
                return Some((q, w));
            }
            let mut jac = M3::zeros();
            for k in 0..3 {
                let h = tol::DIFF_STEP * self.size * scale[k];
                let mut qq = q;
                qq[k] += h;
                let (rr, _) = res(&qq);
                for i in 0..3 {
                    jac[(i, k)] = (rr[i] - r[i]) / h;
                }
            }
            let step = jac.lu().solve(&V3::new(-r[0], -r[1], -r[2]))?;
            // (No farther than a tenth of the size at a time.)
            let far = (0..3).map(|k| step[k].abs() / scale[k]).fold(0.0, f64::max);
            let damp = (0.1 * self.size / far.max(tol::TINY)).min(1.0);
            for k in 0..3 {
                q[k] += damp * step[k];
            }
            if !q.iter().all(|v| v.is_finite()) {
                return None;
            }
        }
        None
    }

    /// The point of an edge's sweep nearest x, from (s, t).
    fn on_edge_sweep(&self, edge: usize, x: &P3, mut q: [f64; 2]) -> Option<([f64; 2], P3)> {
        let e = &self.b.edges[edge];
        let res = |q: &[f64; 2]| -> ([f64; 2], P3) {
            let (p, d) = e.curve.d1(q[0]);
            let j = self.motion.jet(q[1]);
            let w = j.r[0] * p.coords + j.d[0];
            let off = w - x.coords;
            let vel = j.r[1] * p.coords + j.d[1];
            (
                [
                    off.dot(&(j.r[0] * d)) / d.norm().max(tol::TINY),
                    off.dot(&vel) / vel.norm().max(tol::TINY),
                ],
                P3::from(w),
            )
        };
        let (p0, d0) = e.curve.d1(q[0]);
        let scale = [
            1.0 / d0.norm().max(tol::TINY),
            1.0 / self.speed(q[1], &p0).norm().max(tol::TINY),
        ];
        for _ in 0..40 {
            let (r, w) = res(&q);
            if r[0].abs().max(r[1].abs()) <= tol::REL_FINE * self.size {
                return Some((q, w));
            }
            let mut jac = nalgebra::Matrix2::<f64>::zeros();
            for k in 0..2 {
                let h = tol::DIFF_STEP * self.size * scale[k];
                let mut qq = q;
                qq[k] += h;
                let (rr, _) = res(&qq);
                for i in 0..2 {
                    jac[(i, k)] = (rr[i] - r[i]) / h;
                }
            }
            let step = jac.lu().solve(&nalgebra::Vector2::new(-r[0], -r[1]))?;
            let far = (0..2).map(|k| step[k].abs() / scale[k]).fold(0.0, f64::max);
            let damp = (0.1 * self.size / far.max(tol::TINY)).min(1.0);
            for k in 0..2 {
                q[k] += damp * step[k];
            }
            if !q.iter().all(|v| v.is_finite()) {
                return None;
            }
        }
        None
    }

    /// What makes the boundary at x (a point within `reach` of it), and the maker's own point
    /// nearest x; None when nothing of the body's comes that near as the boundary's maker would.
    pub(crate) fn maker(&self, x: &P3, reach: f64) -> Option<(Maker, P3)> {
        let reach = reach + 2.0 * self.defl;
        let ends = tol::REL_POINT;
        let mut best: Option<(f64, Maker, P3)> = None;
        let take = |m: Maker, w: P3, best: &mut Option<(f64, Maker, P3)>| {
            let d = (w - x).norm();
            if d <= reach && best.as_ref().is_none_or(|b| d < b.0) {
                *best = Some((d, m, w));
            }
        };
        for (_, t) in self.dips(x, reach) {
            let pl = self.motion.place(t);
            let p = Self::seat(&pl, x);
            let (_, face, _) = self.md.nearest(&p);
            let face = face as usize;
            let surf = &self.b.faces[face].surf;
            let (u, v) = surf.project(&p, None);
            let uv = P2::new(u, v);
            // The edges of the face that pass near the point.
            let near_edges: Vec<(usize, f64)> = self.b.faces[face]
                .loops
                .iter()
                .flatten()
                .filter(|c| !self.b.edges[c.edge].degenerate)
                .filter_map(|c| {
                    let e = &self.b.edges[c.edge];
                    let s = e.curve.closest(&p, e.t[0], e.t[1]);
                    ((e.curve.point(s) - p).norm() <= reach + 4.0 * self.defl)
                        .then_some((c.edge, s))
                })
                .collect();
            if t <= ends || t >= 1.0 - ends {
                // A face as the body has it at an end: trailing at the start, leading at the end.
                let t_end = if t <= ends { 0.0 } else { 1.0 };
                let g = self.lead(face, uv, t_end);
                let w = P3::from(
                    self.motion.place(t_end).0 * surf.eval(u, v).coords
                        + self.motion.place(t_end).1,
                );
                if t_end == 0.0 && g <= 0.0 {
                    take(Maker::Start { face, uv }, w, &mut best);
                } else if t_end == 1.0 && g >= 0.0 {
                    take(Maker::End { face, uv }, w, &mut best);
                }
            }
            if let Some((q, w)) = self.on_sheet(face, x, [u, v, t])
                && q[2] > 0.0
                && q[2] < 1.0
            {
                if super::uvdomain::FaceDomain::new(surf, &self.polys[face])
                    .contains(q[0], q[1], false)
                    && self.touches_from_inside(face, &w, P2::new(q[0], q[1]), q[2])
                {
                    take(
                        Maker::Face {
                            face,
                            uv: P2::new(q[0], q[1]),
                            t: q[2],
                        },
                        w,
                        &mut best,
                    );
                }
            }
            for (edge, s) in near_edges {
                let e = &self.b.edges[edge];
                let Some((q, w)) = self.on_edge_sweep(edge, x, [s, t]) else {
                    continue;
                };
                if q[0] < e.t[0] || q[0] > e.t[1] || q[1] < 0.0 || q[1] > 1.0 {
                    continue;
                }
                // One of its faces leading there and the other trailing.
                let pe = e.curve.point(q[0]);
                let gs: Vec<f64> = self.edge_faces[edge]
                    .iter()
                    .map(|&fi| {
                        let (u, v) = self.b.faces[fi].surf.project(&pe, None);
                        self.lead(fi, P2::new(u, v), q[1])
                    })
                    .collect();
                if gs.len() == 2 && gs[0] * gs[1] <= 0.0 {
                    take(
                        Maker::Edge {
                            edge,
                            s: q[0],
                            t: q[1],
                        },
                        w,
                        &mut best,
                    );
                }
            }
        }
        best.map(|(_, m, w)| (m, w))
    }
}

/// How a meshed sweep's boundary divides by its makers.
#[derive(Debug)]
pub(crate) struct Survey {
    /// The mesh's corners, and those a maker was found for.
    pub corners: usize,
    pub made: usize,
    /// The farthest a corner lay from its maker's point.
    pub worst: f64,
    /// The regions of one maker (corners joined along the triangles' sides where the maker is
    /// the same and its sheet faces the same way within a third of a radian): the start's faces, the end's, the
    /// contacts' sheets, the edges' sweeps; and those of fewer than four corners.
    pub regions: [usize; 4],
    pub small: usize,
}

/// The makers of the corners of the meshed sweep of `b` by `steps`.
pub(crate) fn survey(b: &Body, steps: &[crate::RigidStep]) -> Option<Survey> {
    use rayon::prelude::*;
    let motion = Motion::Steps(steps);
    let env = Env::new(b, &motion)?;
    let place = |t: f64| super::sweep_solid::rigid_at(steps, t);
    let (pts, tris, h) = super::sweep_solid::meshed_triangles(b, &place)?;
    let makers: Vec<Option<(Maker, P3)>> = pts.par_iter().map(|x| env.maker(x, h)).collect();
    let key = |m: &Maker| -> (u8, usize, f64) {
        match *m {
            Maker::Start { face, .. } => (0, face, 0.0),
            Maker::End { face, .. } => (1, face, 1.0),
            Maker::Face { face, t, .. } => (2, face, t),
            Maker::Edge { edge, t, .. } => (3, edge, t),
        }
    };
    let mut parent: Vec<usize> = (0..pts.len()).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for t in &tris {
        for k in 0..3 {
            let (a, z) = (t[k] as usize, t[(k + 1) % 3] as usize);
            let (Some((ma, _)), Some((mz, _))) = (&makers[a], &makers[z]) else {
                continue;
            };
            let (ka, kz) = (key(ma), key(mz));
            // (One sheet: facing the same way within a third of a radian, an edge's either way.)
            let turn = env.normal(ma).cross(&env.normal(mz)).norm();
            if (ka.0, ka.1) == (kz.0, kz.1) && turn < 0.3 {
                let (ra, rz) = (find(&mut parent, a), find(&mut parent, z));
                parent[ra] = rz;
            }
        }
    }
    let mut sizes: std::collections::HashMap<usize, (usize, u8)> = Default::default();
    let (mut made, mut worst) = (0, 0.0f64);
    for i in 0..pts.len() {
        let Some((m, w)) = &makers[i] else { continue };
        made += 1;
        worst = worst.max((w - pts[i]).norm());
        let r = find(&mut parent, i);
        sizes.entry(r).or_insert((0, key(m).0)).0 += 1;
    }
    if crate::native::env_flag!("CADRS_SWEEP_DEBUG") {
        let mut shown = 0;
        for i in 0..pts.len() {
            let r = find(&mut parent, i);
            if sizes.get(&r).is_some_and(|s| s.0 < 4) && shown < 40 {
                shown += 1;
                let mut around: Vec<String> = Vec::new();
                for t in tris.iter().filter(|t| t.contains(&(i as u32))) {
                    for &j in t {
                        if j as usize != i {
                            around.push(format!("{:?}", makers[j as usize].map(|m| key(&m.0))));
                        }
                    }
                }
                around.sort();
                around.dedup();
                eprintln!(
                    "  small: corner {i} at {:?}: {:?} moved {:.1e}; around {around:?}",
                    pts[i],
                    makers[i].map(|m| m.0),
                    makers[i].map_or(0.0, |m| (m.1 - pts[i]).norm())
                );
            }
        }
    }
    let mut regions = [0; 4];
    let mut small = 0;
    for (n, kind) in sizes.values() {
        regions[*kind as usize] += 1;
        if *n < 4 {
            small += 1;
        }
    }
    Some(Survey {
        corners: pts.len(),
        made,
        worst,
        regions,
        small,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Axis, Kernel, RigidStep};

    /// A block turned a radian about an upright axis beside it: its near side's contact is the
    /// line over the axis, its far upright edge sweeps, and its ends' faces close it.
    #[test]
    fn a_turned_blocks_boundary_names_its_makers() {
        let mut k = super::super::kernel::NativeKernel::default();
        let id = k
            .primitive(&crate::Primitive::Box {
                min: P3::origin(),
                max: P3::new(10.0, 6.0, 4.0),
            })
            .unwrap();
        let b = k.get(id.bodies[0]).unwrap().clone();
        let bb = b.bbox();
        // The axis through the middle of the block's length, 20 before its near side.
        let mid = 0.5 * (bb.min.x + bb.max.x);
        let axis = Axis::new(P3::new(mid, bb.min.y - 20.0, 0.0), V3::z());
        let steps = [RigidStep::turn(axis, 0.0, 1.0)];
        let motion = Motion::Steps(&steps);
        let env = Env::new(&b, &motion).unwrap();
        let at = |t: f64, p: P3| {
            let (r, d) = motion.place(t);
            P3::from(r * p.coords + d)
        };
        let zm = 0.5 * (bb.min.z + bb.max.z);
        let near = tol::REL * 30.0;
        // The near side (y least) touches along the line over the axis: the far side's line
        // is inside what its corners sweep.
        let x = at(0.4, P3::new(mid, bb.min.y, zm));
        let (m, w) = env.maker(&(x + V3::new(0.001, 0.002, 0.0)), 0.01).unwrap();
        let Maker::Face { face, t, .. } = m else {
            panic!("{m:?}");
        };
        assert!(
            (env.out(face, P2::new(0.0, 0.0)) + V3::y()).norm() < near,
            "{face}"
        );
        assert!(
            ((w - axis.origin).xy().norm() - 20.0).abs() < near,
            "{w:?} at {t}"
        );
        // The far corner's upright edge sweeps the outermost cylinder.
        let x = at(0.6, P3::new(bb.max.x, bb.max.y, zm));
        let (m, w) = env.maker(&(x + V3::new(0.0, 0.001, 0.001)), 0.01).unwrap();
        let Maker::Edge { t, .. } = m else {
            panic!("{m:?}");
        };
        assert!((t - 0.6).abs() < 0.001, "{t}");
        assert!(
            ((w - axis.origin).xy().norm() - 5f64.hypot(26.0)).abs() < near,
            "{w:?}"
        );
        // Where it starts, its trailing side; where it stops, its leading one.
        let (m, _) = env
            .maker(&P3::new(bb.max.x, bb.min.y + 2.0, zm), 0.01)
            .unwrap();
        assert!(matches!(m, Maker::Start { .. }), "{m:?}");
        let (m, _) = env
            .maker(&at(1.0, P3::new(bb.min.x, bb.min.y + 2.0, zm)), 0.01)
            .unwrap();
        assert!(matches!(m, Maker::End { .. }), "{m:?}");
    }
}
