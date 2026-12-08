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
        // Each side moved out by rho, then the arc about its end corner through the turn.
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
        let outline = Region {
            outer: Loop { curves },
            holes: vec![],
            source: None,
        };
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
