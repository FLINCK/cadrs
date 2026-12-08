//! Hard surface–surface intersections: tangent and branching cylinders, loops far smaller than
//! the surfaces, near-tangent and tangent tori.

use std::sync::Arc;

use cadrs_kernel::native::math::*;
use cadrs_kernel::native::ssi::{self, IntCurve};
use cadrs_kernel::native::ssi_numeric::{self, UvBox};
use cadrs_kernel::native::surface::Surface;

fn frame(o: P3, z: V3) -> Frame {
    Frame::from_z(o, z)
}

fn region(r: f64) -> Bbox {
    Bbox {
        min: P3::new(-r, -r, -r),
        max: P3::new(r, r, r),
    }
}

/// The surface as a B-spline (so no closed form applies).
fn nurbs(s: &Surface, u: (f64, f64), v: (f64, f64)) -> Surface {
    Surface::Nurbs(Arc::new(s.to_nurbs(u, v)))
}

/// Every curve point on both surfaces.
fn assert_on_both(cs: &[IntCurve], a: &Surface, b: &Surface, tol: f64) {
    for ic in cs {
        for i in 0..=200 {
            let p = ic.c.point(ic.t0 + (ic.t1 - ic.t0) * i as f64 / 200.0);
            let (da, db) = (a.distance(&p), b.distance(&p));
            assert!(
                da < tol && db < tol,
                "point {p:?} off the surfaces: {da:e}, {db:e}"
            );
        }
    }
}

fn total_length(cs: &[IntCurve]) -> f64 {
    cs.iter().map(|ic| ic.c.length(ic.t0, ic.t1)).sum()
}

/// Two cylinders of one radius with crossing axes (Steinmetz): two ellipses through two branch
/// points where the cylinders are tangent.
#[test]
fn branching_cylinders() {
    let a = Surface::Cylinder {
        f: frame(P3::origin(), V3::z()),
        r: 1.0,
    };
    let b = Surface::Cylinder {
        f: frame(P3::origin(), V3::x()),
        r: 1.0,
    };
    let cs = ssi::surface_surface(
        &a,
        ((0.0, TAU), (-2.0, 2.0)),
        &b,
        ((0.0, TAU), (-2.0, 2.0)),
        &region(2.0),
    );
    assert_on_both(&cs, &a, &b, 1e-6);
    // Each ellipse has semi-axes √2 and 1: perimeter 7.640395578.
    let len = total_length(&cs);
    assert!((len - 2.0 * 7.640395578).abs() < 1e-4, "length {len}");
}

/// Two perpendicular cylinders touching from outside: a single point of contact, no curve.
#[test]
fn tangent_cylinders_touch_at_a_point() {
    let a = Surface::Cylinder {
        f: frame(P3::origin(), V3::z()),
        r: 1.0,
    };
    let b = Surface::Cylinder {
        f: frame(P3::new(0.0, 2.0, 0.0), V3::x()),
        r: 1.0,
    };
    let cs = ssi::surface_surface(
        &a,
        ((0.0, TAU), (-2.0, 2.0)),
        &b,
        ((0.0, TAU), (-2.0, 2.0)),
        &region(3.0),
    );
    assert!(total_length(&cs) < 1e-6, "{} curves", cs.len());
}

/// A plane just under the top of a B-spline sphere cuts a circle of radius 0.0045 out of a
/// surface 2 across: a loop far smaller than any fixed sampling grid sees.
#[test]
fn small_loop_on_a_spline_sphere() {
    let sph = Surface::Sphere {
        f: frame(P3::origin(), V3::z()),
        r: 1.0,
    };
    let a = nurbs(&sph, (0.0, TAU), (-PI / 2.0, PI / 2.0));
    let h = 0.99999;
    let b = Surface::Plane {
        f: Frame::from_z(P3::new(0.0, 0.0, h), V3::new(0.3, 0.2, 1.0).normalize()),
    };
    let n = V3::new(0.3, 0.2, 1.0).normalize();
    let d = h * n.z; // the plane's distance from the centre
    let r = (1.0 - d * d).sqrt();
    let cs = ssi::surface_surface(
        &a,
        ((0.0, TAU), (-PI / 2.0, PI / 2.0)),
        &b,
        ((-2.0, 2.0), (-2.0, 2.0)),
        &region(1.5),
    );
    assert_on_both(&cs, &sph, &b, 1e-7);
    let len = total_length(&cs);
    assert!(
        (len - TAU * r).abs() < 1e-5 * TAU * r + 1e-9,
        "length {len}, circle {}",
        TAU * r
    );
    assert!(cs.iter().all(|c| c.closed), "the loop isn't closed");
}

/// The numeric engine finds a loop of radius 1e-3 on a surface 2 across, and reports how it
/// searched.
#[test]
fn numeric_engine_finds_tiny_loop() {
    let sph = Surface::Sphere {
        f: frame(P3::origin(), V3::z()),
        r: 1.0,
    };
    let r: f64 = 1e-3;
    let b = Surface::Plane {
        f: Frame::from_z(P3::new(0.0, 0.0, (1.0 - r * r).sqrt()), V3::z()),
    };
    let (res, st) = ssi_numeric::intersect_stats(
        &sph,
        UvBox::new((0.0, TAU), (-PI / 2.0, PI / 2.0)),
        &b,
        UvBox::new((-2.0, 2.0), (-2.0, 2.0)),
        &region(1.5),
    );
    eprintln!("tiny loop: {st:?}, {} curves", res.curves.len());
    assert_eq!(res.curves.len(), 1);
    let c = &res.curves[0];
    assert!(c.closed);
    let len: f64 = (0..c.pts.len())
        .map(|k| (c.pts[(k + 1) % c.pts.len()].p - c.pts[k].p).norm())
        .sum();
    assert!((len - TAU * r).abs() < 0.01 * TAU * r, "length {len}");
}

/// A sphere centred on a torus's core circle, a hair bigger than the tube: two long thin loops
/// pinched almost to a point where the sphere is nearly tangent to the tube.
#[test]
fn near_tangent_torus_and_sphere() {
    let tor = Surface::Torus {
        f: frame(P3::origin(), V3::z()),
        rmaj: 3.0,
        rmin: 1.0,
    };
    let sph = Surface::Sphere {
        f: frame(P3::new(3.0, 0.0, 0.0), V3::z()),
        r: 1.001,
    };
    let cs = ssi::surface_surface(
        &tor,
        ((0.0, TAU), (-PI, PI)),
        &sph,
        ((0.0, TAU), (-PI / 2.0, PI / 2.0)),
        &region(5.0),
    );
    assert_on_both(&cs, &tor, &sph, 1e-6);
    assert_eq!(cs.len(), 2, "two loops");
    assert!(cs.iter().all(|c| c.closed));
}

/// The same sphere exactly as big as the tube touches it along a whole circle (a tangent curve
/// of length 2π) and crosses it nowhere.
#[test]
fn tangent_torus_and_sphere() {
    let tor = Surface::Torus {
        f: frame(P3::origin(), V3::z()),
        rmaj: 3.0,
        rmin: 1.0,
    };
    let sph = Surface::Sphere {
        f: frame(P3::new(3.0, 0.0, 0.0), V3::z()),
        r: 1.0,
    };
    let cs = ssi::surface_surface(
        &tor,
        ((0.0, TAU), (-PI, PI)),
        &sph,
        ((0.0, TAU), (-PI / 2.0, PI / 2.0)),
        &region(5.0),
    );
    assert_on_both(&cs, &tor, &sph, 1e-5);
    let len = total_length(&cs);
    assert!((len - TAU).abs() < 1e-2, "length {len}");
}

/// Two B-spline tori crossing at right angles, the second's core through the first's tube:
/// every curve point on both surfaces, and the same length either way round.
#[test]
fn crossing_spline_tori_symmetric() {
    let t1 = Surface::Torus {
        f: frame(P3::origin(), V3::z()),
        rmaj: 3.0,
        rmin: 1.0,
    };
    let t2 = Surface::Torus {
        f: frame(P3::new(3.0, 0.0, 0.0), V3::y()),
        rmaj: 1.5,
        rmin: 1.0,
    };
    let (da, db) = (((0.0, TAU), (-PI, PI)), ((0.0, TAU), (-PI, PI)));
    let (n1, n2) = (nurbs(&t1, da.0, da.1), nurbs(&t2, db.0, db.1));
    let ab = ssi::surface_surface(&n1, da, &n2, db, &region(8.0));
    let ba = ssi::surface_surface(&n2, db, &n1, da, &region(8.0));
    assert_on_both(&ab, &t1, &t2, 1e-6);
    let (l1, l2) = (total_length(&ab), total_length(&ba));
    assert!(l1 > 1.0 && (l1 - l2).abs() < 1e-5 * l1, "{l1} vs {l2}");
}

/// SMLib's ssi_cone_cyl1 with the cone analytic: a cone (apex (5, 0, 0), base radius 5 at x = 0,
/// its seam on +z) against a cylinder of radius 5 along x, touching it along the generator to
/// the apex. The curve through the apex crosses the cone's seam; its two marches met there
/// overlapping (14.517 against SMLib's 14.483). Regression: they meet at the earlier one's end.
#[test]
fn cone_seam_curves_meet_without_overlap() {
    let cone = Surface::Cone {
        f: Frame {
            o: P3::origin(),
            x: V3::z(),
            y: V3::x().cross(&V3::z()),
            z: V3::x(),
        },
        r: 5.0,
        a: -std::f64::consts::FRAC_PI_4,
    };
    let cyl = Surface::Cylinder {
        f: frame(P3::new(0.0, -5.0, 0.0), V3::x()),
        r: 5.0,
    };
    let cs = ssi::surface_surface(
        &cyl,
        ((0.0, TAU), (0.0, 5.0)),
        &cone,
        ((0.0, TAU), (0.0, 5.0 * 2f64.sqrt())),
        &region(10.0),
    );
    assert_on_both(&cs, &cyl, &cone, 1e-6);
    let len = total_length(&cs);
    assert!((len - 14.48270673448).abs() < 5e-3, "length {len}");
}

/// A B-spline face whose side v = 0 lies on a cylinder (within 1e-8: shape_type_a_a1's offset,
/// the wall of a hole round a cylinder's Steinmetz curve), crossing it at an angle, and crossing
/// it again at a shallow one in four narrow bands. Marched, the intersection along the side
/// left the box at every rounding: 55 overlapping pieces, which a boolean cut at every touch.
/// Now the side itself (one curve) and the eight crossings, each from the side to the far side.
#[test]
fn box_side_on_the_other_surface() {
    let body = cadrs_kernel::native::bodyio::read(include_bytes!("data/ssi_side_on_cylinder.body"))
        .unwrap();
    let (cyl, wall) = (&body.faces[0].surf, &body.faces[1].surf);
    let region = Bbox {
        min: P3::new(
            -0.07701975090180072,
            -0.11003187651919082,
            0.298583911423951,
        ),
        max: P3::new(0.11003456216815335, 0.11003869235335319, 0.50071534336464),
    };
    let r = ssi::surface_surface_full(
        cyl,
        ((0.0, TAU), (0.0, 1.0)),
        wall,
        ((0.0, 1.0), (0.0, 1.0)),
        &region,
    );
    let len = |c: &IntCurve| c.c.length(c.t0.min(c.t1), c.t0.max(c.t1));
    let (long, short): (Vec<&IntCurve>, Vec<&IntCurve>) =
        r.curves.iter().partition(|c| len(c) > 0.5);
    assert_eq!(
        long.len(),
        1,
        "the side, once: {:?}",
        r.curves.iter().map(len).collect::<Vec<_>>()
    );
    assert!(
        (len(long[0]) - 1.1675).abs() < 1e-3,
        "the side's length {}",
        len(long[0])
    );
    assert_eq!(
        short.len(),
        8,
        "the crossings: {:?}",
        short.iter().map(|c| len(c)).collect::<Vec<_>>()
    );
    // Each crossing runs from the side (on the cylinder of radius 0.1 round z) to the face's
    // far side (radius 0.11).
    let rho = |p: P3| (p.x * p.x + p.y * p.y).sqrt();
    for c in short {
        let (a, b) = (rho(c.c.point(c.t0)), rho(c.c.point(c.t1)));
        let (lo, hi) = (a.min(b), a.max(b));
        assert!(
            (lo - 0.1).abs() < 1e-6 && (hi - 0.11).abs() < 1e-6,
            "a crossing from radius {lo} to {hi}"
        );
    }
}

/// Two B-splines one over part: a bends up from z = 0 at x = 1 (a quadratic knot there), b is
/// flat. Their intersection is the shared region's boundary: the sides of a on b (x = 0, and
/// y = 0 and 1 up to where a leaves b) and where a leaves b inside the boxes (the line x ≈ 1).
#[test]
fn partly_coincident_region_boundary() {
    use cadrs_kernel::native::nurbs::{NurbsSurface, hom};
    let row = |x: f64, z: f64| vec![hom(&P3::new(x, 0.0, z), 1.0), hom(&P3::new(x, 1.0, z), 1.0)];
    let a = NurbsSurface::new(
        2,
        1,
        vec![0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0],
        vec![0.0, 0.0, 1.0, 1.0],
        vec![row(0.0, 0.0), row(0.5, 0.0), row(1.5, 0.0), row(2.0, 1.0)],
    )
    .unwrap();
    let b = NurbsSurface::new(
        1,
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
        vec![
            vec![
                hom(&P3::new(-0.5, -0.5, 0.0), 1.0),
                hom(&P3::new(-0.5, 1.5, 0.0), 1.0),
            ],
            vec![
                hom(&P3::new(2.5, -0.5, 0.0), 1.0),
                hom(&P3::new(2.5, 1.5, 0.0), 1.0),
            ],
        ],
    )
    .unwrap();
    let (a, b) = (Surface::Nurbs(Arc::new(a)), Surface::Nurbs(Arc::new(b)));
    let r = ssi::surface_surface_full(
        &a,
        ((0.0, 2.0), (0.0, 1.0)),
        &b,
        ((0.0, 1.0), (0.0, 1.0)),
        &region(3.0),
    );
    let len = |c: &IntCurve| c.c.length(c.t0.min(c.t1), c.t0.max(c.t1));
    let total: f64 = r.coincident.iter().map(len).sum();
    assert!(
        r.curves.is_empty() && r.tangent.is_empty(),
        "nothing but the region's boundary: {} crossing, {} tangent",
        r.curves.len(),
        r.tangent.len()
    );
    // x = 0 (1), the two sides to x ≈ 1 (each a little over 1), and the line where a parts.
    assert!((total - 4.0).abs() < 0.05, "the boundary's length {total}");
    let parting = r.coincident.iter().find(|c| {
        [0.0, 0.5, 1.0]
            .iter()
            .all(|f| (c.c.point(c.t0 + (c.t1 - c.t0) * f).x - 1.0).abs() < 0.02)
    });
    let parting = parting.expect("a boundary curve along x ≈ 1");
    assert!(
        (len(parting) - 1.0).abs() < 1e-3,
        "the parting line's length {}",
        len(parting)
    );
    for f in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let p = parting.c.point(parting.t0 + (parting.t1 - parting.t0) * f);
        assert!(p.z.abs() < 1e-5, "the parting line off b: {p:?}");
    }
}

/// A sketch's ellipse drawn as rational arcs (centre (`cx`, 0), semi-axes `a` and `b`), extruded
/// along z: the wall's signed distance is exact there, and a circle that dips into it between two
/// samples is still met twice. The circle's radius is 10 (its samples about 1 mm apart) and the
/// ellipse's end, at x = 10, pokes 4 µm out of it over 0.4 mm.
#[test]
fn circle_dipping_into_an_extruded_spline_ellipse_between_samples() {
    use cadrs_kernel::native::curve::Curve;
    use std::f64::consts::FRAC_1_SQRT_2 as W;

    let (a, b) = (10.0, 6.0);
    let corners = [
        (a, 0.0, 1.0),
        (a, b, W),
        (0.0, b, 1.0),
        (-a, b, W),
        (-a, 0.0, 1.0),
        (-a, -b, W),
        (0.0, -b, 1.0),
        (a, -b, W),
        (a, 0.0, 1.0),
    ];
    let knots = [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0];
    let poles: Vec<_> = corners
        .iter()
        .map(|&(x, y, _)| nalgebra::Point2::new(x, y))
        .collect();
    let weights: Vec<f64> = corners.iter().map(|c| c.2).collect();
    let profile = cadrs_kernel::spline_nurbs(2, &knots, &poles, &weights).unwrap();
    let wall = Surface::Extrusion {
        c: Curve::Nurbs(Arc::new(profile)),
        d: V3::z(),
    };

    // Its start turned so that the dip falls between two samples, none of them in it (the circle
    // is sampled every π/32): the rim's closest point to the wall at 5.4 samples.
    let turn = -5.4 * PI / 32.0;
    let rim = Curve::Circle {
        c: P3::new(-0.004, 0.0, 5.0),
        x: V3::new(turn.cos(), turn.sin(), 0.0),
        y: V3::new(-turn.sin(), turn.cos(), 0.0),
        r: 10.0,
    };
    let ts = ssi::curve_surface(&rim, 0.0, TAU, &wall);
    assert_eq!(ts.len(), 2, "{ts:?}");
    // The crossings are 0.4 mm apart along the circle, about the end of the ellipse's major axis
    // (at y = ±√(0.004 / (1/7.2 − 1/20)) ≈ ±0.21: 7.2 and 20 are twice the ellipse's radius of
    // curvature there, 3.6, and the circle's).
    let (p, q) = (rim.point(ts[0]), rim.point(ts[1]));
    assert!(
        (p.y.abs() - 0.21).abs() < 0.01 && (q.y.abs() - 0.21).abs() < 0.01,
        "{p:?} {q:?}"
    );
    assert!(p.y * q.y < 0.0);
}
