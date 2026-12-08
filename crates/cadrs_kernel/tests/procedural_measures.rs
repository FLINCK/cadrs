//! Generated solids whose volume and area follow from a formula, so every case is its own
//! oracle and no reference kernel or stored number is needed:
//!
//! - a convex prism grown by a ball (a rounded offset): Steiner's formula, V + S d + M d² +
//!   4π/3 d³ and S + 2 M d + 4π d², where M = π (h + P / 2) is the prism's mean breadth term;
//! - the same prism with its faces moved out or in and its edges kept sharp: the polygon's
//!   offset, A + P d + d² Σ tan(turn / 2), on a height h + 2 d;
//! - the prism with every edge rounded to ρ: the prism moved in by ρ, grown by a ball of ρ
//!   (the corners are balls' pieces between three rounds that meet at any angles);
//! - a prism on a convex polygon with rounded corners (lines and arcs), grown by a ball:
//!   Steiner again, with the outline's A + P ρ + π ρ² and P + 2π ρ;
//! - a polygon revolved part or all of a turn: Pappus, V = φ ∫ x dA and S = φ Σ len · x̄, with
//!   the two end caps where the turn is partial;
//! - the prism with its upright edges rounded, then grown; a rounded outline revolved (Pappus
//!   along lines and arcs); the prism less its own inset (a void: both their areas);
//! - three solids: inclusion and exclusion of their volumes; a solid cut by a plane: its halves'
//!   volumes sum to it and their areas to its area and the section's twice;
//! - two overlapping solids in general position (blocks, cylinders, cones, balls and tori): with ∂A cut by B and ∂B cut by A, the volumes
//!   and the areas of A ∪ B and A ∩ B sum to A's and B's, and so do those of A − B and B − A
//!   (areas) and A − B and A ∩ B (volume).
//!
//! `CADRS_PROC_CASES` sets the cases of each kind (default 12), `CADRS_PROC_SEED` the seed
//! (`random` for a fresh one, printed), `CADRS_PROC_CASE=i` runs case i alone. A failure prints
//! its seed, case and numbers.

use std::f64::consts::{PI, TAU};

use crate::meta_common::{self, Rng, env_num};

use cadrs_kernel::native::NativeKernel;
use cadrs_kernel::*;
use nalgebra::{Matrix3, Point2, Point3, Rotation3, Unit, Vector3};

/// Relative tolerance on volume and area: every surface made is exact, so only rounding.
const REL: f64 = 1e-9;

fn cases() -> usize {
    env_num("CADRS_PROC_CASES", 12)
}

fn seed() -> u64 {
    match std::env::var("CADRS_PROC_SEED") {
        Ok(s) if s == "random" => {
            let s = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64);
            eprintln!("CADRS_PROC_SEED={s}");
            s
        }
        Ok(s) => s.parse().expect("CADRS_PROC_SEED is a number or `random`"),
        Err(_) => 20261208,
    }
}

/// A strictly convex polygon of 3 to 8 corners, counter-clockwise, about `at`: corners on an
/// ellipse at angles at least 0.35 rad apart.
fn convex(r: &mut Rng, at: [f64; 2]) -> Vec<Point2<f64>> {
    let n = 3 + r.below(6);
    let (a, b) = (r.range(3.0, 8.0), r.range(3.0, 8.0));
    let slack = TAU - 0.35 * n as f64;
    let mut cuts: Vec<f64> = (0..n).map(|_| r.unit()).collect();
    let total: f64 = cuts.iter().sum();
    // (No gap over 0.8 of a half turn, so the centre stays inside.)
    cuts.iter_mut().for_each(|c| *c = 0.35 + slack * *c / total);
    if cuts.iter().any(|c| *c > 0.8 * PI) {
        return convex(r, at);
    }
    let mut angle = r.range(0.0, TAU);
    cuts.iter()
        .map(|c| {
            angle += c;
            Point2::new(at[0] + a * angle.cos(), at[1] + b * angle.sin())
        })
        .collect()
}

fn polygon(p: &[Point2<f64>]) -> Loop {
    Loop {
        curves: (0..p.len())
            .map(|i| Curve2::Line {
                a: p[i],
                b: p[(i + 1) % p.len()],
                source: None,
            })
            .collect(),
    }
}

fn region(p: &[Point2<f64>]) -> Region {
    Region {
        outer: polygon(p),
        holes: vec![],
        source: None,
    }
}

/// A polygon's area, perimeter and Σ tan(turn / 2) over its corners.
fn measures(p: &[Point2<f64>]) -> (f64, f64, f64) {
    let n = p.len();
    let (mut area, mut around, mut tans) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
        area += (a.x * b.y - b.x * a.y) / 2.0;
        around += (b - a).norm();
        let (u, v) = ((b - a).normalize(), (c - b).normalize());
        tans += ((u.x * v.y - u.y * v.x).atan2(u.dot(&v)) / 2.0).tan();
    }
    (area, around, tans)
}

fn measured(k: &NativeKernel, bodies: &[BodyId]) -> (f64, f64) {
    bodies.iter().fold((0.0, 0.0), |(v, s), &b| {
        let m = k.mass_properties(b).unwrap();
        (v + m.volume, s + m.surface_area)
    })
}

fn off(got: f64, want: f64) -> bool {
    (got - want).abs() > REL * want.abs().max(1.0)
}

/// Runs `case` for each generated case and fails with every one that returned a complaint.
fn run(what: &str, case: impl Fn(&mut Rng) -> Option<String>) {
    let seed = seed();
    let only: Option<usize> = std::env::var("CADRS_PROC_CASE")
        .ok()
        .and_then(|c| c.parse().ok());
    let failed: Vec<String> = (0..cases())
        .filter(|i| only.is_none_or(|c| c == *i))
        .filter_map(|i| {
            let mut r = Rng::new(seed ^ (i as u64).wrapping_mul(0x9e37_79b9));
            case(&mut r).map(|why| format!("case {i}: {why}"))
        })
        .collect();
    assert!(
        failed.is_empty(),
        "{what}, seed {seed}: {} of {} failed\n{}",
        failed.len(),
        cases(),
        failed.join("\n")
    );
}

/// Compares a result's volume and area with a formula's and checks it is a valid solid.
fn compare(
    k: &NativeKernel,
    made: Result<OpResult>,
    want: (f64, f64),
    about: &str,
) -> Option<String> {
    let made = match made {
        Ok(made) => made,
        Err(e) => return Some(format!("{about}: {e}")),
    };
    if let Some(why) = meta_common::invalid(k, &made.bodies) {
        return Some(format!("{about}: {why}"));
    }
    let got = measured(k, &made.bodies);
    (off(got.0, want.0) || off(got.1, want.1)).then(|| {
        format!(
            "{about}: volume {} against {} ({:e}), area {} against {} ({:e})",
            got.0,
            want.0,
            got.0 / want.0 - 1.0,
            got.1,
            want.1,
            got.1 / want.1 - 1.0
        )
    })
}

fn prism(k: &mut NativeKernel, p: &[Point2<f64>], h: f64) -> BodyId {
    k.extrude(
        &Profile::new(Plane::top(), vec![region(p)]),
        Extent::Blind(h),
    )
    .unwrap()
    .bodies[0]
}

#[test]
fn a_convex_prism_grown_by_a_ball_keeps_steiners_formula() {
    run("grown prisms", |r| {
        let p = convex(r, [0.0, 0.0]);
        let (h, d) = (r.range(2.0, 12.0), r.range(0.2, 3.0));
        let (a, around, _) = measures(&p);
        let want = grown(a, around, h, d);
        let mut k = NativeKernel::new();
        let body = prism(&mut k, &p, h);
        let spec = OffsetSpec {
            distance: d,
            faces: vec![],
            sharp: false,
        };
        let made = k.offset(body, &spec);
        compare(
            &k,
            made,
            want,
            &format!("{} corners, h {h}, d {d}", p.len()),
        )
    });
}

/// The convex polygon `p` grown by a disc of `rho`: each side moved out, then the arc about
/// its end corner through the corner's turn.
fn rounded(p: &[Point2<f64>], rho: f64) -> Region {
    let n = p.len();
    let mut curves = Vec::new();
    for i in 0..n {
        let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
        let (u, v) = ((b - a).normalize(), (c - b).normalize());
        let out = nalgebra::Vector2::new(u.y, -u.x);
        curves.push(Curve2::Line {
            a: a + out * rho,
            b: b + out * rho,
            source: None,
        });
        curves.push(Curve2::Arc {
            center: b,
            radius: rho,
            start_angle: out.y.atan2(out.x),
            sweep: (u.x * v.y - u.y * v.x).atan2(u.dot(&v)),
            source: None,
        });
    }
    Region {
        outer: Loop { curves },
        holes: vec![],
        source: None,
    }
}

/// The most every edge of `p` can lose at its two corners to a round of radius 1: the radius
/// at which an edge vanishes.
fn widest_round(p: &[Point2<f64>]) -> f64 {
    let n = p.len();
    let half = |i: usize| {
        let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
        let (u, v) = ((b - a).normalize(), (c - b).normalize());
        ((u.x * v.y - u.y * v.x).atan2(u.dot(&v)) / 2.0).tan()
    };
    (0..n)
        .map(|i| (p[(i + 1) % n] - p[i]).norm() / (half(i) + half((i + 1) % n)))
        .fold(f64::INFINITY, f64::min)
}

/// Steiner's formula for a prism of base area `a`, outline `around` and height `h`, grown by
/// a ball of `d`: its volume and area.
fn grown(a: f64, around: f64, h: f64, d: f64) -> (f64, f64) {
    let (v, s, m) = (a * h, 2.0 * a + around * h, PI * (h + around / 2.0));
    (
        v + s * d + m * d * d + 4.0 / 3.0 * PI * d.powi(3),
        s + 2.0 * m * d + 4.0 * PI * d * d,
    )
}

#[test]
fn a_convex_prism_with_every_edge_rounded_is_its_inset_grown() {
    run("rounded prisms", |r| {
        let p = convex(r, [0.0, 0.0]);
        let n = p.len();
        let h = r.range(4.0, 12.0);
        // A radius no edge vanishes at: each edge loses rho (tan + tan) of its corners' turns.
        let half = |i: usize| {
            let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
            let (u, v) = ((b - a).normalize(), (c - b).normalize());
            ((u.x * v.y - u.y * v.x).atan2(u.dot(&v)) / 2.0).tan()
        };
        let most = (0..n)
            .map(|i| (p[(i + 1) % n] - p[i]).norm() / (half(i) + half((i + 1) % n)))
            .fold(h / 2.0, f64::min);
        let rho = most * r.range(0.1, 0.6);
        let (a, around, tans) = measures(&p);
        let want = grown(
            a - around * rho + rho * rho * tans,
            around - 2.0 * rho * tans,
            h - 2.0 * rho,
            rho,
        );
        let mut k = NativeKernel::new();
        let body = prism(&mut k, &p, h);
        let edges: Vec<EdgeId> = k.edges(body).unwrap().iter().map(|e| e.id).collect();
        let made = k.fillet(body, &edges, rho);
        compare(&k, made, want, &format!("{n} corners, h {h}, rho {rho}"))
    });
}

#[test]
fn a_prism_on_a_rounded_outline_grown_by_a_ball_keeps_steiners_formula() {
    run("grown rounded outlines", |r| {
        let p = convex(r, [0.0, 0.0]);
        let n = p.len();
        let (h, rho, d) = (r.range(2.0, 12.0), r.range(0.3, 2.0), r.range(0.2, 3.0));
        let outline = rounded(&p, rho);
        let (a, around, _) = measures(&p);
        let want = grown(a + around * rho + PI * rho * rho, around + TAU * rho, h, d);
        let mut k = NativeKernel::new();
        let body = k
            .extrude(&Profile::new(Plane::top(), vec![outline]), Extent::Blind(h))
            .unwrap()
            .bodies[0];
        let spec = OffsetSpec {
            distance: d,
            faces: vec![],
            sharp: false,
        };
        let made = k.offset(body, &spec);
        compare(
            &k,
            made,
            want,
            &format!("{n} corners, h {h}, rho {rho}, d {d}"),
        )
    });
}

#[test]
fn a_convex_prisms_faces_moved_keep_the_polygons_offset() {
    run("offset prisms", |r| {
        let p = convex(r, [0.0, 0.0]);
        let h = r.range(4.0, 12.0);
        // Out, or in by less than any edge can vanish at.
        let d = if r.below(2) == 0 {
            r.range(0.2, 3.0)
        } else {
            -r.range(0.05, 0.3)
        };
        let (a, around, tans) = measures(&p);
        let (a2, around2, h2) = (
            a + around * d + d * d * tans,
            around + 2.0 * d * tans,
            h + 2.0 * d,
        );
        let mut k = NativeKernel::new();
        let body = prism(&mut k, &p, h);
        let spec = OffsetSpec {
            distance: d,
            faces: vec![],
            sharp: true,
        };
        let made = k.offset(body, &spec);
        let want = (a2 * h2, 2.0 * a2 + around2 * h2);
        compare(
            &k,
            made,
            want,
            &format!("{} corners, h {h}, d {d}", p.len()),
        )
    });
}

#[test]
fn a_revolved_polygon_keeps_pappus() {
    run("revolved polygons", |r| {
        // (Clear of the axis: x from 1 at least.)
        let at = [r.range(9.5, 14.0), r.range(-3.0, 3.0)];
        let p = convex(r, at);
        let whole = r.below(3) == 0;
        let phi = if whole { TAU } else { r.range(0.3, 6.0) };
        let n = p.len();
        let (a, _, _) = measures(&p);
        let (mut moment, mut swept) = (0.0, 0.0);
        for i in 0..n {
            let (s, e) = (p[i], p[(i + 1) % n]);
            moment += (s.x + e.x) * (s.x * e.y - e.x * s.y) / 6.0;
            swept += (e - s).norm() * (s.x + e.x) / 2.0;
        }
        let want = (
            phi * moment,
            phi * swept + if whole { 0.0 } else { 2.0 * a },
        );
        // Sketch x is model x and sketch y model z: the plane through the z axis.
        let plane = Plane {
            origin: Point3::origin(),
            x_dir: Vector3::x_axis(),
            normal: -Vector3::y_axis(),
        };
        let axis = Axis {
            origin: Point3::origin(),
            dir: Vector3::z_axis(),
        };
        let mut k = NativeKernel::new();
        let made = k.revolve(&Profile::new(plane, vec![region(&p)]), axis, phi);
        compare(&k, made, want, &format!("{n} corners turned {phi}"))
    });
}

#[test]
fn a_prism_with_its_upright_edges_rounded_then_grown_keeps_steiners_formula() {
    run("rounded then grown prisms", |r| {
        let p = convex(r, [0.0, 0.0]);
        let (h, d) = (r.range(2.0, 12.0), r.range(0.2, 3.0));
        let rho = widest_round(&p) * r.range(0.1, 0.6);
        let (a, around, tans) = measures(&p);
        // The polygon moved in by rho and grown by a disc of rho.
        let inner = (
            a - around * rho + rho * rho * tans,
            around - 2.0 * rho * tans,
        );
        let want = grown(
            inner.0 + inner.1 * rho + PI * rho * rho,
            inner.1 + TAU * rho,
            h,
            d,
        );
        let mut k = NativeKernel::new();
        let body = prism(&mut k, &p, h);
        let upright: Vec<EdgeId> = k
            .edges(body)
            .unwrap()
            .iter()
            .filter(|e| (e.end.z - e.start.z).abs() > h / 2.0)
            .map(|e| e.id)
            .collect();
        let about = format!("{} corners, h {h}, rho {rho}, d {d}", p.len());
        let round = match k.fillet(body, &upright, rho) {
            Ok(round) => round.bodies[0],
            Err(e) => return Some(format!("{about}: the rounds: {e}")),
        };
        let spec = OffsetSpec {
            distance: d,
            faces: vec![],
            sharp: false,
        };
        let made = k.offset(round, &spec);
        compare(&k, made, want, &about)
    });
}

#[test]
fn a_revolved_rounded_outline_keeps_pappus() {
    run("revolved rounded outlines", |r| {
        let at = [r.range(11.0, 14.0), r.range(-3.0, 3.0)];
        let p = convex(r, at);
        let rho = r.range(0.3, 2.0);
        let whole = r.below(3) == 0;
        let phi = if whole { TAU } else { r.range(0.3, 6.0) };
        let outline = rounded(&p, rho);
        // ∫ x dA = ½ ∮ x² dy and ∫ x ds, along each line and arc.
        let (mut moment, mut swept) = (0.0, 0.0);
        for c in &outline.outer.curves {
            match *c {
                Curve2::Line { a, b, .. } => {
                    moment += (b.y - a.y) * (a.x * a.x + a.x * b.x + b.x * b.x) / 6.0;
                    swept += (b - a).norm() * (a.x + b.x) / 2.0;
                }
                Curve2::Arc {
                    center,
                    radius,
                    start_angle,
                    sweep,
                    ..
                } => {
                    let f = |t: f64| {
                        let (s, c) = t.sin_cos();
                        center.x * center.x * s
                            + center.x * radius * (t + s * c)
                            + radius * radius * (s - s.powi(3) / 3.0)
                    };
                    let (t0, t1) = (start_angle, start_angle + sweep);
                    moment += radius / 2.0 * (f(t1) - f(t0));
                    swept += radius * (center.x * sweep + radius * (t1.sin() - t0.sin()));
                }
                _ => unreachable!(),
            }
        }
        let (a, around, _) = measures(&p);
        let caps = if whole {
            0.0
        } else {
            2.0 * (a + around * rho + PI * rho * rho)
        };
        let plane = Plane {
            origin: Point3::origin(),
            x_dir: Vector3::x_axis(),
            normal: -Vector3::y_axis(),
        };
        let axis = Axis {
            origin: Point3::origin(),
            dir: Vector3::z_axis(),
        };
        let mut k = NativeKernel::new();
        let made = k.revolve(&Profile::new(plane, vec![outline]), axis, phi);
        let about = format!("{} corners, rho {rho}, turned {phi}", p.len());
        compare(&k, made, (phi * moment, phi * swept + caps), &about)
    });
}

#[test]
fn a_prism_hollowed_by_its_own_inset_has_both_their_areas() {
    run("hollowed prisms", |r| {
        let p = convex(r, [0.0, 0.0]);
        let h = r.range(4.0, 12.0);
        let t = (widest_round(&p).min(h / 2.0) * r.range(0.1, 0.6)).min(1.5);
        let (a, around, tans) = measures(&p);
        let (a2, around2, h2) = (
            a - around * t + t * t * tans,
            around - 2.0 * t * tans,
            h - 2.0 * t,
        );
        let want = (
            a * h - a2 * h2,
            2.0 * a + around * h + 2.0 * a2 + around2 * h2,
        );
        let mut k = NativeKernel::new();
        let body = prism(&mut k, &p, h);
        let spec = OffsetSpec {
            distance: -t,
            faces: vec![],
            sharp: true,
        };
        let about = format!("{} corners, h {h}, wall {t}", p.len());
        let inner = match k.offset(body, &spec) {
            Ok(inner) => inner.bodies[0],
            Err(e) => return Some(format!("{about}: the inset: {e}")),
        };
        let made = k.boolean(BoolOp::Subtract, body, &[inner]);
        compare(&k, made, want, &about)
    });
}

/// A block, a cylinder, a cone, a ball or a torus about the origin, turned any way and moved a little, so no face of
/// one lies on a face of another.
fn placed(k: &mut NativeKernel, r: &mut Rng) -> (BodyId, String) {
    let z = |h: f64| Point3::new(0.0, 0.0, -h / 2.0);
    let made = match r.below(5) {
        0 => {
            let half = Vector3::new(r.range(2.0, 5.0), r.range(2.0, 5.0), r.range(2.0, 5.0));
            Primitive::block(Point3::origin() - half, Point3::origin() + half)
        }
        1 => {
            let (radius, h) = (r.range(1.5, 4.0), r.range(4.0, 10.0));
            Primitive::cylinder(z(h), Vector3::z(), radius, h)
        }
        2 => {
            let (r0, r1, h) = (r.range(2.0, 4.5), r.range(0.0, 2.0), r.range(4.0, 10.0));
            Primitive::cone(z(h), Vector3::z(), r0, r1, h)
        }
        3 => Primitive::ball(Point3::origin(), r.range(2.0, 4.5)),
        _ => Primitive::torus(
            Point3::origin(),
            Vector3::z(),
            r.range(3.0, 5.0),
            r.range(0.8, 2.0),
        ),
    };
    let body = k.primitive(&made).unwrap().bodies[0];
    let axis = Unit::new_normalize(Vector3::new(
        r.range(-1.0, 1.0),
        r.range(-1.0, 1.0),
        r.range(0.2, 1.0),
    ));
    let turn: Matrix3<f64> = *Rotation3::from_axis_angle(&axis, r.range(0.1, 3.0)).matrix();
    let shift = Vector3::new(r.range(-1.5, 1.5), r.range(-1.5, 1.5), r.range(-1.5, 1.5));
    let said = format!("{made:?} turned {turn:?} moved {shift:?}");
    (
        k.transform_affine(body, turn, shift).unwrap().bodies[0],
        said,
    )
}

#[test]
fn booleans_of_two_solids_keep_their_volumes_and_areas() {
    run("booleans", |r| {
        let mut k = NativeKernel::new();
        let ((a, said_a), (b, said_b)) = (placed(&mut k, r), placed(&mut k, r));
        let (va, sa) = measured(&k, &[a]);
        let (vb, sb) = measured(&k, &[b]);
        let mut op =
            |op: BoolOp, x: BodyId, y: BodyId| -> std::result::Result<(f64, f64), String> {
                let made = match k.boolean(op, x, &[y]) {
                    // (One inside the other, or apart.)
                    Err(KernelError::EmptyResult(_)) => return Ok((0.0, 0.0)),
                    made => made.map_err(|e| format!("{op:?}: {e}"))?,
                };
                match meta_common::invalid(&k, &made.bodies) {
                    Some(why) => Err(format!("{op:?}: {why}")),
                    None => Ok(measured(&k, &made.bodies)),
                }
            };
        let all = (|| {
            Ok::<_, String>([
                op(BoolOp::Union, a, b)?,
                op(BoolOp::Intersect, a, b)?,
                op(BoolOp::Subtract, a, b)?,
                op(BoolOp::Subtract, b, a)?,
            ])
        })();
        let [join, both, less, rest] = match all {
            Ok(all) => all,
            Err(why) => return Some(format!("{why}\n  A: {said_a}\n  B: {said_b}")),
        };
        let wrong = [
            ("union + common volume", join.0 + both.0, va + vb),
            ("union + common area", join.1 + both.1, sa + sb),
            ("A − B + common volume", less.0 + both.0, va),
            ("B − A + common volume", rest.0 + both.0, vb),
            ("A − B + B − A area", less.1 + rest.1, sa + sb),
        ]
        .iter()
        .filter(|(_, got, want)| off(*got, *want))
        .map(|(what, got, want)| format!("{what}: {got} against {want} ({:e})", got / want - 1.0))
        .collect::<Vec<_>>();
        (!wrong.is_empty()).then(|| format!("{}\n  A: {said_a}\n  B: {said_b}", wrong.join("; ")))
    });
}

/// `made` turned by the matrix of `columns` and moved by `shift`, as [`placed`] prints its cases.
fn placed_as(
    k: &mut NativeKernel,
    made: Primitive,
    columns: [[f64; 3]; 3],
    shift: [f64; 3],
) -> BodyId {
    let body = k.primitive(&made).unwrap().bodies[0];
    k.transform_affine(body, Matrix3::from(columns), Vector3::from(shift))
        .unwrap()
        .bodies[0]
}

/// The union and the common part of `a` and `b` are valid solids whose volumes and areas sum to
/// the two's.
fn union_and_common_sum(k: &mut NativeKernel, a: BodyId, b: BodyId) {
    let (va, sa) = measured(k, &[a]);
    let (vb, sb) = measured(k, &[b]);
    let mut op = |op: BoolOp| {
        let made = k
            .boolean(op, a, &[b])
            .unwrap_or_else(|e| panic!("{op:?}: {e}"));
        assert_eq!(meta_common::invalid(k, &made.bodies), None, "{op:?}");
        measured(k, &made.bodies)
    };
    let (join, both) = (op(BoolOp::Union), op(BoolOp::Intersect));
    assert!(!off(join.0 + both.0, va + vb), "volume {join:?} {both:?}");
    assert!(!off(join.1 + both.1, sa + sb), "area {join:?} {both:?}");
}

/// A cylinder passing a cone's apex 0.002 mm off (seed 2's case 278 of 500): their curve
/// turns within that gap, beyond the cone's small end.
#[test]
fn cylinder_past_a_cone_apex() {
    let z = |h: f64| Point3::new(0.0, 0.0, -h / 2.0);
    let mut k = NativeKernel::new();
    let a = placed_as(
        &mut k,
        Primitive::cylinder(
            z(8.760267040293092),
            Vector3::z(),
            2.26709183397418,
            8.760267040293092,
        ),
        [
            [
                0.9940887950194681,
                0.1082440432682922,
                -0.008408014847394799,
            ],
            [
                -0.10844686368715253,
                0.9862893822327322,
                -0.12438863393170499,
            ],
            [
                -0.005171592903746562,
                0.12456517005932133,
                0.9921979505294951,
            ],
        ],
        [0.4288783590457941, -0.765632619709634, 1.034168096788083],
    );
    let b = placed_as(
        &mut k,
        Primitive::cone(
            z(7.169373840721184),
            Vector3::z(),
            2.546913796040145,
            0.23441003939608196,
            7.169373840721184,
        ),
        [
            [0.946154168706689, 0.2882170720667809, 0.14738795204563498],
            [
                -0.2907720901834406,
                0.9567823130399751,
                -0.004381440884966333,
            ],
            [
                -0.14228099173574627,
                -0.03871078432591314,
                0.9890690544990097,
            ],
        ],
        [-0.9718867948279251, 1.0872839820284863, 1.4295728279576352],
    );
    union_and_common_sum(&mut k, a, b);
}

/// A cone whose apex lies 0.002 mm off another (seed 1's case 77 of 500): their curve turns
/// there, where the first's rulings come together.
#[test]
fn cone_past_its_own_apex() {
    let z = |h: f64| Point3::new(0.0, 0.0, -h / 2.0);
    let mut k = NativeKernel::new();
    let a = placed_as(
        &mut k,
        Primitive::cone(
            z(8.014675129844992),
            Vector3::z(),
            2.5092431691269743,
            0.0427221965717246,
            8.014675129844992,
        ),
        [
            [
                -0.21840214797983204,
                0.15316896181623318,
                -0.963763337595871,
            ],
            [-0.8383352879345726, 0.4760575416633366, 0.265637275300583],
            [0.4994941909186259, 0.8659725666333765, 0.024434956045580325],
        ],
        [0.3127510055534004, 1.3912234405794837, -0.9260887152798593],
    );
    let b = placed_as(
        &mut k,
        Primitive::cone(
            z(9.137483272872286),
            Vector3::z(),
            2.9210561402949793,
            1.598291392396791,
            9.137483272872286,
        ),
        [
            [0.276630655003158, 0.11691628353274902, 0.9538375455796515],
            [
                -0.9608556200039811,
                0.017920869505397702,
                0.2764693833735223,
            ],
            [
                0.015230174630941395,
                -0.9929800728519482,
                0.11729712997192515,
            ],
        ],
        [-0.25711122117261587, -0.20505417693951, 1.1296821432815363],
    );
    union_and_common_sum(&mut k, a, b);
}

/// A torus and a cone whose one curve comes back within 0.17 mm of itself (seed 1's case 378
/// of 500): a march stepping 0.4 mm crossed to the stretch alongside.
#[test]
fn torus_and_cone_curve_passing_itself() {
    let mut k = NativeKernel::new();
    let a = placed_as(
        &mut k,
        Primitive::torus(
            Point3::origin(),
            Vector3::z(),
            4.874322936926728,
            1.930001580069962,
        ),
        [
            [
                -0.07050828193113964,
                0.17626698160623377,
                -0.9818138995627158,
            ],
            [-0.837969272199352, 0.5234899915929998, 0.1541613685449421],
            [0.5411433091416794, 0.8335995320880338, 0.11079593437398322],
        ],
        [-0.6409106757666081, -0.9617469669270838, 0.6438920846635727],
    );
    let b = placed_as(
        &mut k,
        Primitive::cone(
            Point3::new(0.0, 0.0, -4.945479121970404),
            Vector3::z(),
            3.9507231769279385,
            1.6132297492914354,
            9.890958243940808,
        ),
        [
            [
                -0.003203372119330583,
                0.9996590636708259,
                0.025913217242027664,
            ],
            [
                -0.6251644122425132,
                0.018223152072024296,
                -0.7802803178307349,
            ],
            [
                -0.7804865124219239,
                -0.018699549441826224,
                0.6248928954453993,
            ],
        ],
        [1.1744239389875029, 0.9618116553202332, -1.0714208891687136],
    );
    union_and_common_sum(&mut k, a, b);
}

/// [`cylinder_past_a_cone_apex`] with the cone whole and the cylinder longer, so the curve's
/// turn by the apex lies on both faces.
#[test]
fn cylinder_past_a_whole_cones_apex() {
    let mut k = NativeKernel::new();
    let a = placed_as(
        &mut k,
        Primitive::cylinder(
            Point3::new(0.0, 0.0, -4.380133520146546),
            Vector3::z(),
            2.26709183397418,
            11.0,
        ),
        [
            [
                0.9940887950194681,
                0.1082440432682922,
                -0.008408014847394799,
            ],
            [
                -0.10844686368715253,
                0.9862893822327322,
                -0.12438863393170499,
            ],
            [
                -0.005171592903746562,
                0.12456517005932133,
                0.9921979505294951,
            ],
        ],
        [0.4288783590457941, -0.765632619709634, 1.034168096788083],
    );
    let b = placed_as(
        &mut k,
        Primitive::cone(
            Point3::new(0.0, 0.0, -3.584686920360592),
            Vector3::z(),
            2.546913796040145,
            0.0,
            7.8961070188274824,
        ),
        [
            [0.946154168706689, 0.2882170720667809, 0.14738795204563498],
            [
                -0.2907720901834406,
                0.9567823130399751,
                -0.004381440884966333,
            ],
            [
                -0.14228099173574627,
                -0.03871078432591314,
                0.9890690544990097,
            ],
        ],
        [-0.9718867948279251, 1.0872839820284863, 1.4295728279576352],
    );
    union_and_common_sum(&mut k, a, b);
}

/// A boolean's bodies' volume and area, nothing for an empty result; an invalid body is an
/// error.
fn op(
    k: &mut NativeKernel,
    op: BoolOp,
    x: BodyId,
    y: BodyId,
) -> std::result::Result<(Vec<BodyId>, (f64, f64)), String> {
    let made = match k.boolean(op, x, &[y]) {
        Err(KernelError::EmptyResult(_)) => return Ok((vec![], (0.0, 0.0))),
        made => made.map_err(|e| format!("{op:?}: {e}"))?,
    };
    match meta_common::invalid(k, &made.bodies) {
        Some(why) => Err(format!("{op:?}: {why}")),
        None => {
            let m = measured(k, &made.bodies);
            Ok((made.bodies, m))
        }
    }
}

#[test]
fn three_solids_keep_inclusion_and_exclusion() {
    run("three solids", |r| {
        let mut k = NativeKernel::new();
        let placed: Vec<(BodyId, String)> = (0..3).map(|_| placed(&mut k, r)).collect();
        let said = placed
            .iter()
            .map(|(_, s)| format!("\n  {s}"))
            .collect::<String>();
        let [a, b, c] = [placed[0].0, placed[1].0, placed[2].0];
        let all = (|| {
            let v = |k: &NativeKernel, x: BodyId| measured(k, &[x]).0;
            let singles = v(&k, a) + v(&k, b) + v(&k, c);
            let (ab, vab) = op(&mut k, BoolOp::Intersect, a, b)?;
            let vac = op(&mut k, BoolOp::Intersect, a, c)?.1;
            let vbc = op(&mut k, BoolOp::Intersect, b, c)?.1;
            // (A common part in several pieces, or a union in several, isn't taken further.)
            let abc = match ab[..] {
                [] => 0.0,
                [ab] => op(&mut k, BoolOp::Intersect, ab, c)?.1.0,
                _ => return Ok(None),
            };
            let (join, _) = op(&mut k, BoolOp::Union, a, b)?;
            let [join] = join[..] else {
                return Ok(None);
            };
            let all = op(&mut k, BoolOp::Union, join, c)?.1;
            Ok::<_, String>(Some((all.0, singles - vab.0 - vac.0 - vbc.0 + abc)))
        })();
        match all {
            Err(why) => Some(format!("{why}{said}")),
            Ok(Some((got, want))) if off(got, want) => Some(format!(
                "the union's volume {got} against {want} ({:e}){said}",
                got / want - 1.0
            )),
            Ok(_) => None,
        }
    });
}

#[test]
fn a_plane_cuts_a_solid_into_its_volume_and_its_area_with_the_cut_twice() {
    run("plane cuts", |r| {
        let mut k = NativeKernel::new();
        let (a, said) = placed(&mut k, r);
        let n = Vector3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(0.2, 1.0)).normalize();
        let at = Point3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0));
        // The half space past the plane, as a block standing on it.
        let half = k
            .primitive(&Primitive::block(
                Point3::new(-60.0, -60.0, 0.0),
                Point3::new(60.0, 60.0, 120.0),
            ))
            .unwrap()
            .bodies[0];
        let turn = Rotation3::rotation_between(&Vector3::z(), &n).unwrap();
        let half = k
            .transform_affine(half, *turn.matrix(), at.coords)
            .unwrap()
            .bodies[0];
        let whole = measured(&k, &[a]);
        let all = (|| {
            let past = op(&mut k, BoolOp::Intersect, a, half)?.1;
            let before = op(&mut k, BoolOp::Subtract, a, half)?.1;
            let cut = k
                .section_area(a, at, n)
                .map_err(|e| format!("the section: {e}"))?;
            Ok::<_, String>((past, before, cut))
        })();
        let (past, before, cut) = match all {
            Ok(all) => all,
            Err(why) => return Some(format!("{why}\n  {said}\n  cut at {at:?} square to {n:?}")),
        };
        let wrong = [
            ("volume", past.0 + before.0, whole.0),
            ("area", past.1 + before.1, whole.1 + 2.0 * cut),
        ]
        .iter()
        .filter(|(_, got, want)| off(*got, *want))
        .map(|(what, got, want)| format!("{what}: {got} against {want} ({:e})", got / want - 1.0))
        .collect::<Vec<_>>();
        (!wrong.is_empty()).then(|| {
            format!(
                "{}\n  {said}\n  cut at {at:?} square to {n:?}",
                wrong.join("; ")
            )
        })
    });
}
