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

/// Whether a face of the body is a rolling ball's surface.
pub fn has_rolling(k: &NativeKernel, body: BodyId) -> bool {
    let b = k.get(body).unwrap();
    b.faces
        .iter()
        .any(|f| matches!(f.surf, surface::Surface::RollingBall(_)))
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
                    let made = k.fillet(body, &edges, r);
                    let rolled = made
                        .as_ref()
                        .is_ok_and(|m| has_rolling(&k, m.first().unwrap()));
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
                        // (A round the fitted strip can't make either, or only the ball's.)
                        (Err(_), Err(_)) => {}
                        (Ok(_), Err(_)) if rolled => {}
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
    assert_eq!(compare(&[0.4], &[0.7], &[1.0]), 6);
}

/// (`CADRS_ROLLING_TABLE=1` prints each case.)
#[test]
#[ignore = "slow: 216 rounds, each made twice"]
fn rounds_agree_with_their_fitted_strips_at_every_slant() {
    let made = compare(&[0.1, 0.4, 0.8, 1.2], &[0.0, 0.7, 2.0], &[0.2, 1.0, 2.5]);
    assert!(made >= 184, "{made} rounds had a rolling ball's surface");
}

/// A feature on a rounded shape.
#[derive(Clone, Copy, Debug)]
enum Later {
    Mirror,
    Scale,
    Stretch,
    Cut,
    Join,
    Shell,
    Grow,
    Shrink,
    Delete,
    Step,
}

fn later(k: &mut NativeKernel, body: BodyId, what: Later) -> Result<OpResult> {
    let bar = |k: &mut NativeKernel| {
        k.primitive(&Primitive::block(
            Point3::new(2.0, -1.5, -8.0),
            Point3::new(20.0, 1.5, 8.0),
        ))
        .unwrap()
        .first()
        .unwrap()
    };
    let faces = k.faces(body)?;
    match what {
        Later::Mirror => k.transform_motion(
            body,
            &Motion::reflection(
                Point3::new(1.0, 2.0, 3.0),
                Unit::new_normalize(Vector3::new(1.0, 0.5, 0.25)),
            ),
        ),
        Later::Scale => k.scale(body, Point3::new(1.0, 2.0, 3.0), 2.5),
        Later::Stretch => k.scale_axes(body, Point3::origin(), Vector3::new(1.0, 2.0, 0.5)),
        Later::Cut => {
            let bar = bar(k);
            k.boolean(BoolOp::Subtract, body, &[bar])
        }
        Later::Join => {
            let bar = bar(k);
            k.boolean(BoolOp::Union, body, &[bar])
        }
        Later::Shell => {
            let low = faces
                .iter()
                .filter(|f| f.kind == SurfaceKind::Plane)
                .min_by(|a, b| a.center.z.total_cmp(&b.center.z))
                .unwrap();
            k.shell(body, &[low.id], 0.3)
        }
        Later::Grow | Later::Shrink => k.offset(
            body,
            &OffsetSpec {
                distance: if matches!(what, Later::Grow) {
                    0.3
                } else {
                    -0.3
                },
                faces: vec![],
                sharp: false,
            },
        ),
        Later::Delete => {
            let round: Vec<FaceId> = faces
                .iter()
                .filter(|f| f.kind == SurfaceKind::Other)
                .map(|f| f.id)
                .collect();
            k.delete_faces(body, &round)
        }
        Later::Step => {
            let file = k.export_step(&[body])?;
            let read = k.import_step(&file)?;
            k.transform(read[0], &Transform::identity())
        }
    }
}

/// Features on a round with a rolling ball's surface: each as on the fitted round. The cases
/// that differ.
fn features(shapes: &[Shape], features: &[Later]) -> Vec<String> {
    let mut bad = Vec::new();
    for &s in shapes {
        for &what in features {
            // (`CADRS_ROLLING_ONLY="Rod Grow"` runs that case alone.)
            if std::env::var("CADRS_ROLLING_ONLY").is_ok_and(|x| x != format!("{s:?} {what:?}")) {
                continue;
            }
            // (`CADRS_ROLLING_SIDE=exact|fitted` makes and features that round alone, to count
            // its instructions.)
            if let Ok(side) = std::env::var("CADRS_ROLLING_SIDE") {
                let mut k = NativeKernel::new();
                let (body, edges) = shape(&mut k, s, 0.4, 0.7);
                let round = if side == "fitted" {
                    fillet::fitted_rounds(|| k.fillet(body, &edges, 1.0))
                } else {
                    k.fillet(body, &edges, 1.0)
                }
                .unwrap()
                .first()
                .unwrap();
                let made = later(&mut k, round, what);
                outcome(&mut k, made).unwrap();
                continue;
            }
            let mut k = NativeKernel::new();
            let (body, edges) = shape(&mut k, s, 0.4, 0.7);
            let round = k.fillet(body, &edges, 1.0).unwrap().first().unwrap();
            assert!(has_rolling(&k, round), "{s:?}");
            let fitted = fillet::fitted_rounds(|| k.fillet(body, &edges, 1.0))
                .unwrap()
                .first()
                .unwrap();
            assert!(!has_rolling(&k, fitted), "{s:?}");
            let clock = std::time::Instant::now();
            let made = later(&mut k, round, what);
            // An uneven scale, a file and its own removal leave no rolling ball's surface.
            let kept = !matches!(what, Later::Stretch | Later::Step | Later::Delete);
            let keeps = made
                .as_ref()
                .is_ok_and(|m| has_rolling(&k, m.first().unwrap()));
            if keeps != kept {
                bad.push(format!(
                    "{s:?} {what:?}: a rolling ball's surface after it: {keeps}"
                ));
            }
            let got = outcome(&mut k, made);
            let took = clock.elapsed().as_secs_f64();
            let clock = std::time::Instant::now();
            let made = later(&mut k, fitted, what);
            let want = outcome(&mut k, made);
            if std::env::var_os("CADRS_ROLLING_TABLE").is_some() {
                eprintln!(
                    "{s:?} {what:?}: {took:.2} s, fitted {:.2} s",
                    clock.elapsed().as_secs_f64()
                );
            }
            let line = format!("{s:?} {what:?}: {got:?} / fitted {want:?}");
            if std::env::var_os("CADRS_ROLLING_TABLE").is_some() {
                eprintln!("{line}");
            }
            // (A fitted strip's offset is a fit again, to 1e-5 of the size.)
            let near = match what {
                Later::Shell | Later::Grow | Later::Shrink => 1e-5,
                _ => 1e-8,
            };
            match (&got, &want) {
                (Ok(a), Ok(b)) if (a - b).abs() <= near * b.abs() => {}
                // (The fitted strip's offset doesn't always trim.)
                (Ok(_), Err(_)) => {}
                _ => bad.push(line),
            }
        }
    }
    bad
}

#[test]
fn features_take_a_round_as_its_fitted_strip() {
    let bad = features(
        &[Shape::Rod],
        &[Later::Mirror, Later::Stretch, Later::Cut, Later::Grow],
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "slow: forty features, each made twice"]
fn every_feature_takes_a_round_as_its_fitted_strip() {
    let bad = features(
        &[Shape::Rod, Shape::Hole, Shape::Boss, Shape::Half],
        &[
            Later::Mirror,
            Later::Scale,
            Later::Stretch,
            Later::Cut,
            Later::Join,
            Later::Shell,
            Later::Grow,
            Later::Shrink,
            Later::Delete,
            Later::Step,
        ],
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The slanted plane of a rod as a B-spline, which the fillet sees for the plane it is.
#[test]
fn a_b_spline_that_is_a_plane_takes_a_rolling_balls_surface() {
    let mut k = NativeKernel::new();
    let (body, edges) = shape(&mut k, Shape::Rod, 0.4, 0.7);
    let want = k.fillet(body, &edges, 1.0);
    let want = outcome(&mut k, want).unwrap();
    let mut b = Body::clone(k.get(body).unwrap());
    let fi = b
        .faces
        .iter()
        .position(|f| match &f.surf {
            surface::Surface::Plane { f } => f.x.cross(&f.y).cross(&Vector3::z()).norm() > 0.1,
            _ => false,
        })
        .unwrap();
    let (u, v) = heal_split::face_uv_box(&b, fi).unwrap();
    b.faces[fi].surf =
        surface::Surface::Nurbs(std::sync::Arc::new(b.faces[fi].surf.to_nurbs(u, v)));
    assert!(b.check().is_empty(), "{:?}", b.check());
    let body = k.insert(b);
    let edges: Vec<EdgeId> = k
        .edges(body)
        .unwrap()
        .iter()
        .filter(|e| e.curve == CurveKind::Ellipse)
        .map(|e| e.id)
        .collect();
    let made = k.fillet(body, &edges, 1.0);
    assert!(has_rolling(&k, made.as_ref().unwrap().first().unwrap()));
    let got = outcome(&mut k, made).unwrap();
    assert!((got - want).abs() < 1e-9 * want, "{got} vs {want}");
}

/// A chamfer's distance round a groove is the groove's own arc, not a march along it.
#[test]
fn a_knife_edges_chamfer_measures_the_grooves_arc() {
    let mut k = NativeKernel::new();
    let b = k
        .primitive(&Primitive::block(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(10.0, 10.0, 30.0),
        ))
        .unwrap()
        .first()
        .unwrap();
    let g = k
        .primitive(&Primitive::cylinder(
            Point3::new(5.0, -1.0, 30.0),
            Vector3::y(),
            5.0,
            12.0,
        ))
        .unwrap()
        .first()
        .unwrap();
    let grooved = op(&mut k, BoolOp::Subtract, b, g);
    let knives = k
        .edges_at(
            grooved,
            &[Point3::new(0.0, 5.0, 30.0), Point3::new(10.0, 5.0, 30.0)],
        )
        .unwrap();
    let arc = 5.0 * 2.0 * 0.3f64.asin();
    let made = k
        .chamfer_with(
            grooved,
            &knives,
            &ChamferOpts::new(ChamferSpec::TwoDistances(3.0, arc)),
        )
        .unwrap()
        .first()
        .unwrap();
    let m = k.mass_properties(made).unwrap();
    let volume =
        2973.0 - 15.0 * 91f64.sqrt() + 500.0 * 0.3f64.asin() - 125.0 * std::f64::consts::PI;
    assert!(
        (m.volume - volume).abs() < 1e-8,
        "volume {} against {volume}",
        m.volume
    );
}
