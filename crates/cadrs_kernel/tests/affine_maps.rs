//! `Kernel::transform_affine`: which maps flatten a part, judged by the map's shape and not its
//! scale.

use cadrs_kernel::native::NativeKernel;
use cadrs_kernel::*;
use nalgebra::{Matrix3, Point3, Vector3};

fn block(k: &mut NativeKernel, side: f64) -> BodyId {
    k.primitive(&Primitive::Box {
        min: Point3::origin(),
        max: Point3::new(side, side, side),
    })
    .unwrap()
    .bodies[0]
}

/// A metre block shrunk a millionfold is a micron cube, whose determinant (1e-18) the test once
/// took for a flattening.
#[test]
fn a_uniform_shrink_however_small_keeps_the_part() {
    let mut k = NativeKernel::new();
    let b = block(&mut k, 1000.0);
    let r = k.transform_affine(b, Matrix3::identity() * 1e-6, Vector3::zeros());
    let small = r.expect("a uniform shrink is no flattening").bodies[0];
    let v = k.mass_properties(small).unwrap().volume;
    assert!((v - 1e-9).abs() < 1e-6 * 1e-9, "{v}");
}

/// Squashed to a billionth of its height the block is flat, though the determinant (1e-9) is
/// far from zero.
#[test]
fn a_squash_to_a_billionth_flattens_the_part() {
    let mut k = NativeKernel::new();
    let b = block(&mut k, 10.0);
    let m = Matrix3::from_diagonal(&Vector3::new(1.0, 1.0, 1e-9));
    assert!(matches!(
        k.transform_affine(b, m, Vector3::zeros()),
        Err(KernelError::InvalidParameter(_))
    ));
}
