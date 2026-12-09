//! Booleans that once left wrong topology, each reduced to its simplest shape.

use cadrs_kernel::native::*;
use cadrs_kernel::*;
use nalgebra::{Point2, Point3, Vector3};
use std::f64::consts::PI;

fn region(curves: Vec<Curve2>) -> Region {
    Region {
        outer: Loop { curves },
        holes: vec![],
        source: None,
    }
}

/// The XZ plane, its sketch y along +Z.
fn front() -> Plane {
    Plane {
        origin: Point3::origin(),
        x_dir: Vector3::x_axis(),
        normal: -Vector3::y_axis(),
    }
}

/// A rod of radius 12 on the front plane, extruded by `depth`, its circle about a point 23 from
/// the origin at angle `a` (touching the circle of radius 35 inside), split 2e-6 along from where
/// they touch: a sketch's corner on both circles, as tangent circles leave it.
fn rod_touching_inside(k: &mut NativeKernel, a: f64, depth: f64) -> BodyId {
    let c = Point2::new(23.0 * a.cos(), 23.0 * a.sin());
    let t = a + 2e-6 / 12.0;
    let arc = |s: f64| Curve2::Arc {
        center: c,
        radius: 12.0,
        start_angle: s,
        sweep: PI,
        source: None,
    };
    let profile = Profile::new(front(), vec![region(vec![arc(t), arc(t + PI)])]);
    k.extrude(&profile, Extent::Blind(depth)).unwrap().bodies[0]
}

/// The union's edges, none shorter than a micron (but the poles' points), and its check.
fn assert_no_splinters(k: &NativeKernel, out: BodyId, what: &str) {
    let short: Vec<f64> = k
        .edges(out)
        .unwrap()
        .iter()
        .map(|e| e.length)
        .filter(|&l| l > 0.0 && l < 1e-4)
        .collect();
    assert!(short.is_empty(), "{what}: edges {short:?} long");
    let issues = k.get(out).unwrap().check_with(topo::CheckLevel::Full);
    assert!(issues.is_empty(), "{what}: {issues:?}");
}

/// A half disc of radius 35 revolved half a turn about its straight side (a hemisphere whose
/// flat face is the profile's plane) and a rod extruded from that plane into it, its circle
/// touching the rim inside: the sphere and the rod's cylinder are tangent where they touch, and
/// the rod's corner 2e-6 along is that point, not a second vertex with an edge to it.
#[test]
fn rod_into_a_hemisphere_touching_its_rim_leaves_no_splinter() {
    let (s, n) = (Point2::new(0.0, -35.0), Point2::new(0.0, 35.0));
    let half = vec![
        Curve2::Line {
            a: s,
            b: n,
            source: None,
        },
        Curve2::Arc {
            center: Point2::origin(),
            radius: 35.0,
            start_angle: PI / 2.0,
            sweep: -PI,
            source: None,
        },
    ];
    let axis = Axis {
        origin: Point3::origin(),
        dir: Vector3::z_axis(),
    };
    for deg in [-60.0f64, -15.0, 15.0, 60.0] {
        let mut k = NativeKernel::new();
        let ball = k
            .revolve(&Profile::new(front(), vec![region(half.clone())]), axis, PI)
            .unwrap()
            .bodies[0];
        let rod = rod_touching_inside(&mut k, deg.to_radians(), -10.0);
        let out = k.boolean(BoolOp::Union, ball, &[rod]).unwrap().bodies[0];
        assert_no_splinters(&k, out, &format!("at {deg}°"));
    }
}

/// The same rod under a disc of radius 35: its circle's rim is a closed edge, and the rod's
/// corner on it is found anywhere along it, not only within the edge's chord (none, its ends one
/// vertex).
#[test]
fn rod_under_a_disc_touching_its_rim_leaves_no_splinter() {
    let disc = Curve2::Circle {
        center: Point2::origin(),
        radius: 35.0,
        source: None,
    };
    for deg in [75.0f64, 100.0, 222.0] {
        let mut k = NativeKernel::new();
        let top = k
            .extrude(
                &Profile::new(front(), vec![region(vec![disc.clone()])]),
                Extent::Blind(-10.0),
            )
            .unwrap()
            .bodies[0];
        let rod = rod_touching_inside(&mut k, deg.to_radians(), 10.0);
        let out = k.boolean(BoolOp::Union, top, &[rod]).unwrap().bodies[0];
        assert_no_splinters(&k, out, &format!("at {deg}°"));
    }
}
