//! Designs written as the Fusion 360 Gallery's reconstruction JSON (cm, radians), replayed:
//! each of Fusion's extents, operations and starts builds the body Fusion would.

use cadrs_fusion::gallery::{self, Constrained, Replayed};
use cadrs_fusion::{Outcome, Report};
use serde_json::{Value, json};

fn point(x: f64, y: f64) -> Value {
    json!({"type": "Point3D", "x": x, "y": y, "z": 0.0})
}

fn line(a: &str, b: &str) -> Value {
    json!({"type": "SketchLine", "construction_geom": false, "start_point": a, "end_point": b})
}

fn profile(area: f64, cx: f64, cy: f64) -> Value {
    json!({"loops": [], "properties": {"area": area, "centroid": point(cx, cy)}})
}

/// A sketch on the XY plane: a 4 × 2 cm rectangle from the origin, a circle of radius 0.5 cm
/// at its middle. Its profiles: `whole` (the rectangle less the circle) and `disc`.
fn sketch() -> Value {
    let disc = std::f64::consts::PI * 0.25;
    json!({
        "name": "Sketch1",
        "type": "Sketch",
        "points": {
            "p0": point(0.0, 0.0), "p1": point(4.0, 0.0),
            "p2": point(4.0, 2.0), "p3": point(0.0, 2.0),
            "c": point(2.0, 1.0),
        },
        "curves": {
            "l0": line("p0", "p1"), "l1": line("p1", "p2"),
            "l2": line("p2", "p3"), "l3": line("p3", "p0"),
            "o": {"type": "SketchCircle", "construction_geom": false,
                  "center_point": "c", "radius": 0.5},
        },
        "constraints": {
            "h": {"type": "HorizontalConstraint", "line": "l0"},
            "v": {"type": "VerticalConstraint", "line": "l1"},
            "q": {"type": "PerpendicularConstraint", "line_one": "l1", "line_two": "l2"},
            "e": {"type": "ParallelConstraint", "line_one": "l1", "line_two": "l3"},
            "off": {"type": "OffsetConstraint"},
        },
        "dimensions": {
            "width": {"type": "SketchLinearDimension", "is_driving": true,
                      "parameter": {"value": 4.0}, "entity_one": "p0", "entity_two": "p1",
                      "orientation": "HorizontalDimensionOrientation"},
            "wrong": {"type": "SketchLinearDimension", "is_driving": true,
                      "parameter": {"value": 3.0}, "entity_one": "p0", "entity_two": "p1",
                      "orientation": "HorizontalDimensionOrientation"},
            "height": {"type": "SketchOffsetDimension", "is_driving": true,
                       "parameter": {"value": 2.0}, "line": "l0", "entity_two": "l2"},
            "hole": {"type": "SketchDiameterDimension", "is_driving": true,
                     "parameter": {"value": 1.0}, "curve": "o"},
            "corner": {"type": "SketchAngularDimension", "is_driving": false,
                       "parameter": {"value": std::f64::consts::FRAC_PI_2},
                       "line_one": "l0", "line_two": "l1"},
            "offset": {"type": "SketchOffsetCurvesDimension", "parameter": {"value": 0.1}},
        },
        "profiles": {
            "whole": profile(8.0 - disc, 2.0, 1.0),
            "disc": profile(disc, 2.0, 1.0),
        },
        "transform": {
            "origin": {"x": 0.0, "y": 0.0, "z": 0.0},
            "x_axis": {"x": 1.0, "y": 0.0, "z": 0.0},
            "y_axis": {"x": 0.0, "y": 1.0, "z": 0.0},
            "z_axis": {"x": 0.0, "y": 0.0, "z": 1.0},
        },
    })
}

fn side(distance: f64, taper: f64) -> Value {
    json!({"type": "DistanceExtentDefinition",
           "distance": {"value": distance}, "taper_angle": {"value": taper}})
}

/// An extrude of `profiles` (of the one sketch) with `more` over a 3 cm one-sided new body.
fn extrude(name: &str, profiles: &[&str], more: Value) -> Value {
    let mut e = json!({
        "name": name,
        "type": "ExtrudeFeature",
        "profiles": profiles.iter().map(|p| json!({"profile": p, "sketch": "s"})).collect::<Vec<_>>(),
        "operation": "NewBodyFeatureOperation",
        "start_extent": {"type": "ProfilePlaneStartDefinition"},
        "extent_type": "OneSideFeatureExtentType",
        "extent_one": side(3.0, 0.0),
    });
    for (k, v) in more.as_object().unwrap() {
        e[k] = v.clone();
    }
    e
}

fn replay(extrudes: Vec<Value>) -> Replayed {
    let mut entities = json!({"s": sketch()});
    let mut timeline = vec![json!({"index": 0, "entity": "s"})];
    for (i, e) in extrudes.into_iter().enumerate() {
        let id = format!("x{i}");
        timeline.push(json!({"index": i + 1, "entity": id}));
        entities[id] = e;
    }
    let design = json!({"timeline": timeline, "entities": entities});
    gallery::import("test", &design, None).unwrap()
}

fn all_built(r: &Report) {
    assert!(
        r.rows
            .iter()
            .all(|row| matches!(row.outcome, Outcome::Built)),
        "{}",
        r.text()
    );
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// The hole through the plate, mm³.
const HOLE: f64 = std::f64::consts::PI * 25.0 * 30.0;

#[test]
fn one_side_extrudes_the_profile_along_the_normal() {
    let r = replay(vec![extrude("Extrude1", &["whole"], json!({}))]);
    all_built(&r.report);
    let m = &r.after[0].measured;
    assert!(close(m.volume, 24000.0 - HOLE), "{m:?}");
    assert_eq!((m.bodies, m.faces), (1, 7));
    assert!(close(m.bbox[2], 0.0) && close(m.bbox[5], 30.0), "{m:?}");
}

#[test]
fn a_negative_distance_runs_against_the_normal() {
    let x = extrude(
        "Extrude1",
        &["whole", "disc"],
        json!({"extent_one": side(-3.0, 0.0)}),
    );
    let r = replay(vec![x]);
    all_built(&r.report);
    let m = &r.after[0].measured;
    assert!(close(m.volume, 24000.0), "{m:?}");
    assert!(close(m.bbox[2], -30.0) && close(m.bbox[5], 0.0), "{m:?}");
}

#[test]
fn symmetric_takes_the_distance_each_side_or_in_all() {
    for (full, half) in [(false, 30.0), (true, 15.0)] {
        let mut one = side(3.0, 0.0);
        one["is_full_length"] = json!(full);
        let x = extrude(
            "Extrude1",
            &["whole", "disc"],
            json!({"extent_type": "SymmetricFeatureExtentType", "extent_one": one}),
        );
        let r = replay(vec![x]);
        all_built(&r.report);
        let m = &r.after[0].measured;
        assert!(close(m.bbox[2], -half) && close(m.bbox[5], half), "{m:?}");
    }
}

#[test]
fn two_sides_run_each_their_own_way() {
    let x = extrude(
        "Extrude1",
        &["whole", "disc"],
        json!({"extent_type": "TwoSidesFeatureExtentType",
               "extent_one": side(1.0, 0.0), "extent_two": side(2.0, 0.0)}),
    );
    let r = replay(vec![x]);
    all_built(&r.report);
    let m = &r.after[0].measured;
    assert!(close(m.bbox[2], -20.0) && close(m.bbox[5], 10.0), "{m:?}");
}

#[test]
fn an_offset_start_lifts_the_body_off_its_sketch() {
    let x = extrude(
        "Extrude1",
        &["disc"],
        json!({"start_extent": {"type": "OffsetStartDefinition", "offset": {"value": 1.0}}}),
    );
    let r = replay(vec![x]);
    all_built(&r.report);
    let m = &r.after[0].measured;
    assert!(close(m.volume, HOLE), "{m:?}");
    assert!(close(m.bbox[2], 10.0) && close(m.bbox[5], 40.0), "{m:?}");
}

#[test]
fn a_positive_taper_leans_the_sides_out() {
    let taper = 0.1f64;
    let x = extrude(
        "Extrude1",
        &["disc"],
        json!({"extent_one": side(3.0, taper)}),
    );
    let r = replay(vec![x]);
    all_built(&r.report);
    let m = &r.after[0].measured;
    let top = 5.0 + 30.0 * taper.tan();
    assert!(close(m.bbox[3], 20.0 + top), "{m:?}");
    let frustum = std::f64::consts::PI * 30.0 / 3.0 * (25.0 + 5.0 * top + top * top);
    assert!((m.volume - frustum).abs() < 1e-6 * frustum, "{m:?}");
}

#[test]
fn join_cut_and_intersect_act_on_the_body_before_them() {
    let plate = || extrude("Extrude1", &["whole", "disc"], json!({}));
    let tool = |op: &str, distance: f64| {
        extrude(
            "Extrude2",
            &["disc"],
            json!({"operation": op, "extent_one": side(distance, 0.0)}),
        )
    };
    for (op, distance, volume, faces) in [
        ("CutFeatureOperation", 3.0, 24000.0 - HOLE, 7),
        ("IntersectFeatureOperation", 3.0, HOLE, 3),
        // (a boss 2 cm above the plate)
        ("JoinFeatureOperation", 5.0, 24000.0 + HOLE * 2.0 / 3.0, 8),
    ] {
        let r = replay(vec![plate(), tool(op, distance)]);
        all_built(&r.report);
        let m = &r.after[1].measured;
        assert!(close(m.volume, volume), "{op}: {m:?}");
        assert_eq!((m.bodies, m.faces), (1, faces), "{op}");
    }
}

#[test]
fn faces_an_extrude_continues_are_merged() {
    // (the plate in two halves along its normal: Fusion's body has six faces, not ten)
    let lower = extrude(
        "Extrude1",
        &["whole", "disc"],
        json!({"extent_one": side(1.0, 0.0)}),
    );
    let upper = extrude(
        "Extrude2",
        &["whole", "disc"],
        json!({"operation": "JoinFeatureOperation",
               "start_extent": {"type": "OffsetStartDefinition", "offset": {"value": 1.0}},
               "extent_one": side(2.0, 0.0)}),
    );
    let r = replay(vec![lower, upper]);
    all_built(&r.report);
    let m = &r.after[1].measured;
    assert!(close(m.volume, 24000.0), "{m:?}");
    assert_eq!(m.faces, 6);
}

#[test]
fn constraints_are_added_where_cadrs_has_them() {
    let r = replay(vec![extrude("Extrude1", &["whole"], json!({}))]);
    let came = |kind: &str, what| r.constraints.get(&(kind.to_string(), what)).copied();
    for kind in [
        "HorizontalConstraint",
        "VerticalConstraint",
        "PerpendicularConstraint",
        "ParallelConstraint",
    ] {
        assert_eq!(
            came(kind, Constrained::Added),
            Some(1),
            "{:?}",
            r.constraints
        );
    }
    assert_eq!(came("OffsetConstraint", Constrained::NotImported), Some(1));
}

#[test]
fn dimensions_are_added_with_fusion_s_values() {
    let r = replay(vec![extrude("Extrude1", &["whole"], json!({}))]);
    let came = |kind: &str, what| r.constraints.get(&(kind.to_string(), what)).copied();
    assert_eq!(
        came("SketchLinearDimension", Constrained::Added),
        Some(1),
        "{:?}",
        r.constraints
    );
    // (3 cm between corners 4 cm apart)
    assert_eq!(
        came("SketchLinearDimension", Constrained::Unresolved),
        Some(1)
    );
    for kind in [
        "SketchOffsetDimension",
        "SketchDiameterDimension",
        "SketchAngularDimension",
    ] {
        assert_eq!(
            came(kind, Constrained::Added),
            Some(1),
            "{:?}",
            r.constraints
        );
    }
    assert_eq!(
        came("SketchOffsetCurvesDimension", Constrained::NotImported),
        Some(1)
    );
    // In mm and degrees; the angle Fusion didn't drive is driven.
    let sketch = r
        .doc
        .elements
        .iter()
        .flat_map(|e| e.features())
        .find_map(|f| f.sketch())
        .unwrap();
    let mut values: Vec<(f64, bool)> = sketch
        .geometry
        .dimensions
        .values()
        .map(|d| (d.value, d.driven))
        .collect();
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(
        values,
        [(10.0, false), (20.0, false), (40.0, false), (90.0, true)]
    );
    // The body is the one built without them.
    assert!(close(r.after[0].measured.volume, 24000.0 - HOLE));
}

/// Fusion's profiles that are no one cadrs region: the rectangle whole (cadrs's plate and
/// disc together), the disc with its centroid a tenth of its size off (Fusion's figures of
/// a spline profile are rough), and a sliver of no area, which is left out.
#[test]
fn profiles_fusion_draws_otherwise_are_found() {
    let disc = std::f64::consts::PI * 0.25;
    for (name, p, volume) in [
        ("both", profile(8.0, 2.0, 1.0), 24000.0),
        ("rough", profile(disc, 2.08, 1.0), 3000.0 * disc),
    ] {
        let mut design = json!({
            "timeline": [{"index": 0, "entity": "s"}, {"index": 1, "entity": "x"}],
            "entities": {"s": sketch(), "x": extrude("Extrude1", &[name, "sliver"], json!({}))},
        });
        design["entities"]["s"]["profiles"][name] = p;
        design["entities"]["s"]["profiles"]["sliver"] = profile(1e-9, 3.0, 0.5);
        let r = gallery::import("test", &design, None).unwrap();
        all_built(&r.report);
        assert!(close(r.after[0].measured.volume, volume), "{name}");
    }
}

#[test]
fn a_profile_that_is_no_region_of_its_sketch_is_reported() {
    let mut design = json!({
        "timeline": [{"index": 0, "entity": "s"}, {"index": 1, "entity": "x"}],
        "entities": {"s": sketch(), "x": extrude("Extrude1", &["other"], json!({}))},
    });
    design["entities"]["s"]["profiles"]["other"] = profile(3.0, 1.0, 1.0);
    let r = gallery::import("test", &design, None).unwrap();
    let row = r
        .report
        .rows
        .iter()
        .find(|row| row.name == "Extrude1")
        .unwrap();
    assert!(
        matches!(row.outcome, Outcome::Skipped(_)),
        "{}",
        r.report.text()
    );
    assert!(r.after.is_empty());
}
