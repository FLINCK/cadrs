//! The contact set of a sweep from the body itself, with no mesh: what each edge of the body
//! sweeps of the envelope, as regions of the edge's (s, t).
//!
//! A point of a sharp edge is on the envelope at t where its velocity is not strictly on one
//! side of both its faces (their leads g of opposite signs, or one zero): Adsul, Machchhar and
//! Sohoni, "Incorporating Sharp Features in the General Solid Sweep Framework" (arXiv
//! 1405.7457, section 4.1). So the edge's part of the contact set is bounded in (s, t) by the
//! curves where one face's lead is zero (there the face's own contact takes over), by the
//! edge's ends (its vertices' paths) and by the motion's start and end.

use super::*;

/// What a piece of a region's boundary in an edge's (s, t) lies on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Bound {
    /// The lead of this face of the edge is zero: its contact's sheet joins here.
    Lead(usize),
    /// The edge's start (the path of its first vertex).
    Low,
    /// The edge's end (the path of its second vertex).
    High,
    /// The motion's start.
    Start,
    /// The motion's end.
    End,
}

/// A piece of a region's boundary: what it lies on and its points in (s, t), in order.
#[derive(Clone, Debug)]
pub(crate) struct Arc {
    pub bound: Bound,
    pub pts: Vec<P2>,
}

/// A closed boundary of a part of an edge's (s, t) that is of the contact set: anticlockwise
/// about the part (`area` positive) or clockwise about a hole in one.
#[derive(Clone, Debug)]
pub(crate) struct EdgeLoop {
    pub edge: usize,
    pub arcs: Vec<Arc>,
    pub area: f64,
}

/// The nodes along s and t the leads' signs are first read at.
const GRID: (usize, usize) = (64, 256);

impl Env<'_> {
    /// The lead of the edge's k-th face at the edge's point of parameter s, at t.
    fn edge_lead(&self, edge: usize, k: usize, s: f64, t: f64) -> f64 {
        let pe = self.b.edges[edge].curve.point(s);
        let face = self.edge_faces[edge][k];
        let (u, v) = self.b.faces[face].surf.project(&pe, None);
        self.lead(face, P2::new(u, v), t)
    }

    /// Whether the edge's two faces meet at an angle all along it (at five points of it).
    fn sharp(&self, edge: usize) -> bool {
        let e = &self.b.edges[edge];
        let faces = &self.edge_faces[edge];
        if e.degenerate || faces.len() != 2 || faces[0] == faces[1] {
            return false;
        }
        (0..5).all(|i| {
            let pe = e
                .curve
                .point(e.t[0] + (e.t[1] - e.t[0]) * (i as f64 + 0.5) / 5.0);
            let n = |face: usize| {
                let (u, v) = self.b.faces[face].surf.project(&pe, None);
                self.out(face, P2::new(u, v))
            };
            n(faces[0]).cross(&n(faces[1])).norm() > tol::ANGULAR_POINT
        })
    }

    /// The parts of a sharp edge's (s, t) that are of the contact set, each by its boundary:
    /// found on a grid of the leads' signs, every point then moved onto its curve.
    pub(crate) fn edge_loops(&self, edge: usize) -> Vec<EdgeLoop> {
        if !self.sharp(edge) {
            return Vec::new();
        }
        let e = &self.b.edges[edge];
        let (n, m) = GRID;
        let s_at = |i: usize| e.t[0] + (e.t[1] - e.t[0]) * i as f64 / n as f64;
        let t_at = |j: usize| j as f64 / m as f64;
        // The two leads at the grid's nodes.
        let leads: Vec<[f64; 2]> = (0..(n + 1) * (m + 1))
            .map(|g| {
                let (s, t) = (s_at(g % (n + 1)), t_at(g / (n + 1)));
                [self.edge_lead(edge, 0, s, t), self.edge_lead(edge, 1, s, t)]
            })
            .collect();
        // A node of the grid ringed by one row of nodes outside it: whether it is in contact.
        let lead = |i: usize, j: usize| leads[(j - 1) * (n + 1) + (i - 1)];
        let real = |i: usize, j: usize| (1..=n + 1).contains(&i) && (1..=m + 1).contains(&j);
        let within = |i: usize, j: usize| {
            real(i, j) && {
                let g = lead(i, j);
                g[0] * g[1] <= 0.0
            }
        };
        let at = |i: usize, j: usize| P2::new(s_at(i - 1), t_at(j - 1));
        // Where the contact ends between two neighbouring nodes, one in and one out.
        let crossing = |a: (usize, usize), z: (usize, usize)| -> (Bound, P2) {
            let (a, z) = if within(a.0, a.1) { (a, z) } else { (z, a) };
            if !real(z.0, z.1) {
                let bound = if z.0 == 0 {
                    Bound::Low
                } else if z.0 == n + 2 {
                    Bound::High
                } else if z.1 == 0 {
                    Bound::Start
                } else {
                    Bound::End
                };
                return (bound, at(a.0, a.1));
            }
            // (The lead that is of one sign at both ends has changed sign between them.)
            let (ga, gz) = (lead(a.0, a.1), lead(z.0, z.1));
            let k = if ga[0] * gz[0] > 0.0 { 1 } else { 0 };
            let (pa, pz) = (at(a.0, a.1), at(z.0, z.1));
            let f = |w: f64| {
                let p = pa + (pz - pa) * w;
                self.edge_lead(edge, k, p.x, p.y)
            };
            let (mut lo, mut hi, mut flo) = (0.0, 1.0, ga[k]);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                let fm = f(mid);
                if (fm > 0.0) == (flo > 0.0) && fm != 0.0 {
                    (lo, flo) = (mid, fm);
                } else {
                    hi = mid;
                }
            }
            (
                Bound::Lead(self.edge_faces[edge][k]),
                pa + (pz - pa) * (0.5 * (lo + hi)),
            )
        };
        // Each square's pieces of the boundary, as pairs of its crossed sides: a side by its
        // lower node and whether it runs along t.
        type Side = (usize, usize, bool);
        let mut links: std::collections::HashMap<Side, Vec<Side>> = Default::default();
        for j in 0..m + 2 {
            for i in 0..n + 2 {
                let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                let inside = c.map(|q| within(q.0, q.1));
                let sides: [Side; 4] = [
                    (i, j, false),
                    (i + 1, j, true),
                    (i, j + 1, false),
                    (i, j, true),
                ];
                let ends = [(0, 1), (1, 2), (3, 2), (0, 3)];
                let cut: Vec<usize> = (0..4)
                    .filter(|&k| inside[ends[k].0] != inside[ends[k].1])
                    .collect();
                let mut join = |a: usize, z: usize| {
                    links.entry(sides[a]).or_default().push(sides[z]);
                    links.entry(sides[z]).or_default().push(sides[a]);
                };
                match cut.len() {
                    2 => join(cut[0], cut[1]),
                    4 => {
                        // (Two corners across from one another: joined through the middle
                        // where the middle is in contact.)
                        let mid = real(i, j) && real(i + 1, j + 1) && {
                            let p = nalgebra::center(&at(i, j), &at(i + 1, j + 1));
                            self.edge_lead(edge, 0, p.x, p.y) * self.edge_lead(edge, 1, p.x, p.y)
                                <= 0.0
                        };
                        if inside[0] == mid {
                            join(0, 1);
                            join(2, 3);
                        } else {
                            join(3, 0);
                            join(1, 2);
                        }
                    }
                    _ => {}
                }
            }
        }
        let nodes = |s: Side| {
            if s.2 {
                ((s.0, s.1), (s.0, s.1 + 1))
            } else {
                ((s.0, s.1), (s.0 + 1, s.1))
            }
        };
        let mut starts: Vec<Side> = links.keys().copied().collect();
        starts.sort_unstable();
        let mut seen: std::collections::HashSet<Side> = Default::default();
        let mut out = Vec::new();
        for start in starts {
            if !seen.insert(start) {
                continue;
            }
            let mut ring = vec![start];
            let (mut before, mut here) = (start, start);
            loop {
                let Some(&next) = links[&here]
                    .iter()
                    .find(|&&s| s != before && !seen.contains(&s))
                else {
                    break;
                };
                seen.insert(next);
                ring.push(next);
                (before, here) = (here, next);
            }
            let pts: Vec<(Bound, P2)> = ring
                .iter()
                .map(|&s| {
                    let (a, z) = nodes(s);
                    crossing(a, z)
                })
                .collect();
            let area = 0.5
                * (0..pts.len())
                    .map(|k| {
                        let (p, q) = (pts[k].1, pts[(k + 1) % pts.len()].1);
                        p.x * q.y - q.x * p.y
                    })
                    .sum::<f64>();
            // Its arcs: the stretches on one bound, from a change of bound round to it.
            let first = (0..pts.len())
                .find(|&k| pts[k].0 != pts[(k + pts.len() - 1) % pts.len()].0)
                .unwrap_or(0);
            let mut arcs: Vec<Arc> = Vec::new();
            for k in 0..pts.len() {
                let (bound, p) = pts[(first + k) % pts.len()];
                match arcs.last_mut() {
                    Some(a) if a.bound == bound => a.pts.push(p),
                    _ => arcs.push(Arc {
                        bound,
                        pts: vec![p],
                    }),
                }
            }
            out.push(EdgeLoop { edge, arcs, area });
        }
        out
    }

    /// Every sharp edge's parts of the contact set ([`Env::edge_loops`]).
    pub(crate) fn edges_loops(&self) -> Vec<EdgeLoop> {
        use rayon::prelude::*;
        (0..self.b.edges.len())
            .into_par_iter()
            .flat_map_iter(|edge| self.edge_loops(edge))
            .collect()
    }
}
