//! Blends the kernel refuses, each with the error that names why: faces meeting tangentially
//! (nothing to blend) and a chamfer's angle wider than its faces leave room for.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use cadrs_kernel::native::NativeKernel;
use cadrs_kernel::*;

/// `outline` on the top plane, extruded 5 mm.
fn prism(k: &mut NativeKernel, outline: Loop) -> BodyId {
    k.extrude(
        &Profile::of(Plane::top(), vec![outline]),
        Extent::Blind(5.0),
    )
    .unwrap()
    .bodies[0]
}

/// The upright (straight, 5 mm) edge of `body` through (x, y).
fn upright(k: &NativeKernel, body: BodyId, x: f64, y: f64) -> EdgeId {
    k.edges(body)
        .unwrap()
        .into_iter()
        .find(|e| {
            e.curve == CurveKind::Line
                && (e.mid.x - x).abs() < 1e-6
                && (e.mid.y - y).abs() < 1e-6
                && (e.length - 5.0).abs() < 1e-6
        })
        .unwrap_or_else(|| panic!("no upright edge at ({x}, {y})"))
        .id
}

/// A slot 20 mm between its round ends' centres, 10 mm wide: its flat sides run on into the
/// round ends tangentially, along the upright edges where they meet.
fn slot(k: &mut NativeKernel) -> BodyId {
    prism(
        k,
        Loop::from_point([0.0, -5.0])
            .line_to([20.0, -5.0])
            .arc_about([20.0, 0.0], PI)
            .line_to([0.0, 5.0])
            .arc_about([0.0, 0.0], PI)
            .close(),
    )
}

#[test]
fn a_blend_of_an_edge_between_tangent_faces_is_refused_as_tangent() {
    let mut k = NativeKernel::new();
    let b = slot(&mut k);
    let edge = upright(&k, b, 20.0, -5.0);
    let tangent = |r: Result<OpResult>| matches!(r, Err(KernelError::TangentFaces { .. }));
    let fillet = k.fillet(b, &[edge], 1.0);
    assert!(tangent(fillet.clone()), "{fillet:?}");
    let chamfer = k.chamfer(b, &[edge], ChamferSpec::EqualDistance(1.0));
    assert!(tangent(chamfer.clone()), "{chamfer:?}");
}

#[test]
fn a_chamfer_angle_as_wide_as_its_faces_meet_at_is_refused_as_too_wide() {
    let mut k = NativeKernel::new();
    let b = prism(&mut k, Loop::rectangle(0.0, 0.0, 20.0, 10.0));
    // Square faces: an angle under 90° reaches the other face, 90° or more never does.
    let edge = upright(&k, b, 20.0, 0.0);
    let at = |k: &mut NativeKernel, angle: f64| {
        k.chamfer(
            b,
            &[edge],
            ChamferSpec::DistanceAngle {
                distance: 1.0,
                angle,
            },
        )
    };
    assert!(at(&mut k, FRAC_PI_4).is_ok());
    for angle in [FRAC_PI_2, 2.0] {
        let r = at(&mut k, angle);
        assert!(
            matches!(r, Err(KernelError::AngleTooWide { .. })),
            "{angle}: {r:?}"
        );
    }
}

/// A knife edge: the faces meet tangentially, but folded back on each other, the solid thinning
/// to nothing between them. There is a tip to cut off: not refused as tangent.
#[test]
fn a_chamfer_of_a_knife_edge_cuts_its_tip_off() {
    let mut k = NativeKernel::new();
    // A square less the quarter circle about its far corner: the arc meets the two sides
    // tangentially at (10, 0) and (0, 10).
    let b = prism(
        &mut k,
        Loop::from_point([0.0, 0.0])
            .line_to([10.0, 0.0])
            .arc_about([10.0, 10.0], -FRAC_PI_2)
            .close(),
    );
    let v0 = k.mass_properties(b).unwrap().volume;
    let faces = k.get(b).unwrap().faces.len();
    let edge = upright(&k, b, 10.0, 0.0);
    let by_angle = ChamferSpec::DistanceAngle {
        distance: 1.0,
        angle: FRAC_PI_4,
    };
    for spec in [ChamferSpec::EqualDistance(1.0), by_angle] {
        let out = k.chamfer(b, &[edge], spec).unwrap().bodies[0];
        assert!(k.get(out).unwrap().check().is_empty(), "{spec:?}");
        assert_eq!(k.get(out).unwrap().faces.len(), faces + 1, "{spec:?}");
        assert!(k.mass_properties(out).unwrap().volume < v0, "{spec:?}");
    }
}
