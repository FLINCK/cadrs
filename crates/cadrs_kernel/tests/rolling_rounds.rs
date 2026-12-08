//! Rounds between a plane and a cylinder it cuts aslant (a rolling ball's surface), over
//! generated shapes: each against the same round with a fitted strip.

use cadrs_kernel::native::*;
use cadrs_kernel::*;
use nalgebra::{Point3, Translation3, Unit, UnitQuaternion, Vector3};

/// The half space below the plane through (0, 0, h) tilted by `tilt` about the level
/// direction at `turn` from x, as a block wide enough for the shapes here.
fn below(k: &mut NativeKernel, h: f64, tilt: f64, turn: f64) -> BodyId {
    let slab = k
        .primitive(&Primitive::block(
            Point3::new(-60.0, -60.0, -120.0),
            Point3::new(60.0, 60.0, 0.0),
        ))
        .unwrap()
        .first()
        .unwrap();
    let about = Unit::new_normalize(Vector3::new(turn.cos(), turn.sin(), 0.0));
    let t = Transform::from_parts(
        Translation3::new(0.0, 0.0, h),
        UnitQuaternion::from_axis_angle(&about, tilt),
    );
    k.transform(slab, &t).unwrap().first().unwrap()
}

fn rod(k: &mut NativeKernel, r: f64, z0: f64, len: f64) -> BodyId {
    k.primitive(&Primitive::cylinder(
        Point3::new(0.0, 0.0, z0),
        Vector3::z(),
        r,
        len,
    ))
    .unwrap()
    .first()
    .unwrap()
}

fn op(k: &mut NativeKernel, o: BoolOp, a: BodyId, b: BodyId) -> BodyId {
    k.boolean(o, a, &[b]).unwrap().first().unwrap()
}

/// The shapes: a name, the body, and the edges to round.
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// A rod cut off aslant: a convex rim, closed.
    Rod,
    /// A hole through a block with a slanted top: the hole's mouth.
    Hole,
    /// A rod standing on a slanted slab: a concave rim.
    Boss,
    /// Half a rod cut off aslant: the rim an arc ending at the flat's edges.
    Half,
    /// A rod cut by two slanted planes: two arcs meeting at two vertices.
    Roof,
    /// A rod whose slanted cut runs out through its base: an arc ending at the base's rim.
    Through,
}

pub fn shape(k: &mut NativeKernel, s: Shape, tilt: f64, turn: f64) -> (BodyId, Vec<EdgeId>) {
    let body = match s {
        Shape::Rod => {
            let (r, h) = (rod(k, 5.0, -20.0, 40.0), below(k, 0.0, tilt, turn));
            op(k, BoolOp::Intersect, r, h)
        }
        Shape::Hole => {
            let block = k
                .primitive(&Primitive::block(
                    Point3::new(-15.0, -15.0, -30.0),
                    Point3::new(15.0, 15.0, 30.0),
                ))
                .unwrap()
                .first()
                .unwrap();
            let h = below(k, 0.0, tilt, turn);
            let cut = op(k, BoolOp::Intersect, block, h);
            let r = rod(k, 5.0, -40.0, 80.0);
            op(k, BoolOp::Subtract, cut, r)
        }
        Shape::Boss => {
            let block = k
                .primitive(&Primitive::block(
                    Point3::new(-15.0, -15.0, -30.0),
                    Point3::new(15.0, 15.0, 30.0),
                ))
                .unwrap()
                .first()
                .unwrap();
            let h = below(k, 0.0, tilt, turn);
            let cut = op(k, BoolOp::Intersect, block, h);
            let r = rod(k, 5.0, -10.0, 40.0);
            op(k, BoolOp::Union, cut, r)
        }
        Shape::Half => {
            let (r, h) = (rod(k, 5.0, -20.0, 40.0), below(k, 0.0, tilt, turn));
            let cut = op(k, BoolOp::Intersect, r, h);
            let half = k
                .primitive(&Primitive::block(
                    Point3::new(-1.0, -20.0, -40.0),
                    Point3::new(20.0, 20.0, 40.0),
                ))
                .unwrap()
                .first()
                .unwrap();
            op(k, BoolOp::Intersect, cut, half)
        }
        Shape::Roof => {
            let (r, h) = (rod(k, 5.0, -20.0, 40.0), below(k, 0.0, tilt, turn));
            let cut = op(k, BoolOp::Intersect, r, h);
            let h = below(k, 0.0, -tilt, turn);
            op(k, BoolOp::Intersect, cut, h)
        }
        Shape::Through => {
            let (r, h) = (rod(k, 5.0, -3.0, 40.0), below(k, 0.0, tilt, turn));
            op(k, BoolOp::Intersect, r, h)
        }
    };
    let edges = k
        .edges(body)
        .unwrap()
        .iter()
        .filter(|e| e.curve == CurveKind::Ellipse)
        .map(|e| e.id)
        .collect();
    (body, edges)
}

/// What a round came to: its volume, or why it is no good.
pub fn outcome(k: &mut NativeKernel, made: Result<OpResult>) -> std::result::Result<f64, String> {
    let body = made.map_err(|e| e.to_string())?.first().unwrap();
    let issues = k.get(body).unwrap().check();
    if !issues.is_empty() {
        return Err(format!("invalid: {}", issues[0]));
    }
    let mesh = k
        .tessellate(body, Tessellation::default())
        .map_err(|e| format!("mesh: {e}"))?;
    if !tess::check_tri_mesh(&mesh).is_watertight() {
        return Err("the mesh leaks".into());
    }
    Ok(k.mass_properties(body).map_err(|e| e.to_string())?.volume)
}

/// Every shape at the slants, turns and radii given: where the fitted round is made, the
/// rolling ball's surface makes the same round (it may also make one the fitted strip can't).
/// The number made with a rolling ball's surface.
fn compare(tilts: &[f64], turns: &[f64], radii: &[f64]) -> usize {
    let shapes = [
        Shape::Rod,
        Shape::Hole,
        Shape::Boss,
        Shape::Half,
        Shape::Roof,
        Shape::Through,
    ];
    let mut bad = Vec::new();
    let mut exact = 0;
    for s in shapes {
        for &tilt in tilts {
            for &turn in turns {
                for &r in radii {
                    let mut k = NativeKernel::new();
                    let (body, edges) = shape(&mut k, s, tilt, turn);
                    if edges.is_empty() {
                        continue;
                    }
                    let before = fillet::rolled();
                    let made = k.fillet(body, &edges, r);
                    let rolled = fillet::rolled() != before;
                    let got = outcome(&mut k, made);
                    let fitted = fillet::fitted_rounds(|| k.fillet(body, &edges, r));
                    let want = outcome(&mut k, fitted);
                    let line = format!(
                        "{s:?} tilt {tilt} turn {turn} r {r}: rolled {rolled}, {got:?} / fitted {want:?}"
                    );
                    if std::env::var_os("CADRS_ROLLING_TABLE").is_some() {
                        eprintln!("{line}");
                    }
                    exact += usize::from(rolled && got.is_ok());
                    match (&got, &want) {
                        (Ok(a), Ok(b)) if (a - b).abs() <= 1e-7 * b.abs() => {}
                        (_, Err(_)) => {}
                        _ => bad.push(line),
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    exact
}

#[test]
fn rounds_agree_with_their_fitted_strips() {
    assert_eq!(compare(&[0.4], &[0.7], &[1.0]), 5);
}

/// (`CADRS_ROLLING_TABLE=1` prints each case.)
#[test]
#[ignore = "slow: 216 rounds, each made twice"]
fn rounds_agree_with_their_fitted_strips_at_every_slant() {
    let made = compare(&[0.1, 0.4, 0.8, 1.2], &[0.0, 0.7, 2.0], &[0.2, 1.0, 2.5]);
    assert!(made >= 168, "{made} rounds had a rolling ball's surface");
}
