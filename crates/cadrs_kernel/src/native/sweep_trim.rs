//! The contact set of a sweep cut down to the sweep's boundary: its faces cross where the
//! sweep passes over itself, and the part of each that the body covers at another instant is
//! dropped.

use super::super::curve::Curve;
use super::super::nurbs::NurbsCurve;
use super::super::split::{Arc as Piece, split_face};
use super::super::surface::Surface;
use super::super::topo::{Coedge, Edge, Face};
use super::*;
use std::collections::HashMap;
use std::sync::Arc as Rc;

/// The nodes across a face's box where the sweep's cover is asked.
const NODES: usize = 40;

/// The nodes between those the cover is first asked at.
const COARSE: usize = 4;

/// How many steps a crossing is carried on where its faces touch.
const TOUCHING: usize = 64;

/// Whether q is inside the polygons (inside an odd number of them).
fn within(polys: &[Vec<P2>], q: &P2) -> bool {
    let mut odd = false;
    for poly in polys {
        for k in 0..poly.len() {
            let (a, z) = (poly[k], poly[(k + 1) % poly.len()]);
            if (a.y > q.y) != (z.y > q.y) && q.x < a.x + (q.y - a.y) / (z.y - a.y) * (z.x - a.x) {
                odd = !odd;
            }
        }
    }
    odd
}

/// (qf, qg) moved the least onto the two surfaces' crossing; their common point.
fn onto(sf: &Surface, sg: &Surface, qf: &mut P2, qg: &mut P2, close: f64) -> Option<P3> {
    for _ in 0..24 {
        let (pf, fu, fv) = sf.d1(qf.x, qf.y);
        let (pg, gu, gv) = sg.d1(qg.x, qg.y);
        let r = pf - pg;
        if r.norm() <= close {
            return Some(nalgebra::center(&pf, &pg));
        }
        let j = nalgebra::Matrix3x4::from_columns(&[fu, fv, -gu, -gv]);
        let step = j.transpose() * (j * j.transpose()).try_inverse()? * r;
        *qf -= V2::new(step[0], step[1]);
        *qg -= V2::new(step[2], step[3]);
        if !(qf.x.is_finite() && qg.x.is_finite()) {
            return None;
        }
    }
    None
}

/// A vector of a surface's tangent plane at q as a step of its parameters.
fn step_of(s: &Surface, q: &P2, along: &V3) -> Option<V2> {
    let (_, su, sv) = s.d1(q.x, q.y);
    let m = nalgebra::Matrix2::new(su.dot(&su), su.dot(&sv), su.dot(&sv), sv.dot(&sv));
    Some(m.try_inverse()? * V2::new(su.dot(along), sv.dot(along)))
}

/// The crossing's direction at a point of it, none where the surfaces touch.
fn along(sf: &Surface, sg: &Surface, qf: &P2, qg: &P2) -> Option<V3> {
    let n = |s: &Surface, q: &P2| {
        let (_, su, sv) = s.d1(q.x, q.y);
        su.cross(&sv).try_normalize(tol::TINY)
    };
    let t = n(sf, qf)?.cross(&n(sg, qg)?);
    (t.norm() > 0.002).then(|| t.normalize())
}

/// The node at p on `at`, a new one unless one is there.
fn node_at(nodes: &mut Vec<(P3, At)>, vtol: f64, p: P3, at: At) -> usize {
    let same = nodes.iter().position(|n| match (n.1, at) {
        (At::Vertex(a), At::Vertex(z)) => a == z,
        (At::Edge(a, _), At::Edge(z, _)) => a == z && (n.0 - p).norm() <= vtol,
        (At::Free, At::Free) => (n.0 - p).norm() <= vtol,
        _ => false,
    });
    same.unwrap_or_else(|| {
        nodes.push((p, at));
        nodes.len() - 1
    })
}

/// Where a crossing ends or is cut.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    /// A vertex of the contact set.
    Vertex(usize),
    /// On an edge of the contact set, at its parameter.
    Edge(usize, f64),
    /// Within its faces.
    Free,
}

/// The crossing of two faces: its points, and theirs in each face's parameters.
struct Trace {
    f: [usize; 2],
    q: [Vec<P2>; 2],
    p: Vec<P3>,
    /// The nodes it ends at.
    ends: [usize; 2],
    /// The nodes along it: after which point, how far to the next, the node.
    cuts: Vec<(usize, f64, usize, [P2; 2])>,
    /// No crossing after all: kept so that it is not traced again.
    dead: bool,
}

impl Env<'_> {
    /// The contact set's body less what the sweep covers: the faces' crossings traced from
    /// where the cover changes across each face, each face split along them, the covered
    /// pieces dropped.
    pub(crate) fn cut_by_crossings(
        &self,
        shell: &Body,
        own: &[contact::Own],
    ) -> Result<Body, String> {
        use rayon::prelude::*;
        let debug = crate::native::env_flag!("CADRS_SWEEP_DEBUG");
        let t0 = web_time::Instant::now();
        let fit = tol::REL_CONFUSION * self.size;
        let close = 0.01 * fit;
        let vtol = 16.0 * fit;
        let h = 0.004 * self.size;
        let nf = shell.faces.len();
        // Whether the body covers a face's point at an instant other than its own.
        let covered = |fi: usize, q: &P2| -> bool {
            let p = shell.faces[fi].surf.eval(q.x, q.y);
            let (at, face) = match &own[fi] {
                contact::Own::Second => (Some(q.y), None),
                contact::Own::Face(face) => (Some(q.y), Some(*face)),
                contact::Own::At(t) => (Some(*t), None),
                contact::Own::Solved { face, seeds, span } => {
                    (self.instant_over(*face, seeds, *span, *q), Some(*face))
                }
            };
            let Some(t) = at else {
                return self.buried(&p);
            };
            let t = t.clamp(0.0, 1.0);
            // The paper's theta (arXiv 1305.7351, Theorem 39), as a second difference: the
            // depth of the point under its own face just before and after its contact, less
            // the depth at it, is negative where the contact has folded into the sweep.
            if face.is_some() {
                // (Against the whole body: past its face's boundary the point is under the
                // next face, not the surface carried on.)
                let at = self.outside(t, &p);
                let fold: f64 = [t - 0.002, t + 0.002]
                    .into_iter()
                    .filter(|t| (0.0..=1.0).contains(t))
                    .map(|t| self.outside(t, &p) - at)
                    .sum();
                if fold < -0.02 * fit {
                    return true;
                }
            }
            self.buried_apart(&p, t)
        };
        let polys: Vec<Vec<Vec<P2>>> = shell
            .faces
            .iter()
            .map(|f| super::super::classify::face_polygons_coarse(shell, f, 100.0))
            .collect();
        let boxes: Vec<(P2, P2)> = polys
            .iter()
            .map(|ps| {
                let first = ps.iter().flatten().next().copied().unwrap_or(P2::origin());
                ps.iter()
                    .flatten()
                    .fold((first, first), |(lo, hi), q| (lo.inf(q), hi.sup(q)))
            })
            .collect();
        let node = |fi: usize, i: usize, j: usize| {
            let (lo, hi) = boxes[fi];
            P2::new(
                lo.x + (hi.x - lo.x) * i as f64 / NODES as f64,
                lo.y + (hi.y - lo.y) * j as f64 / NODES as f64,
            )
        };
        // The cover at each face's nodes, none outside the face; the face's box in space.
        let cover: Vec<(Vec<Option<bool>>, Bbox)> = (0..nf)
            .into_par_iter()
            .map(|fi| {
                let s = &shell.faces[fi].surf;
                let mut bb = Bbox::empty();
                for q in polys[fi].iter().flatten() {
                    bb.add(&s.eval(q.x, q.y));
                }
                let at = |i: usize, j: usize| j * (NODES + 1) + i;
                let inside: Vec<bool> = (0..=NODES)
                    .flat_map(|j| (0..=NODES).map(move |i| (i, j)))
                    .map(|(i, j)| {
                        let q = node(fi, i, j);
                        let inside = within(&polys[fi], &q);
                        if inside {
                            bb.add(&s.eval(q.x, q.y));
                        }
                        inside
                    })
                    .collect();
                // Asked at every fourth node each way, then at the nodes between where
                // those four differ or the face's boundary passes.
                let mut flags: Vec<Option<bool>> = vec![None; inside.len()];
                let mut asked = vec![false; inside.len()];
                let ask =
                    |flags: &mut Vec<Option<bool>>, asked: &mut Vec<bool>, i: usize, j: usize| {
                        if inside[at(i, j)] && !asked[at(i, j)] {
                            asked[at(i, j)] = true;
                            flags[at(i, j)] = Some(covered(fi, &node(fi, i, j)));
                        }
                    };
                for j in (0..=NODES).step_by(COARSE) {
                    for i in (0..=NODES).step_by(COARSE) {
                        ask(&mut flags, &mut asked, i, j);
                    }
                }
                for j in (0..NODES).step_by(COARSE) {
                    for i in (0..NODES).step_by(COARSE) {
                        let corners = [
                            (i, j),
                            (i + COARSE, j),
                            (i, j + COARSE),
                            (i + COARSE, j + COARSE),
                        ];
                        let first = flags[at(i, j)];
                        let same = first.is_some()
                            && corners.iter().all(|&(a, z)| flags[at(a, z)] == first);
                        let whole =
                            (j..=j + COARSE).all(|z| (i..=i + COARSE).all(|a| inside[at(a, z)]));
                        for z in j..=j + COARSE {
                            for a in i..=i + COARSE {
                                if same && whole {
                                    if !asked[at(a, z)] {
                                        flags[at(a, z)] = first;
                                    }
                                } else {
                                    ask(&mut flags, &mut asked, a, z);
                                }
                            }
                        }
                    }
                }
                (flags, bb.grow(0.01 * self.size))
            })
            .collect();
        let live: Vec<bool> = cover
            .iter()
            .map(|c| !c.0.iter().flatten().all(|&under| under))
            .collect();
        if debug {
            eprintln!(
                "  crossings: the cover at {} points of {nf} faces, {} not covered whole, by {:.1} s",
                cover
                    .iter()
                    .map(|c| c.0.iter().flatten().count())
                    .sum::<usize>(),
                live.iter().filter(|&&l| l).count(),
                t0.elapsed().as_secs_f64()
            );
        }
        let shown: Option<usize> = std::env::var("CADRS_SWEEP_CELL")
            .ok()
            .and_then(|v| v.parse().ok());
        if let Some(fi) = shown.filter(|&fi| fi < nf) {
            eprintln!("  face {fi} over {:?}", boxes[fi]);
            for j in (0..=NODES).rev() {
                let row: String = (0..=NODES)
                    .map(|i| match cover[fi].0[j * (NODES + 1) + i] {
                        None => ' ',
                        Some(true) => '#',
                        Some(false) => '.',
                    })
                    .collect();
                eprintln!("    |{row}|");
            }
        }
        if let Some(fi) = shown.filter(|&fi| fi < nf) {
            let mut told = 0;
            for j in (0..=NODES).step_by(7) {
                for i in 0..=NODES {
                    if cover[fi].0[j * (NODES + 1) + i] == Some(true) && told < 8 {
                        told += 1;
                        let q = node(fi, i, j);
                        let p = shell.faces[fi].surf.eval(q.x, q.y);
                        eprintln!(
                            "    node ({i}, {j}): covered {}, buried apart {}, buried {}; outside at t {:.5} by steps of 0.0005: {:?}",
                            covered(fi, &q),
                            self.buried_apart(&p, q.y.clamp(0.0, 1.0)),
                            self.buried(&p),
                            q.y,
                            (-6..=6)
                                .map(|k| format!(
                                    "{:.2e}",
                                    self.outside((q.y + k as f64 * 0.0005).clamp(0.0, 1.0), &p)
                                ))
                                .collect::<Vec<_>>()
                        );
                        let reach = 4.0 * self.defl;
                        let dips = self.dips_in(&p, reach, &self.scan(&p, reach, None));
                        eprintln!(
                            "    node ({i}, {j}) at {q:?}: slack {:.2e}, defl {:.2e}, dips (mesh, t, exact) {:?}",
                            self.slack,
                            self.defl,
                            dips.iter()
                                .map(|d| format!(
                                    "({:.2e} {:.5} {:.2e})",
                                    d.0,
                                    d.1,
                                    self.outside(d.1, &p)
                                ))
                                .collect::<Vec<_>>()
                        );
                    }
                }
            }
        }
        let face_edges: Vec<Vec<usize>> = shell
            .faces
            .iter()
            .map(|f| f.loops.iter().flatten().map(|c| c.edge).collect())
            .collect();
        // The nodes: where they are and on what.
        let mut nodes: Vec<(P3, At)> = Vec::new();
        // A crossing's end where it leaves face x (y the other): on x's boundary.
        let leave = |x: usize, y: usize, p: &P3, qy: P2, dir: &V3| -> Option<(P3, At, P2, P2)> {
            let sy = &shell.faces[y].surf;
            let mut near: Vec<_> = shell.faces[x]
                .loops
                .iter()
                .flatten()
                .filter(|c| !shell.edges[c.edge].degenerate)
                .map(|c| {
                    let e = &shell.edges[c.edge];
                    let s = e.curve.closest(p, e.t[0], e.t[1]);
                    ((e.curve.point(s) - p).norm(), c, s)
                })
                .collect();
            near.sort_by(|a, z| a.0.total_cmp(&z.0));
            let reach = near.first()?.0.max(h) * 4.0;
            // (In a narrow face the nearest edge may be one it runs beside: of the edges
            // near, the one the other surface meets nearest.)
            let (_, c, s, q) = near
                .iter()
                .take_while(|n| n.0 <= reach)
                .filter_map(|&(d, c, mut s)| {
                    let e = &shell.edges[c.edge];
                    // (An edge the two faces share lies in the other surface: the
                    // crossing ends on it where it reaches it.)
                    if face_edges[y].contains(&c.edge) {
                        let (u, v) = sy.project(&e.curve.point(s), Some((qy.x, qy.y)));
                        return (d <= 4.0 * vtol).then(|| (d, c, s, P2::new(u, v)));
                    }
                    let mut q = qy;
                    let mut met = false;
                    for _ in 0..24 {
                        let (pc, dc) = e.curve.d1(s);
                        let (py, yu, yv) = sy.d1(q.x, q.y);
                        let r = pc - py;
                        if r.norm() <= close {
                            met = true;
                            break;
                        }
                        let j = nalgebra::Matrix3::from_columns(&[dc, -yu, -yv]);
                        let step = j.try_inverse()? * r;
                        s -= step[0];
                        q -= V2::new(step[1], step[2]);
                    }
                    let span = e.t[1] - e.t[0];
                    (met && s >= e.t[0] - 0.001 * span && s <= e.t[1] + 0.001 * span)
                        .then(|| ((e.curve.point(s) - p).norm(), c, s, q))
                })
                .min_by(|a, z| a.0.total_cmp(&z.0))?;
            let e = &shell.edges[c.edge];
            let (at, edge_dir) = e.curve.d1(s);
            // (A crossing that leaves nearly along the edge leaves it anywhere within the
            // fit's error over the angle between them: at the vertex there, if one is.)
            let angle = dir
                .cross(&edge_dir.try_normalize(tol::TINY).unwrap_or(*dir))
                .norm();
            let mut reach = (4.0 * vtol / angle.max(tol::TINY)).min(0.25 * h);
            // (Where the two surfaces touch the crossing has no place of its own: it ends
            // at the vertex they touch at.)
            let on = c.pc.point(s);
            if along(&shell.faces[x].surf, sy, &P2::new(on.x, on.y), &q).is_none() {
                reach = 0.25 * h;
            }
            for k in 0..2 {
                let past = if k == 0 { s <= e.t[0] } else { s >= e.t[1] };
                if past || (shell.verts[e.v[k]].p - at).norm() <= reach {
                    let on = c.pc.point(e.t[k]);
                    let p = shell.verts[e.v[k]].p;
                    let (u, v) = sy.project(&p, Some((q.x, q.y)));
                    return Some((p, At::Vertex(e.v[k]), P2::new(on.x, on.y), P2::new(u, v)));
                }
            }
            // Where the other face's boundary passes there too, the two meet at a vertex
            // (two of a face's curves that touch at one run together a little way).
            let edges_y = || {
                shell.faces[y]
                    .loops
                    .iter()
                    .flatten()
                    .map(|c| &shell.edges[c.edge])
                    .filter(|e| !e.degenerate)
            };
            let on_both = edges_y().any(|e| {
                let s = e.curve.closest(&at, e.t[0], e.t[1]);
                (e.curve.point(s) - at).norm() <= 4.0 * vtol
            });
            if on_both {
                for k in 0..2 {
                    let p = shell.verts[e.v[k]].p;
                    if (p - at).norm() <= 64.0 * vtol && edges_y().any(|o| o.v.contains(&e.v[k])) {
                        let on = c.pc.point(e.t[k]);
                        let (u, v) = sy.project(&p, Some((q.x, q.y)));
                        return Some((p, At::Vertex(e.v[k]), P2::new(on.x, on.y), P2::new(u, v)));
                    }
                }
            }
            let on = c.pc.point(s);
            Some((at, At::Edge(c.edge, s), P2::new(on.x, on.y), q))
        };
        let edge_faces = shell.edge_faces();
        let mut traces: Vec<Trace> = Vec::new();
        let mut on_face: Vec<Vec<(usize, usize)>> = vec![Vec::new(); nf];
        let (mut seeds, mut lost, mut open) = (0, 0, 0);
        let mut hugging = 0;
        let mut jobs_why: std::collections::BTreeMap<&str, usize> = Default::default();
        let mut short = 0;
        let why = std::cell::RefCell::new(std::collections::BTreeMap::<&str, usize>::new());
        let mut lost_on = vec![0usize; nf];
        for fi in (0..nf).filter(|&fi| live[fi]) {
            let sf = &shell.faces[fi].surf;
            let (lo, hi) = boxes[fi];
            let span = hi - lo;
            let scaled = |q: &P2| P2::new((q.x - lo.x) / span.x, (q.y - lo.y) / span.y);
            let flag = |i: usize, j: usize| cover[fi].0[j * (NODES + 1) + i];
            for j in 0..=NODES {
                for i in 0..=NODES {
                    for (i2, j2) in [(i + 1, j), (i, j + 1)] {
                        if i2 > NODES || j2 > NODES {
                            continue;
                        }
                        let (Some(a), Some(z)) = (flag(i, j), flag(i2, j2)) else {
                            continue;
                        };
                        if a == z {
                            continue;
                        }
                        let (mut qa, mut qz) = (node(fi, i, j), node(fi, i2, j2));
                        let mid = scaled(&nalgebra::center(&qa, &qz));
                        // (A crossing already traced by here.)
                        let near = on_face[fi].iter().any(|&(t, slot)| {
                            traces[t].q[slot].windows(2).any(|w| {
                                let (a, z) = (scaled(&w[0]), scaled(&w[1]));
                                let d = z - a;
                                let s = ((mid - a).dot(&d) / d.norm_squared().max(tol::TINY))
                                    .clamp(0.0, 1.0);
                                (a + d * s - mid).norm() <= 2.0 / NODES as f64
                            })
                        });
                        if near {
                            continue;
                        }
                        seeds += 1;
                        for _ in 0..8 {
                            let m = nalgebra::center(&qa, &qz);
                            if covered(fi, &m) == a {
                                qa = m;
                            } else {
                                qz = m;
                            }
                        }
                        let q0 = nalgebra::center(&qa, &qz);
                        let p0 = sf.eval(q0.x, q0.y);
                        // The face that crosses this one there: the nearest that does.
                        let mut others: Vec<(f64, usize, P2)> = (0..nf)
                            .filter(|&g| g != fi && live[g] && cover[g].1.contains(&p0))
                            .filter_map(|g| {
                                let sg = &shell.faces[g].surf;
                                let (u, v) = sg.project(&p0, None);
                                let d = (sg.eval(u, v) - p0).norm();
                                (d <= 0.02 * self.size && within(&polys[g], &P2::new(u, v)))
                                    .then_some((d, g, P2::new(u, v)))
                            })
                            .collect();
                        others.sort_by(|a, z| a.0.total_cmp(&z.0));
                        if shown == Some(fi) {
                            let mut all: Vec<(f64, usize, bool)> = (0..nf)
                                .filter(|&g| g != fi)
                                .map(|g| {
                                    let sg = &shell.faces[g].surf;
                                    let (u, v) = sg.project(&p0, None);
                                    (
                                        (sg.eval(u, v) - p0).norm(),
                                        g,
                                        within(&polys[g], &P2::new(u, v)),
                                    )
                                })
                                .collect();
                            all.sort_by(|a, z| a.0.total_cmp(&z.0));
                            eprintln!(
                                "    seed at {q0:?} = {p0:?}: nearest faces (distance, face, within, live) {:?}",
                                all.iter()
                                    .take(6)
                                    .map(|a| (a.0, a.1, a.2, live[a.1]))
                                    .collect::<Vec<_>>()
                            );
                        }
                        if others.is_empty() {
                            *why.borrow_mut().entry("no face near").or_default() += 1;
                        }
                        let start = others.into_iter().find_map(|(_, g, mut qg)| {
                            let sg = &shell.faces[g].surf;
                            let mut qf = q0;
                            let note = |w: &'static str| {
                                *why.borrow_mut().entry(w).or_default() += 1;
                                if shown == Some(fi) {
                                    eprintln!("      face {g}: {w}");
                                }
                            };
                            let Some(p) = onto(sf, sg, &mut qf, &mut qg, close) else {
                                note("not brought together");
                                return None;
                            };
                            if along(sf, sg, &qf, &qg).is_none() {
                                note("touching");
                                return None;
                            }
                            let shared = face_edges[fi]
                                .iter()
                                .filter(|e| face_edges[g].contains(e))
                                .any(|&e| {
                                    let e = &shell.edges[e];
                                    let s = e.curve.closest(&p, e.t[0], e.t[1]);
                                    (e.curve.point(s) - p).norm() <= 4.0 * vtol
                                });
                            if shared {
                                note("on a shared edge");
                            } else if (p - p0).norm() > 0.02 * self.size {
                                note("far");
                            } else if !within(&polys[fi], &qf) {
                                note("off this face");
                            } else if !within(&polys[g], &qg) {
                                note("off the other");
                            }
                            ((p - p0).norm() <= 0.02 * self.size
                                && !shared
                                && within(&polys[fi], &qf)
                                && within(&polys[g], &qg))
                            .then_some((g, qf, qg, p))
                        });
                        let Some(first) = start else {
                            lost += 1;
                            lost_on[fi] += 1;
                            continue;
                        };
                        // The crossing there, then on across each edge it leaves a face by.
                        let mut jobs = std::collections::VecDeque::from([(
                            fi, first.0, first.1, first.2, first.3, None, None,
                        )]);
                        for _ in 0..400 {
                            let Some((fa, g, qf0, qg0, p0, came, entry)) = jobs.pop_front() else {
                                break;
                            };
                            let sf = &shell.faces[fa].surf;
                            // (Two faces meet along an edge they share: no crossing.)
                            let beside = face_edges[fa]
                                .iter()
                                .filter(|e| face_edges[g].contains(e))
                                .any(|&e| {
                                    let e = &shell.edges[e];
                                    let s = e.curve.closest(&p0, e.t[0], e.t[1]);
                                    (e.curve.point(s) - p0).norm() <= 4.0 * vtol
                                });
                            if shown == Some(fa) || shown == Some(g) {
                                eprintln!(
                                    "    job: cells {fa} and {g} at {p0:.4?}, on a shared edge {beside}"
                                );
                                for &e in
                                    face_edges[fa].iter().filter(|e| face_edges[g].contains(e))
                                {
                                    let ed = &shell.edges[e];
                                    let s = ed.curve.closest(&p0, ed.t[0], ed.t[1]);
                                    eprintln!(
                                        "      shared edge {e} over {:?}: nearest at {s:.4}, {:.2e} away; its ends {:.2e} and {:.2e} away",
                                        ed.t,
                                        (ed.curve.point(s) - p0).norm(),
                                        (shell.verts[ed.v[0]].p - p0).norm(),
                                        (shell.verts[ed.v[1]].p - p0).norm()
                                    );
                                }
                            }
                            if beside || fa == g {
                                *jobs_why.entry("on a shared edge").or_default() += 1;
                                continue;
                            }
                            // (The crossing may be traced already, from a seed off it.)
                            let again = on_face[fa].iter().any(|&(t, _)| {
                                traces[t].f.contains(&g)
                                    && traces[t].p.windows(2).any(|w| {
                                        let d = w[1] - w[0];
                                        let s = ((p0 - w[0]).dot(&d)
                                            / d.norm_squared().max(tol::TINY))
                                        .clamp(0.0, 1.0);
                                        (w[0] + d * s - p0).norm() <= 0.5 * h
                                    })
                            });
                            if again {
                                *jobs_why.entry("traced already").or_default() += 1;
                                if shown == Some(fa) || shown == Some(g) {
                                    eprintln!("      traced already");
                                }
                                continue;
                            }
                            let sg = &shell.faces[g].surf;
                            // Each way along it to where it leaves a face.
                            let mut ways: Vec<(Vec<(P2, P2, P3)>, usize)> = Vec::new();
                            let mut closed = false;
                            for way in [1.0, -1.0] {
                                if closed {
                                    break;
                                }
                                let mut run: Vec<(P2, P2, P3)> = Vec::new();
                                let (mut qf, mut qg, mut p) = (qf0, qg0, p0);
                                // (Where the faces touch at the start, a crossing that came
                                // here across an edge goes on the way it came.)
                                let mut dir = match (along(sf, sg, &qf, &qg), came) {
                                    (Some(t), Some(d)) if way > 0.0 => {
                                        if t.dot(&d) < 0.0 {
                                            -t
                                        } else {
                                            t
                                        }
                                    }
                                    (Some(t), Some(d)) => {
                                        if t.dot(&d) < 0.0 {
                                            t
                                        } else {
                                            -t
                                        }
                                    }
                                    (Some(t), None) => t * way,
                                    (None, Some(d)) if way > 0.0 => d,
                                    _ => continue,
                                };
                                let mut end = None;
                                let mut touching = 0;
                                for n in 0..4000 {
                                    let mut tried = None;
                                    let mut len = h;
                                    for _ in 0..6 {
                                        let (Some(df), Some(dg)) =
                                            (step_of(sf, &qf, &dir), step_of(sg, &qg, &dir))
                                        else {
                                            break;
                                        };
                                        let (mut nf_, mut ng) = (qf + df * len, qg + dg * len);
                                        if let Some(np) = onto(sf, sg, &mut nf_, &mut ng, close)
                                            && (np - p).norm() <= 2.0 * len
                                            && (np - p).dot(&dir) > 0.0
                                        {
                                            tried = Some((nf_, ng, np));
                                            break;
                                        }
                                        len *= 0.5;
                                    }
                                    let Some((mut nq, mut ng, mut np)) = tried else {
                                        break;
                                    };
                                    // (Beside the edge it came in by, the face's polygon
                                    // can't tell which side a point is on.)
                                    let outside = |nq: &P2, ng: &P2| {
                                        let entering = || {
                                            entry.is_some_and(|e: usize| {
                                                let e = &shell.edges[e];
                                                let x = sf.eval(nq.x, nq.y);
                                                let s = e.curve.closest(&x, e.t[0], e.t[1]);
                                                (e.curve.point(s) - x).norm() <= 0.02 * h
                                            })
                                        };
                                        [
                                            !within(&polys[fa], nq) && !entering(),
                                            !within(&polys[g], ng),
                                        ]
                                    };
                                    let mut out = outside(&nq, &ng);
                                    if out[0] || out[1] {
                                        // The step halved down to where it leaves: an edge that
                                        // lies in the other surface gives the solve no point
                                        // of its own.
                                        let (mut lo, mut hi) = (0.0, len);
                                        for _ in 0..40 {
                                            if hi - lo <= 0.25 * vtol {
                                                break;
                                            }
                                            let mid = 0.5 * (lo + hi);
                                            let (Some(df), Some(dg)) =
                                                (step_of(sf, &qf, &dir), step_of(sg, &qg, &dir))
                                            else {
                                                break;
                                            };
                                            let (mut mf, mut mg) = (qf + df * mid, qg + dg * mid);
                                            let Some(mp) = onto(sf, sg, &mut mf, &mut mg, close)
                                            else {
                                                break;
                                            };
                                            let o = outside(&mf, &mg);
                                            if o[0] || o[1] {
                                                (hi, nq, ng, np, out) = (mid, mf, mg, mp, o);
                                            } else {
                                                lo = mid;
                                            }
                                        }
                                        if (shown == Some(fa) || shown == Some(g)) && n < 3 {
                                            eprintln!(
                                                "      step {n}: out {out:?} at {:.3e} from the start, step {len:.3e}, dir {dir:.3?}, came {came:.3?}, along {:.3?}",
                                                (np - p0).norm(),
                                                along(sf, sg, &qf, &qg)
                                            );
                                        }
                                        // (Past both at one step: the face it leaves first,
                                        // the one whose boundary it meets nearer.)
                                        let first = if out[0] && out[1] {
                                            let far = |x: usize, y: usize, qy: P2| {
                                                leave(x, y, &np, qy, &dir)
                                                    .map_or(f64::INFINITY, |e| (e.0 - p).norm())
                                            };
                                            far(fa, g, ng) <= far(g, fa, nq)
                                        } else {
                                            out[0]
                                        };
                                        let (x, y, qy) =
                                            if first { (fa, g, ng) } else { (g, fa, nq) };
                                        end = leave(x, y, &np, qy, &dir).map(|(p, at, qx, qy)| {
                                            // (On across the edge: the face beyond it there.)
                                            if shown == Some(x) || shown == Some(y) {
                                                eprintln!(
                                                    "      leaves cell {x} at {at:?}, its faces and whether live {:?}",
                                                    match at {
                                                        At::Edge(e, _) => edge_faces[e]
                                                            .iter()
                                                            .map(|&f| (f, live[f]))
                                                            .collect(),
                                                        _ => Vec::new(),
                                                    }
                                                );
                                            }
                                            if let At::Edge(e, s) = at
                                                && let Some(&beyond) = edge_faces[e]
                                                    .iter()
                                                    // (Whether or not its nodes found it
                                                    // covered whole: a corner under the
                                                    // grid may not be.)
                                                    .find(|&&f| f != x)
                                                && let Some(c) = shell.faces[beyond]
                                                    .loops
                                                    .iter()
                                                    .flatten()
                                                    .find(|c| c.edge == e)
                                            {
                                                let on = c.pc.point(s);
                                                jobs.push_back((
                                                    beyond,
                                                    y,
                                                    P2::new(on.x, on.y),
                                                    qy,
                                                    p,
                                                    Some(dir),
                                                    Some(e),
                                                ));
                                            }
                                            let (ef, eg) = if first { (qx, qy) } else { (qy, qx) };
                                            (ef, eg, p, at)
                                        });
                                        break;
                                    }
                                    if n > 2 && (np - p0).norm() <= 0.75 * len && way > 0.0 {
                                        closed = true;
                                        break;
                                    }
                                    // (Where the faces touch the crossing has no direction of
                                    // its own: the one it came by carries it a few steps.)
                                    if let Some(t) = along(sf, sg, &nq, &ng) {
                                        dir = if t.dot(&dir) < 0.0 { -t } else { t };
                                        touching = 0;
                                    } else {
                                        dir = (np - p).normalize();
                                        touching += 1;
                                        if touching > TOUCHING {
                                            break;
                                        }
                                    }
                                    run.push((nq, ng, np));
                                    (qf, qg, p) = (nq, ng, np);
                                }
                                let at = match end {
                                    Some((ef, eg, ep, at)) => {
                                        // (Points nearer the end than a step's tenth would
                                        // make the curve through them fold.)
                                        while run
                                            .last()
                                            .is_some_and(|l| (l.2 - ep).norm() < 0.1 * h)
                                        {
                                            run.pop();
                                        }
                                        run.push((ef, eg, ep));
                                        node_at(&mut nodes, vtol, ep, at)
                                    }
                                    None if closed => node_at(&mut nodes, vtol, p0, At::Free),
                                    None => {
                                        open += 1;
                                        node_at(&mut nodes, vtol, p, At::Free)
                                    }
                                };
                                if shown == Some(fa) || shown == Some(g) {
                                    eprintln!(
                                        "      way {way}: {} points to {:.4?}, node {at} {:?}, start within {:?}",
                                        run.len(),
                                        run.last().map(|r| r.2),
                                        nodes[at].1,
                                        [within(&polys[fa], &qf0), within(&polys[g], &qg0)]
                                    );
                                }
                                ways.push((run, at));
                            }
                            if ways.is_empty() {
                                *jobs_why.entry("touching at the start").or_default() += 1;
                                continue;
                            }
                            let mut all: Vec<(P2, P2, P3)> = Vec::new();
                            let ends = if closed {
                                all.push((qf0, qg0, p0));
                                all.extend(ways[0].0.iter().copied());
                                all.push((qf0, qg0, p0));
                                [ways[0].1, ways[0].1]
                            } else if ways.len() == 2 {
                                all.extend(ways[1].0.iter().rev().copied());
                                all.push((qf0, qg0, p0));
                                all.extend(ways[0].0.iter().copied());
                                [ways[1].1, ways[0].1]
                            } else {
                                all.push((qf0, qg0, p0));
                                all.extend(ways[0].0.iter().copied());
                                let first = node_at(&mut nodes, vtol, p0, At::Free);
                                [first, ways[0].1]
                            };
                            if all.len() < 2 {
                                continue;
                            }
                            // (Along the boundaries of both its faces it is where their
                            // edges run together, no crossing.)
                            let hugs = |face: usize| {
                                let inner = &all[1..all.len() - 1];
                                let on = inner
                                    .iter()
                                    .filter(|a| {
                                        face_edges[face].iter().any(|&e| {
                                            let e = &shell.edges[e];
                                            !e.degenerate && {
                                                let s = e.curve.closest(&a.2, e.t[0], e.t[1]);
                                                (e.curve.point(s) - a.2).norm() <= 4.0 * vtol
                                            }
                                        })
                                    })
                                    .count();
                                2 * on > inner.len()
                            };
                            // (Kept either way, so that it is not traced again.)
                            let mut dead = hugs(fa) && hugs(g);
                            if dead {
                                hugging += 1;
                            }
                            // (Out from a vertex and back to it: a corner's sliver.)
                            if !closed && ends[0] == ends[1] {
                                short += 1;
                                dead = true;
                            }
                            on_face[fa].push((traces.len(), 0));
                            on_face[g].push((traces.len(), 1));
                            traces.push(Trace {
                                f: [fa, g],
                                q: [
                                    all.iter().map(|a| a.0).collect(),
                                    all.iter().map(|a| a.1).collect(),
                                ],
                                p: all.iter().map(|a| a.2).collect(),
                                ends,
                                cuts: Vec::new(),
                                dead,
                            });
                        }
                    }
                }
            }
        }
        if debug {
            eprintln!(
                "  crossings: starts passed over {jobs_why:?}; candidates turned down {:?}; seeds lost by face {:?}",
                why.borrow(),
                lost_on
                    .iter()
                    .enumerate()
                    .filter(|l| *l.1 > 0)
                    .collect::<Vec<_>>()
            );
            eprintln!(
                "  crossings: {} traced from {seeds} seeds ({lost} with no crossing found, {open} ends within a face, {hugging} along both faces' edges, {short} back to their vertex){}, by {:.1} s",
                traces.len(),
                "",
                t0.elapsed().as_secs_f64()
            );
        }
        if debug {
            let mut by: std::collections::BTreeMap<(usize, usize), Vec<usize>> = Default::default();
            for (k, t) in traces.iter().enumerate() {
                by.entry((t.f[0].min(t.f[1]), t.f[0].max(t.f[1])))
                    .or_default()
                    .push(k);
            }
            for (pair, ts) in by.iter().filter(|b| b.1.len() > 1).take(12) {
                eprintln!(
                    "    faces {pair:?} have {} crossings: {:?}",
                    ts.len(),
                    ts.iter()
                        .map(|&k| {
                            let t = &traces[k];
                            format!(
                                "{} points from {:?} {:.3?} to {:?} {:.3?}",
                                t.p.len(),
                                nodes[t.ends[0]].1,
                                t.p[0],
                                nodes[t.ends[1]].1,
                                t.p[t.p.len() - 1]
                            )
                        })
                        .collect::<Vec<_>>()
                );
            }
        }
        // Where two crossings of a face cross: a point of three faces.
        let mut triples = 0;
        for fi in 0..nf {
            for a in 0..on_face[fi].len() {
                for z in a + 1..on_face[fi].len() {
                    let ((ta, sa), (tz, sz)) = (on_face[fi][a], on_face[fi][z]);
                    if traces[ta].dead || traces[tz].dead {
                        continue;
                    }
                    let mut found: Vec<(usize, f64, usize, f64)> = Vec::new();
                    for (i, w) in traces[ta].q[sa].windows(2).enumerate() {
                        for (j, x) in traces[tz].q[sz].windows(2).enumerate() {
                            let (d, e) = (w[1] - w[0], x[1] - x[0]);
                            let det = d.x * e.y - d.y * e.x;
                            if det.abs() <= f64::MIN_POSITIVE {
                                continue;
                            }
                            let r = x[0] - w[0];
                            let s = (r.x * e.y - r.y * e.x) / det;
                            let t = (r.x * d.y - r.y * d.x) / det;
                            if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
                                found.push((i, s, j, t));
                            }
                        }
                    }
                    for (i, s, j, t) in found {
                        let (g, hh) = (traces[ta].f[1 - sa], traces[tz].f[1 - sz]);
                        if g == hh {
                            continue;
                        }
                        // (Two crossings leaving a node they share cross by their chords
                        // beside it: the node is their point of three faces.)
                        let about = traces[ta].p[i] + (traces[ta].p[i + 1] - traces[ta].p[i]) * s;
                        let shared = traces[ta]
                            .ends
                            .iter()
                            .filter(|n| traces[tz].ends.contains(n))
                            .any(|&n| (nodes[n].0 - about).norm() <= 3.0 * h);
                        if shared {
                            continue;
                        }
                        let lerp = |v: &[P2], k: usize, s: f64| v[k] + (v[k + 1] - v[k]) * s;
                        let mut qf = lerp(&traces[ta].q[sa], i, s);
                        let mut qg = lerp(&traces[ta].q[1 - sa], i, s);
                        let mut qh = lerp(&traces[tz].q[1 - sz], j, t);
                        let (sf, sg, sh) = (
                            &shell.faces[fi].surf,
                            &shell.faces[g].surf,
                            &shell.faces[hh].surf,
                        );
                        let mut at = None;
                        for _ in 0..24 {
                            let (pf, fu, fv) = sf.d1(qf.x, qf.y);
                            let (pg, gu, gv) = sg.d1(qg.x, qg.y);
                            let (ph, hu, hv) = sh.d1(qh.x, qh.y);
                            let (r1, r2) = (pf - pg, pf - ph);
                            if r1.norm().max(r2.norm()) <= close {
                                at = Some(pf);
                                break;
                            }
                            let mut m = nalgebra::Matrix6::<f64>::zeros();
                            for k in 0..3 {
                                m[(k, 0)] = fu[k];
                                m[(k, 1)] = fv[k];
                                m[(k, 2)] = -gu[k];
                                m[(k, 3)] = -gv[k];
                                m[(k + 3, 0)] = fu[k];
                                m[(k + 3, 1)] = fv[k];
                                m[(k + 3, 4)] = -hu[k];
                                m[(k + 3, 5)] = -hv[k];
                            }
                            let r = nalgebra::Vector6::new(r1.x, r1.y, r1.z, r2.x, r2.y, r2.z);
                            let Some(step) = m.lu().solve(&r) else {
                                break;
                            };
                            qf -= V2::new(step[0], step[1]);
                            qg -= V2::new(step[2], step[3]);
                            qh -= V2::new(step[4], step[5]);
                        }
                        let Some(p) = at else {
                            continue;
                        };
                        // A point a quarter step from one crossing's end is that end: the
                        // other crossing arrives there.
                        let ending = |t: usize| {
                            let tr = &traces[t];
                            [(tr.p[0], tr.ends[0]), (tr.p[tr.p.len() - 1], tr.ends[1])]
                                .into_iter()
                                .find(|e| (e.0 - p).norm() <= 0.25 * h)
                                .map(|e| e.1)
                        };
                        let id = match ending(ta).or(ending(tz)) {
                            Some(id) => id,
                            None => node_at(&mut nodes, vtol, p, At::Free),
                        };
                        triples += 1;
                        let mut put = |t: usize, k: usize, s: f64, qs: [P2; 2]| {
                            let tr = &mut traces[t];
                            let ended = tr.ends.contains(&id)
                                && ((tr.p[0] - p).norm() <= 0.25 * h
                                    || (tr.p[tr.p.len() - 1] - p).norm() <= 0.25 * h);
                            if !ended && !tr.cuts.iter().any(|c| c.2 == id) {
                                tr.cuts.push((k, s, id, qs));
                            }
                        };
                        let qa = if sa == 0 { [qf, qg] } else { [qg, qf] };
                        let qz = if sz == 0 { [qf, qh] } else { [qh, qf] };
                        put(ta, i, s, qa);
                        put(tz, j, t, qz);
                    }
                }
            }
        }
        // The crossings' pieces between their nodes: an edge each.
        let mut out = Body::default();
        // Two edges of the contact set that cross (a body's edge at the motion's start and
        // at its end, of a body or motion with a symmetry): one node, on both.
        let mut also: Vec<(usize, usize, f64)> = Vec::new();
        let mut merged: Vec<usize> = (0..nodes.len()).collect();
        for b in 0..nodes.len() {
            let At::Edge(eb, sb) = nodes[b].1 else {
                continue;
            };
            let into = (0..b).find(|&a| {
                merged[a] == a
                    && matches!(nodes[a].1, At::Edge(ea, _) if ea != eb)
                    && (nodes[a].0 - nodes[b].0).norm() <= vtol
            });
            if let Some(a) = into {
                merged[b] = a;
                also.push((a, eb, sb));
            }
        }
        for tr in &mut traces {
            for e in &mut tr.ends {
                *e = merged[*e];
            }
            for c in &mut tr.cuts {
                c.2 = merged[c.2];
            }
        }
        let nodes = nodes;
        let mut verts = Verts::default();
        let mut along_edges = 0;
        // Per face: its cuts as (edge, its curve in the face, its nodes).
        // The contact set's edges cut at the nodes on them.
        let mut on_edge: Vec<Vec<(f64, usize)>> = vec![Vec::new(); shell.edges.len()];
        for (n, node) in nodes.iter().enumerate() {
            if let At::Edge(e, s) = node.1
                && merged[n] == n
            {
                on_edge[e].push((s, n));
            }
        }
        for &(n, e, s) in &also {
            on_edge[e].push((s, n));
        }
        for l in &mut on_edge {
            l.sort_by(|a, z| a.0.total_cmp(&z.0));
        }
        let mut parts: HashMap<(usize, usize), usize> = HashMap::new();
        // Per face: its cuts as (edge, its curve in the face, its nodes, the edge's range).
        let mut cuts_on: Vec<Vec<(usize, Curve, [usize; 2], [f64; 2])>> = vec![Vec::new(); nf];
        for tr in traces.iter_mut().filter(|t| !t.dead) {
            tr.cuts
                .sort_by(|a, z| (a.0 as f64 + a.1).total_cmp(&(z.0 as f64 + z.1)));
            let mut runs: Vec<(Vec<(P2, P2, P3)>, [usize; 2])> = Vec::new();
            let mut now: Vec<(P2, P2, P3)> = Vec::new();
            let mut from = tr.ends[0];
            let mut next = 0;
            for k in 0..tr.p.len() {
                now.push((tr.q[0][k], tr.q[1][k], tr.p[k]));
                while next < tr.cuts.len() && tr.cuts[next].0 == k {
                    let c = tr.cuts[next];
                    let p = nodes[c.2].0;
                    while now.len() > 1 && (now[now.len() - 1].2 - p).norm() < 0.1 * h {
                        now.pop();
                    }
                    now.push((c.3[0], c.3[1], p));
                    runs.push((std::mem::take(&mut now), [from, c.2]));
                    now.push((c.3[0], c.3[1], p));
                    from = c.2;
                    next += 1;
                }
            }
            runs.push((now, [from, tr.ends[1]]));
            for (mut run, ends) in runs {
                // (A point within a step's tenth of the one before folds the curve.)
                let mut k = 1;
                while k + 1 < run.len() {
                    if (run[k].2 - run[k - 1].2).norm() < 0.1 * h {
                        run.remove(k);
                    } else {
                        k += 1;
                    }
                }
                if run.len() < 2 || (run.len() == 2 && (run[0].2 - run[1].2).norm() <= vtol) {
                    continue;
                }
                let mut at = vec![0.0];
                for w in run.windows(2) {
                    at.push(at[at.len() - 1] + (w[1].2 - w[0].2).norm().max(tol::TINY));
                }
                // A crossing along an edge of one of its faces is that edge, a cut of the
                // other face only.
                let lies_on = (0..2).find_map(|slot| {
                    let (pa, pz) = (nodes[ends[0]].0, nodes[ends[1]].0);
                    let mid = run[run.len() / 2].2;
                    face_edges[tr.f[slot]]
                        .iter()
                        .copied()
                        .find(|&e| {
                            let ed = &shell.edges[e];
                            !ed.degenerate
                                && {
                                    let (va, vz) = (shell.verts[ed.v[0]].p, shell.verts[ed.v[1]].p);
                                    let near = |p: P3, q: P3| (p - q).norm() <= 4.0 * vtol;
                                    (near(pa, va) && near(pz, vz)) || (near(pa, vz) && near(pz, va))
                                }
                                && on_edge[e].is_empty()
                                && {
                                    let s = ed.curve.closest(&mid, ed.t[0], ed.t[1]);
                                    (ed.curve.point(s) - mid).norm() <= 4.0 * vtol
                                }
                        })
                        .map(|e| (slot, e))
                });
                if let Some((slot, e)) = lies_on {
                    let ed = &shell.edges[e];
                    let other = tr.f[1 - slot];
                    let so = &shell.faces[other].surf;
                    let ts: Vec<f64> = (0..=16)
                        .map(|k| ed.t[0] + (ed.t[1] - ed.t[0]) * k as f64 / 16.0)
                        .collect();
                    let mut hint: Option<(f64, f64)> = None;
                    let uv: Vec<P3> = ts
                        .iter()
                        .map(|&t| {
                            let p = ed.curve.point(t);
                            // (From the crossing's own point nearest: the sheet may fold.)
                            let near = run
                                .iter()
                                .min_by(|a, z| (a.2 - p).norm().total_cmp(&(z.2 - p).norm()))
                                .map(|r| if slot == 0 { r.1 } else { r.0 });
                            let from = hint.or(near.map(|q| (q.x, q.y)));
                            let (u, v) = so.project(&p, from);
                            hint = Some((u, v));
                            P3::new(u, v, 0.0)
                        })
                        .collect();
                    let v = [
                        verts.shell(&mut out, shell, ed.v[0]),
                        verts.shell(&mut out, shell, ed.v[1]),
                    ];
                    let edge = *parts.entry((e, 0)).or_insert_with(|| {
                        out.edges.push(Edge {
                            curve: ed.curve.clone(),
                            t: ed.t,
                            v,
                            degenerate: false,
                            tol: ed.tol.max(vtol),
                        });
                        out.edges.len() - 1
                    });
                    let on_nodes = if (nodes[ends[0]].0 - shell.verts[ed.v[0]].p).norm()
                        <= (nodes[ends[1]].0 - shell.verts[ed.v[0]].p).norm()
                    {
                        ends
                    } else {
                        [ends[1], ends[0]]
                    };
                    cuts_on[other].push((
                        edge,
                        Curve::Nurbs(Rc::new(NurbsCurve::interpolate(&uv, &ts, 3, None, None))),
                        on_nodes,
                        ed.t,
                    ));
                    along_edges += 1;
                    continue;
                }
                let deg = 3.min(run.len() - 1);
                let pts: Vec<P3> = run.iter().map(|r| r.2).collect();
                let v = ends.map(|n| verts.node(&mut out, shell, &nodes, n, vtol));
                out.edges.push(Edge {
                    curve: Curve::Nurbs(Rc::new(NurbsCurve::interpolate(
                        &pts, &at, deg, None, None,
                    ))),
                    t: [0.0, at[at.len() - 1]],
                    v,
                    degenerate: false,
                    tol: vtol,
                });
                for slot in 0..2 {
                    let uv: Vec<P3> = run
                        .iter()
                        .map(|r| {
                            let q = if slot == 0 { r.0 } else { r.1 };
                            P3::new(q.x, q.y, 0.0)
                        })
                        .collect();
                    cuts_on[tr.f[slot]].push((
                        out.edges.len() - 1,
                        Curve::Nurbs(Rc::new(NurbsCurve::interpolate(&uv, &at, deg, None, None))),
                        ends,
                        [0.0, at[at.len() - 1]],
                    ));
                }
            }
        }
        let (mut pieces, mut kept, mut whole) = (0, 0, 0);
        let mut made_from: Vec<usize> = Vec::new();
        let mut pruned: Vec<(usize, usize)> = Vec::new();
        for fi in (0..nf).filter(|&fi| live[fi] || !cuts_on[fi].is_empty()) {
            let f = &shell.faces[fi];
            let mut boundary: Vec<Vec<Piece>> = Vec::new();
            for l in &f.loops {
                let mut arcs: Vec<Piece> = Vec::new();
                for c in l {
                    let e = &shell.edges[c.edge];
                    let mut stops: Vec<(f64, Option<usize>)> = vec![(e.t[0], None)];
                    stops.extend(on_edge[c.edge].iter().map(|&(s, n)| (s, Some(n))));
                    stops.push((e.t[1], None));
                    let mut of: Vec<Piece> = Vec::new();
                    for k in 0..stops.len() - 1 {
                        let mut end = |stop: (f64, Option<usize>), which: usize| match stop.1 {
                            Some(n) => verts.node(&mut out, shell, &nodes, n, vtol),
                            None => verts.shell(&mut out, shell, e.v[which]),
                        };
                        let v = [end(stops[k], 0), end(stops[k + 1], 1)];
                        let t = [stops[k].0, stops[k + 1].0];
                        let edge = *parts.entry((c.edge, k)).or_insert_with(|| {
                            out.edges.push(Edge {
                                curve: e.curve.clone(),
                                t,
                                v,
                                degenerate: e.degenerate,
                                tol: e.tol,
                            });
                            out.edges.len() - 1
                        });
                        of.push(Piece {
                            edge,
                            fwd: c.fwd,
                            pc: c.pc.clone(),
                            t,
                            v: if c.fwd { v } else { [v[1], v[0]] },
                            cut: false,
                            deg: e.degenerate,
                        });
                    }
                    if !c.fwd {
                        of.reverse();
                    }
                    arcs.extend(of);
                }
                boundary.push(arcs);
            }
            // The cuts that reach the boundary or one another at both ends.
            let anchored: std::collections::HashSet<usize> =
                boundary.iter().flatten().flat_map(|a| a.v).collect();
            let mut cuts: Vec<Piece> = cuts_on[fi]
                .iter()
                .map(|(edge, pc, _, range)| Piece {
                    edge: *edge,
                    fwd: true,
                    pc: pc.clone(),
                    t: *range,
                    v: out.edges[*edge].v,
                    cut: true,
                    deg: false,
                })
                .collect();
            if debug {
                let mut uses: HashMap<usize, usize> = HashMap::new();
                for v in cuts.iter().flat_map(|c| c.v) {
                    *uses.entry(v).or_default() += 1;
                }
                for (c, from) in cuts.iter().zip(&cuts_on[fi]) {
                    for k in 0..2 {
                        if !anchored.contains(&c.v[k]) && uses[&c.v[k]] == 1 {
                            let n = from.2[k];
                            eprintln!(
                                "    cell {fi}: a cut of {:.3} ends loose at node {n} {:?}{}",
                                from.3[1] - from.3[0],
                                nodes[n].1,
                                match nodes[n].1 {
                                    At::Edge(e, _) => format!(
                                        ", {:.2e} and {:.2e} from its ends (h {h:.2e}, vtol {vtol:.2e}), an edge of cells {:?}",
                                        (shell.verts[shell.edges[e].v[0]].p - nodes[n].0).norm(),
                                        (shell.verts[shell.edges[e].v[1]].p - nodes[n].0).norm(),
                                        edge_faces[e]
                                            .iter()
                                            .map(|&f| (f, live[f]))
                                            .collect::<Vec<_>>()
                                    ),
                                    _ => String::new(),
                                }
                            );
                        }
                    }
                }
            }
            for _ in 0..cuts.len() {
                let mut uses: HashMap<usize, usize> = HashMap::new();
                for v in cuts.iter().flat_map(|c| c.v) {
                    *uses.entry(v).or_default() += 1;
                }
                let before = cuts.len();
                cuts.retain(|c| {
                    let keep =
                        c.v[0] != c.v[1] && c.v.iter().all(|v| anchored.contains(v) || uses[v] > 1);
                    if !keep {
                        pruned.push((fi, c.edge));
                    }
                    keep
                });
                if cuts.len() == before {
                    break;
                }
            }
            if shown == Some(fi) {
                for c in &cuts_on[fi] {
                    let other: Vec<usize> = traces
                        .iter()
                        .filter(|t| t.f.contains(&fi) && t.ends.iter().any(|e| c.2.contains(e)))
                        .map(|t| if t.f[0] == fi { t.f[1] } else { t.f[0] })
                        .collect();
                    eprintln!(
                        "    cut {} ({:.3} long) from node {} {:?} to node {} {:?}, kept {}, with one of cells {other:?}",
                        c.0,
                        c.3[1] - c.3[0],
                        c.2[0],
                        nodes[c.2[0]].1,
                        c.2[1],
                        nodes[c.2[1]].1,
                        cuts.iter().any(|x| x.edge == c.0)
                    );
                }
            }
            let as_face = |loops: &[Vec<Piece>]| Face {
                surf: f.surf.clone(),
                sense: f.sense,
                loops: loops
                    .iter()
                    .map(|l| {
                        l.iter()
                            .map(|a| Coedge {
                                edge: a.edge,
                                fwd: a.fwd,
                                pc: a.pc.clone(),
                            })
                            .collect()
                    })
                    .collect(),
            };
            if cuts.is_empty() {
                whole += 1;
                let flags = cover[fi].0.iter().flatten();
                if debug {
                    let (c, n) = (flags.clone().filter(|&&u| u).count(), flags.clone().count());
                    if 10 * c > n && 10 * c < 9 * n {
                        eprintln!(
                            "    cell {fi}: uncut with {c} of {n} nodes covered, {} cuts pruned",
                            cuts_on[fi].len()
                        );
                    }
                }
                if 2 * flags.clone().filter(|&&u| u).count() < flags.count().max(1) {
                    out.faces.push(as_face(&boundary));
                    made_from.push(fi);
                    kept += 1;
                }
                pieces += 1;
                continue;
            }
            if shown == Some(fi) {
                for (li, l) in boundary.iter().enumerate() {
                    for a in l {
                        eprintln!(
                            "    loop {li}: edge {} fwd {} v {:?} uv {:.4?} -> {:.4?}",
                            a.edge,
                            a.fwd,
                            a.v,
                            a.uv_at(0.0),
                            a.uv_at(1.0)
                        );
                    }
                }
                for a in &cuts {
                    eprintln!(
                        "    cut: edge {} v {:?} uv {:.4?} -> {:.4?} -> {:.4?}",
                        a.edge,
                        a.v,
                        a.uv_at(0.0),
                        a.uv_at(0.5),
                        a.uv_at(1.0)
                    );
                }
                eprintln!("    sense {}", f.sense);
            }
            let split = split_face(&f.surf, !f.sense, &boundary, &cuts).faces;
            if debug {
                let used: std::collections::HashSet<usize> = split
                    .iter()
                    .flatten()
                    .flatten()
                    .filter(|a| a.cut)
                    .map(|a| a.edge)
                    .collect();
                if split.is_empty() || used.len() < cuts.len() {
                    eprintln!(
                        "    cell {fi}: {} cuts kept of {}, split into {} pieces that use {} of them",
                        cuts.len(),
                        cuts_on[fi].len(),
                        split.len(),
                        used.len()
                    );
                }
            }
            for loops in split {
                pieces += 1;
                let polys: Vec<Vec<P2>> = loops
                    .iter()
                    .map(|l| {
                        l.iter()
                            .flat_map(|a| (0..8).map(move |k| a.uv_at(k as f64 / 8.0)))
                            .collect()
                    })
                    .collect();
                let inside = super::super::boolean::interior_points_of_polys(&polys);
                let under = inside.iter().filter(|q| covered(fi, q)).count();
                if shown == Some(fi) {
                    eprintln!(
                        "    piece of {} arcs ({} cuts, edges {:?}): covered at {under} of {} points {:?}",
                        loops.iter().map(|l| l.len()).sum::<usize>(),
                        loops.iter().flatten().filter(|a| a.cut).count(),
                        loops
                            .iter()
                            .flatten()
                            .filter(|a| a.cut)
                            .map(|a| a.edge)
                            .collect::<Vec<_>>(),
                        inside.len(),
                        inside
                            .iter()
                            .map(|q| (format!("{:.3} {:.3}", q.x, q.y), covered(fi, q)))
                            .collect::<Vec<_>>()
                    );
                }
                if 2 * under < inside.len().max(1) {
                    out.faces.push(as_face(&loops));
                    made_from.push(fi);
                    kept += 1;
                }
            }
        }
        if debug {
            let cut_edges: std::collections::HashSet<usize> =
                cuts_on.iter().flatten().map(|c| c.0).collect();
            let mut uses = vec![0usize; out.edges.len()];
            for c in out.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
                uses[c.edge] += 1;
            }
            let mut by: std::collections::BTreeMap<(bool, usize), usize> = Default::default();
            for (e, &u) in uses.iter().enumerate() {
                *by.entry((cut_edges.contains(&e), u)).or_default() += 1;
            }
            eprintln!("  crossings: edges by (a crossing, its faces): {by:?}");
            let mut lone: std::collections::BTreeMap<usize, (usize, usize)> = Default::default();
            for (k, f) in out.faces.iter().enumerate() {
                for c in f.loops.iter().flatten().filter(|c| uses[c.edge] == 1) {
                    let l = lone.entry(made_from[k]).or_default();
                    if cut_edges.contains(&c.edge) {
                        l.1 += 1;
                    } else {
                        l.0 += 1;
                    }
                }
            }
            eprintln!("  crossings: cells with edges of one face (its own, crossings): {lone:?}");
            for (fi, cuts) in cuts_on.iter().enumerate() {
                for c in cuts.iter().filter(|c| uses[c.0] == 1) {
                    let other: Vec<usize> = (0..nf)
                        .filter(|&g| g != fi && cuts_on[g].iter().any(|x| x.0 == c.0))
                        .collect();
                    if other.iter().all(|&g| g > fi) {
                        eprintln!(
                            "    crossing of cells {fi} and {other:?} from {:?} to {:?}, {:.3} long, has one face, of cell {:?}; pruned on {:?}",
                            nodes[c.2[0]],
                            nodes[c.2[1]],
                            c.3[1] - c.3[0],
                            out.faces
                                .iter()
                                .enumerate()
                                .filter(|(_, f)| f.loops.iter().flatten().any(|x| x.edge == c.0))
                                .map(|(k, _)| made_from[k])
                                .collect::<Vec<_>>(),
                            pruned
                                .iter()
                                .filter(|p| p.1 == c.0)
                                .map(|p| p.0)
                                .collect::<Vec<_>>()
                        );
                    }
                }
            }
            for (k, f) in out.faces.iter().enumerate() {
                let many = f
                    .loops
                    .iter()
                    .flatten()
                    .filter(|c| uses[c.edge] > 2)
                    .count();
                if many > 0 {
                    eprintln!(
                        "    kept face {k} from cell {}: {many} of its {} edges have over two faces",
                        made_from[k],
                        f.loops.iter().flatten().count()
                    );
                }
            }
        }
        let all: Vec<usize> = (0..out.faces.len()).collect();
        let mut out = contact::faces_of(&out, &all);
        let mut used = vec![0usize; out.edges.len()];
        for c in out.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
            used[c.edge] += 1;
        }
        if debug {
            eprintln!(
                "  crossings: {triples} points of three faces, {along_edges} crossings along an edge; {pieces} pieces ({whole} faces uncut), {kept} kept on {} edges, {} of them without two faces, by {:.1} s",
                out.edges.len(),
                used.iter().filter(|&&u| u != 2).count(),
                t0.elapsed().as_secs_f64()
            );
        }
        if std::env::var("CADRS_SWEEP_CONTACT").as_deref() == Ok("cutpieces") {
            return Ok(out);
        }
        super::super::boolean::assemble_shells(&mut out)
            .map_err(|e| format!("the sweep's faces don't close: {e}"))?;
        if super::super::mass::volume_for_sign(&out) < 0.0 {
            for f in &mut out.faces {
                Body::reverse_face(f);
            }
        }
        Ok(out)
    }
}

/// The trimmed body's vertices: of the contact set's kept vertices and of the nodes.
#[derive(Default)]
struct Verts {
    of_node: HashMap<usize, usize>,
    of_shell: HashMap<usize, usize>,
}

impl Verts {
    fn shell(&mut self, out: &mut Body, shell: &Body, v: usize) -> usize {
        *self.of_shell.entry(v).or_insert_with(|| {
            out.verts.push(shell.verts[v].clone());
            out.verts.len() - 1
        })
    }

    fn node(
        &mut self,
        out: &mut Body,
        shell: &Body,
        nodes: &[(P3, At)],
        n: usize,
        tol: f64,
    ) -> usize {
        if let At::Vertex(v) = nodes[n].1 {
            return self.shell(out, shell, v);
        }
        *self.of_node.entry(n).or_insert_with(|| {
            let v = out.add_vertex(nodes[n].0);
            out.verts[v].tol = tol;
            v
        })
    }
}
