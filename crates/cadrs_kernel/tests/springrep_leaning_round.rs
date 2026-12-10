//! Ported from springrep's src/blend/rolling/piece/tests.rs (MIT,
//! https://github.com/springcraft-ai/springrep): a ball rolled round a cylinder standing
//! obliquely on a plane. Its centres run on the ellipse where the plane and the cylinder, each
//! moved by the radius, cross, and the round is the pipe about that ellipse.
//!
//! What the round adds is held to a figure worked here from the planes square to the spine:
//! about a plane curve every point near it lies in the plane square to it at its nearest point,
//! so the volume is `∮ |c′| (A − κ·Mₙ) dt`, `A` the region's area in that plane and `Mₙ` its
//! first moment towards the centre of curvature (Pappus's centroid theorem for a varying
//! section). Each region is bounded by the plane's trace, the cylinder's and the ball's arc;
//! its area and moment are had by Green's theorem round it, the loop by the trapezoidal rule.
//!
//! springrep's round is a B-spline fitted to 1e-8 along the spine, and its volume is held to
//! that fit; cadrs's is the rolling ball's surface itself, held to 1e-9 of what it adds.
//! springrep's checks of its surface's poles are left out (a representation, not geometry).

use std::f64::consts::{PI, TAU};

use cadrs_kernel::native::{NativeKernel, surface::Surface, tess};
use cadrs_kernel::*;
use nalgebra::{Point3, Vector2, Vector3};

type V3 = Vector3<f64>;
type V2 = Vector2<f64>;

/// The cylinder's radius, its axis's lean from upright, and the ball's radius.
const RHO: f64 = 3.0;
const LEAN: f64 = 20.0 * PI / 180.0;
const R: f64 = 1.0;

/// The cylinder's axis, through the origin in the plate's top, z = 0.
fn axis() -> V3 {
    V3::new(LEAN.sin(), 0.0, LEAN.cos())
}

/// The centres' ellipse: the plane z = R across the cylinder of RHO + R about the axis, its
/// point, first and second derivatives at `t`.
fn spine(t: f64) -> (V3, V3, V3) {
    let (a, b) = ((RHO + R) / LEAN.cos(), RHO + R);
    let o = V3::new(R * LEAN.tan(), 0.0, R);
    let (s, c) = t.sin_cos();
    (
        o + V3::new(a * c, b * s, 0.0),
        V3::new(-a * s, b * c, 0.0),
        V3::new(-a * c, -b * s, 0.0),
    )
}

/// `∫ f` over [a, b] by Gauss–Legendre, five points on each of sixteen panels.
fn gauss(f: &mut dyn FnMut(f64) -> f64, a: f64, b: f64) -> f64 {
    const X: [f64; 5] = [
        -0.906_179_845_938_664,
        -0.538_469_310_105_683_1,
        0.0,
        0.538_469_310_105_683_1,
        0.906_179_845_938_664,
    ];
    const W: [f64; 5] = [
        0.236_926_885_056_189_08,
        0.478_628_670_499_366_47,
        0.568_888_888_888_888_9,
        0.478_628_670_499_366_47,
        0.236_926_885_056_189_08,
    ];
    let panels = 16;
    let h = (b - a) / panels as f64;
    (0..panels)
        .map(|i| {
            let m = a + h * (i as f64 + 0.5);
            (0..5).map(|k| W[k] * f(m + 0.5 * h * X[k])).sum::<f64>() * 0.5 * h
        })
        .sum()
}

/// The area and the moment towards the centre of curvature of what the round adds in the plane
/// square to the spine at `t`, in that plane's coordinates (α, β) from the spine's point along
/// the plane's normal `n` and `m = n × T`: from the plane's contact (−R, 0) along the plane's
/// trace α = −R to the corner, where that meets the cylinder, back along the cylinder's trace
/// to its contact, and round the ball to the plane's contact.
fn slice(t: f64) -> (f64, f64) {
    let (c, d, dd) = spine(t);
    let tan = d / d.norm();
    let n = V3::z();
    let m = n.cross(&tan);
    let to_centre = (dd - tan * dd.dot(&tan)).dot(&m).signum();
    let z = axis();
    let rad = |v: V3| v - z * v.dot(&z);
    let w = rad(c);
    let ray = |psi: f64| n * psi.cos() + m * psi.sin();
    // Along the ray at angle ψ, the nearer root λ of |w + λe|² = RHO², and λ′.
    let reach = |psi: f64| {
        let e = rad(ray(psi));
        let (we, ee) = (w.dot(&e), e.dot(&e));
        let lambda = (-we - (we * we - ee * (w.dot(&w) - RHO * RHO)).sqrt()) / ee;
        let de = rad(n * -psi.sin() + m * psi.cos());
        let q = w + e * lambda;
        (lambda, -lambda * q.dot(&de) / q.dot(&e))
    };
    let polar = |psi: f64| {
        let (l, dl) = reach(psi);
        let (s, co) = psi.sin_cos();
        (
            V2::new(co, s) * l,
            V2::new(co, s) * dl + V2::new(-s, co) * l,
        )
    };
    // Angles about the spine's point, in [0, 2π): the plane's contact lies at π.
    let angle = |p: V2| p.y.atan2(p.x).rem_euclid(TAU);
    // The corner: on the plane's trace, the nearer root of |w − R·rad(n) + β·rad(m)|² = RHO².
    let (u, v) = (w - rad(n) * R, rad(m));
    let (uv, vv) = (u.dot(&v), v.dot(&v));
    let disc = (uv * uv - vv * (u.dot(&u) - RHO * RHO)).sqrt();
    let beta = [(-uv - disc) / vv, (-uv + disc) / vv]
        .into_iter()
        .min_by(|x, y| x.abs().total_cmp(&y.abs()))
        .unwrap();
    let corner = V2::new(-R, beta);
    let p0 = V2::new(-R, 0.0);
    let contact = -w * (1.0 / w.norm()) * R;
    let p1 = V2::new(contact.dot(&n), contact.dot(&m));
    // Green's theorem: A = ½∮(α dβ − β dα), ∫∫β dA = ∮ αβ dβ.
    let mut area = 0.0;
    let mut moment = 0.0;
    let mut along = |q: &dyn Fn(f64) -> (V2, V2), a: f64, b: f64| {
        area += gauss(
            &mut |s| {
                let (p, dp) = q(s);
                0.5 * (p.x * dp.y - p.y * dp.x)
            },
            a,
            b,
        );
        moment += gauss(
            &mut |s| {
                let (p, dp) = q(s);
                p.x * p.y * dp.y
            },
            a,
            b,
        );
    };
    along(&|s| (p0 + (corner - p0) * s, corner - p0), 0.0, 1.0);
    along(&polar, angle(corner), angle(p1));
    along(
        &|a| {
            let (s, co) = a.sin_cos();
            (V2::new(co, s) * R, V2::new(-s, co) * R)
        },
        angle(p1),
        PI,
    );
    let sign = area.signum();
    (area * sign, moment * sign * to_centre)
}

/// `∮ |c′| (A − κ·Mₙ) dt` by the trapezoidal rule on `steps` even steps round the loop.
fn added(steps: usize) -> f64 {
    (0..steps)
        .map(|j| {
            let t = TAU * j as f64 / steps as f64;
            let (_, d, dd) = spine(t);
            let kappa = d.cross(&dd).norm() / d.norm().powi(3);
            let (area, moment) = slice(t);
            d.norm() * (area - kappa * moment)
        })
        .sum::<f64>()
        * (TAU / steps as f64)
}

#[test]
fn a_ball_round_a_cylinder_leaning_on_a_plane_is_the_pipe_about_their_offsets_ellipse() {
    let mut k = NativeKernel::new();
    let plate = k
        .primitive(&Primitive::block(
            Point3::new(-20.0, -20.0, -10.0),
            Point3::new(20.0, 20.0, 0.0),
        ))
        .unwrap()
        .first()
        .unwrap();
    let boss = k
        .primitive(&Primitive::cylinder(
            Point3::from(axis() * -6.0),
            axis(),
            RHO,
            14.0,
        ))
        .unwrap()
        .first()
        .unwrap();
    let body = k
        .boolean(BoolOp::Union, plate, &[boss])
        .unwrap()
        .first()
        .unwrap();
    let edges: Vec<EdgeId> = k
        .edges(body)
        .unwrap()
        .iter()
        .filter(|e| e.curve == CurveKind::Ellipse)
        .map(|e| e.id)
        .collect();
    assert_eq!(
        edges.len(),
        1,
        "the boss meets the plate's top in an ellipse"
    );
    let out = k.fillet(body, &edges, R).unwrap().first().unwrap();
    assert!(k.get(out).unwrap().check().is_empty());
    let mesh = k.tessellate(out, Tessellation::default()).unwrap();
    assert!(tess::check_tri_mesh(&mesh).is_watertight());

    // The round is the pipe about the spine; its contacts are ellipses, on the plate's top and
    // on the cylinder.
    let b = k.get(out).unwrap();
    let rounds: Vec<usize> = (0..b.faces.len())
        .filter(|&f| matches!(b.faces[f].surf, Surface::RollingBall(_)))
        .collect();
    assert_eq!(rounds.len(), 1);
    let off_spine = |p: V3| {
        let mut best = f64::INFINITY;
        let mut t = 0.0;
        for j in 0..720 {
            let u = TAU * j as f64 / 720.0;
            let d = (spine(u).0 - p).norm();
            if d < best {
                (best, t) = (d, u);
            }
        }
        for _ in 0..50 {
            let (c, d, dd) = spine(t);
            let g = (c - p).dot(&d);
            let dg = d.dot(&d) + (c - p).dot(&dd);
            t -= g / dg;
        }
        (spine(t).0 - p).norm()
    };
    let s = &b.faces[rounds[0]].surf;
    let ((u0, u1), (v0, v1)) = s.param_box();
    for i in 0..=40 {
        for j in 0..=8 {
            let p = s.eval(
                u0 + (u1 - u0) * i as f64 / 40.0,
                v0 + (v1 - v0) * j as f64 / 8.0,
            );
            assert!((off_spine(p.coords) - R).abs() <= 1e-12, "{p:?}");
        }
    }
    let mut contacts = 0;
    for l in &b.faces[rounds[0]].loops {
        for c in l {
            let x = &b.edges[c.edge];
            if !matches!(x.curve, cadrs_kernel::native::curve::Curve::Ellipse { .. }) {
                continue;
            }
            contacts += 1;
            for i in 0..=32 {
                let p = x
                    .curve
                    .point(x.t[0] + (x.t[1] - x.t[0]) * i as f64 / 32.0)
                    .coords;
                let radial = p - axis() * p.dot(&axis());
                let on_cylinder = (radial.norm() - RHO).abs() <= 1e-12;
                assert!(p.z.abs() <= 1e-12 || on_cylinder, "{p:?}");
            }
        }
    }
    assert_eq!(contacts, 2);

    // What it adds, against the figure worked from its slices, settled between two step counts.
    let (fine, coarse) = (added(256), added(128));
    assert!((fine - coarse).abs() < 1e-12, "{fine} {coarse}");
    let volume = |b| k.mass_properties(b).unwrap().volume;
    let got = volume(out) - volume(body);
    assert!(
        (got - fine).abs() <= 1e-9 * fine,
        "{got} {fine} off {:e}",
        got - fine
    );
}
