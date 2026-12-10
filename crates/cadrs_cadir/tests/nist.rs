//! NIST's CTC-02 as CATIA saved it (not in git: `target/corpus/nist/x/`), imported with its
//! history and held against its STEP twin. Skipped when the file is not there.

use std::path::PathBuf;
use std::sync::Arc;

use cadrs_cadir::{
    Outcome, Shape, Studio, add_scaled, cross, norm3, point_triangle_distance, triangles,
};
use cadrs_core::commands::{AddElement, NewElementKind};
use cadrs_core::document::{Document, FeatureKind};
use cadrs_core::ids::{ElementId, FeatureId};
use cadrs_core::import::AddImport;
use cadrs_core::parts::{Part, PartKind};

fn corpus(name: &str) -> Option<Vec<u8>> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/corpus/nist/x")
        .join(name);
    std::fs::read(p).ok()
}

/// The solids' exact volume (mm³) and area (mm²).
fn size(parts: &[Part]) -> (f64, f64) {
    parts
        .iter()
        .filter(|p| p.kind == PartKind::Solid)
        .filter_map(|p| p.mass.as_ref())
        .fold((0.0, 0.0), |a, m| (a.0 + m.volume, a.1 + m.surface_area))
}

#[test]
#[ignore = "slow: a 13 MB part"]
fn ctc_02_catia_history() {
    let name = "nist_ctc_02_asme1_rc_ct5290_ra.CATPart";
    let Some(bytes) = corpus(name) else {
        eprintln!("{name}: not there, skipped");
        return;
    };
    let i = cadrs_cadir::import(name, &bytes).unwrap();
    eprint!("{}", i.report.text());
    let count = |kind: &str, f: &dyn Fn(&Outcome) -> bool| {
        i.report
            .rows
            .iter()
            .filter(|r| r.kind == kind && f(&r.outcome))
            .count()
    };
    let built = |o: &Outcome| *o == Outcome::Built;
    let placed = |o: &Outcome| matches!(o, Outcome::Partial(w) if w.starts_with("placed"));
    let skipped = |o: &Outcome| matches!(o, Outcome::Skipped(_));
    assert_eq!(count("sketch", &built), 7);
    // (two pockets' limits are not read, and one cuts what the drafts and fillets would make)
    assert_eq!(count("extrude", &built), 14);
    assert_eq!(count("extrude", &skipped), 2);
    assert_eq!(count("hole", &placed), 10);

    let history = i
        .doc
        .elements
        .iter()
        .find(|e| e.name.ends_with("(history)"))
        .unwrap();
    let parts = cadrs_core::rebuild::build(&history.active_features())
        .parts
        .clone();
    let (volume, area) = size(&parts);
    eprintln!("history: {volume:.3} mm³, {area:.3} mm²");

    let Some(step) = corpus("nist_ctc_02_asme1_rc.stp") else {
        eprintln!("no STEP twin: its comparison skipped");
        return;
    };
    let mut s = Studio::new(Document::empty("twin"));
    let el = ElementId::new();
    s.run(&AddElement {
        id: el,
        kind: NewElementKind::PartStudio,
        name: None,
        after: None,
    })
    .unwrap();
    s.run(&AddImport {
        element: el,
        feature: FeatureId::new(),
        file_name: "twin.step".into(),
        bytes: Arc::new(step),
        y_axis_up: false,
        units: None,
    })
    .unwrap();
    let twin = s.parts(el);
    let (twin_volume, twin_area) = size(&twin);
    eprintln!(
        "twin: {twin_volume:.3} mm³, {twin_area:.3} mm²; the history is {:+.1} % and {:+.1} % of it",
        100.0 * (volume / twin_volume - 1.0),
        100.0 * (area / twin_area - 1.0)
    );
    assert!(
        (twin_volume / 47106816.176 - 1.0).abs() < 1e-3,
        "{twin_volume}"
    );

    // The pads between two offsets reach the twin's ends (all but +X, whose lugs are a mirror
    // the file's reader does not type).
    let (a, b) = (
        Shape::of(&parts).unwrap().bbox,
        Shape::of(&twin).unwrap().bbox,
    );
    eprintln!("history box {a:.3?}, twin box {b:.3?}");
    for k in [0, 1, 2, 4, 5] {
        assert!((a[k] - b[k]).abs() < 0.05, "box {k}: {} and {}", a[k], b[k]);
    }

    // (how much of each body's mesh lies on the other's surface)
    let tris = triangles(&twin);
    let on = |of: &[Part], tris: &[[[f64; 3]; 3]]| {
        let points: Vec<[f64; 3]> = of.iter().flat_map(|p| p.solid.positions.clone()).collect();
        let near = points
            .iter()
            .filter(|p| tris.iter().any(|t| point_triangle_distance(**p, t) < 0.05))
            .count();
        100.0 * near as f64 / points.len() as f64
    };
    eprintln!(
        "{:.1} % of the history's mesh points lie on the twin, {:.1} % of the twin's on the history",
        on(&parts, &tris),
        on(&twin, &triangles(&parts))
    );

    // Each hole's wall, a tenth down its full diameter (later pockets widen some below), lies on
    // the twin.
    let features = history.features();
    for f in features {
        let FeatureKind::Hole(h) = &f.kind else {
            continue;
        };
        let sketch = features
            .iter()
            .find(|x| x.id == h.sketches[0])
            .and_then(|x| x.sketch())
            .unwrap();
        let frame = sketch.plane.unwrap().frame();
        let at = frame.to_world(sketch.geometry.points.values().next().unwrap().pos);
        let n = frame.normal();
        let dir = if h.flip { n } else { [-n[0], -n[1], -n[2]] };
        let top = match h.spec.style {
            cadrs_core::hole::HoleStyle::Counterbore => h.spec.cbore_depth.value,
            _ => 0.0,
        };
        let mid = add_scaled(at, dir, top + 0.1 * (h.spec.depth.value - top));
        let (u, v) = (frame.u, cross(dir, frame.u));
        let r = h.spec.diameter.value / 2.0;
        let off = (0..12)
            .map(|k| {
                let a = f64::from(k) * std::f64::consts::TAU / 12.0;
                let p = add_scaled(add_scaled(mid, u, r * a.cos()), v, r * a.sin());
                tris.iter()
                    .map(|t| point_triangle_distance(p, t))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max);
        eprintln!(
            "{}: Ø{} at {at:?} along {dir:?}, {off:.4} mm off the twin",
            f.name, h.spec.diameter.value
        );
        assert!(
            norm3(dir) > 0.99 && off < 0.02 * r + 0.02,
            "{}: {off}",
            f.name
        );
    }
}
