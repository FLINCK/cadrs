//! The Fusion 360 Gallery's reconstruction designs (a JSON of the Fusion API's sketches and
//! extrudes, <https://github.com/AutodeskAILab/Fusion360GalleryDataset>) replayed as cadrs
//! features. Their lengths are in cm and their axes kept as they are, so a replay compares with
//! the bodies the dataset saved beside each design.

use std::collections::HashMap;

use cadrs_cadir::{
    Builder, Frame, Imported, Outcome, Report, Row, Shape, Studio, cross, dot, nurbs_samples, sub,
};
use cadrs_core::commands::{AddElement, AddSketch, NewElementKind, RenameFeature};
use cadrs_core::document::{BooleanOp, Document, FeatureKind, RegionRef};
use cadrs_core::ids::{ElementId, FeatureId};
use cadrs_core::import::AddImport;
use cadrs_sketch::{CurveId, SketchOp, Vec2};
use serde_json::Value;

use crate::measure::{Measured, measure};
use crate::semantics::{Extent, Extrude};

/// mm per cm.
const CM: f64 = 10.0;

/// A sketch drawn in cadrs.
struct Drawn {
    feature: FeatureId,
    /// Each Fusion curve's cadrs curves (a spline is several Bézier pieces).
    curves: HashMap<String, Vec<CurveId>>,
    /// Each Fusion profile's cadrs region, where one was found.
    profiles: HashMap<String, RegionRef>,
    /// How many regions cadrs finds in it.
    regions: usize,
    /// The cadrs plane faces against the sketch's normal.
    reversed: bool,
}

/// The parts as they were after one of the design's features.
#[derive(Debug, Clone)]
pub struct After {
    /// The feature's id in the design's `entities`.
    pub entity: String,
    pub measured: Measured,
}

/// A design replayed.
pub struct Replayed {
    pub doc: Document,
    pub report: Report,
    /// The parts after each extrude that was built, in the timeline's order.
    pub after: Vec<After>,
}

impl From<Replayed> for Imported {
    fn from(r: Replayed) -> Self {
        Imported {
            doc: r.doc,
            report: r.report,
        }
    }
}

fn num(v: &Value, k: &str) -> Option<f64> {
    v.get(k)?.as_f64()
}

fn vec3(v: &Value) -> Option<[f64; 3]> {
    Some([num(v, "x")?, num(v, "y")?, num(v, "z")?])
}

struct Replay<'a, 'b> {
    b: Builder<'b>,
    entities: &'a serde_json::Map<String, Value>,
    drawn: HashMap<&'a str, Drawn>,
    after: Vec<After>,
}

/// Replays `design` (the JSON of one reconstruction design, named `name`); `saved` is the STEP
/// of the body the dataset saved for it, kept as an Import in a Part Studio of its own and
/// compared with what the history builds.
pub fn import(name: &str, design: &Value, saved: Option<&[u8]>) -> Result<Replayed, String> {
    static NULL: Value = Value::Null;
    let entities = design["entities"]
        .as_object()
        .ok_or("not a reconstruction design: no entities")?;
    let mut s = Studio::new(Document::empty(name.to_string()));
    let run =
        |s: &mut Studio, c: &dyn cadrs_core::command::Command| s.run(c).map_err(|e| e.to_string());
    let mut report = Report {
        file_name: name.to_string(),
        format: "fusion gallery".into(),
        ..Default::default()
    };
    if let Some(step) = saved {
        let el = ElementId::new();
        run(
            &mut s,
            &AddElement {
                id: el,
                kind: NewElementKind::PartStudio,
                name: Some(name.to_string()),
                after: None,
            },
        )?;
        let id = FeatureId::new();
        run(
            &mut s,
            &AddImport {
                element: el,
                feature: id,
                file_name: format!("{name}.step"),
                bytes: std::sync::Arc::new(step.to_vec()),
                y_axis_up: false,
                units: None,
            },
        )?;
        run(
            &mut s,
            &RenameFeature {
                element: el,
                feature: id,
                name: "Saved body".into(),
            },
        )?;
        report.exact = Shape::of(&s.parts(el));
    }
    let el = ElementId::new();
    run(
        &mut s,
        &AddElement {
            id: el,
            kind: NewElementKind::PartStudio,
            name: Some(format!("{name} (history)")),
            after: None,
        },
    )?;
    let mut b = Builder::new(&mut s, el, &NULL, false);
    b.scale = CM;
    b.exact = report.exact;
    let mut r = Replay {
        b,
        entities,
        drawn: HashMap::new(),
        after: Vec::new(),
    };
    let mut timeline: Vec<(u64, &str)> = design["timeline"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| Some((t["index"].as_u64()?, t["entity"].as_str()?)))
        .collect();
    timeline.sort();
    for (_, id) in timeline {
        let Some(e) = entities.get(id) else { continue };
        let name = e["name"].as_str().unwrap_or("").to_string();
        let kind = e["type"].as_str().unwrap_or("?").to_string();
        let outcome = match kind.as_str() {
            "Sketch" => r.sketch(id, e, &name),
            "ExtrudeFeature" => r.extrude(id, e, &name),
            k => Err(format!("{k} is not imported yet")),
        }
        .unwrap_or_else(Outcome::Skipped);
        report.rows.push(Row {
            name,
            kind,
            outcome,
        });
    }
    let after = std::mem::take(&mut r.after);
    drop(r);
    report.replayed = Shape::of(&s.parts(el));
    Ok(Replayed {
        doc: s.doc,
        report,
        after,
    })
}

impl<'a> Replay<'a, '_> {
    fn sketch(&mut self, id: &'a str, e: &'a Value, name: &str) -> Result<Outcome, String> {
        let t = &e["transform"];
        let axis = |k: &str| vec3(&t[k]).ok_or(format!("its transform has no {k}"));
        let frame = Frame {
            origin: axis("origin")?.map(|x| x * CM),
            x: axis("x_axis")?,
            y: axis("y_axis")?,
        };
        let normal = axis("z_axis")?;
        let plane = self.b.plane_for(&frame, name)?;
        let feature = FeatureId::new();
        let element = self.b.el;
        self.b.exec(&AddSketch {
            element,
            feature,
            plane: Some(plane),
        })?;
        self.b.rename(feature, name);
        let pf = plane.frame();
        // A plane facing the other way sees the sketch's counter-clockwise arcs clockwise.
        let mirrored = dot(cross(pf.u, pf.v), frame.normal()) < 0.0;
        let reversed = dot(cross(pf.u, pf.v), normal) < 0.0;
        let to2 = |u: f64, v: f64| -> Vec2 {
            let w = sub(frame.world(u * CM, v * CM), pf.origin);
            Vec2::new(dot(w, pf.u), dot(w, pf.v))
        };
        let points = &e["points"];
        let xy = |p: &Value| -> Option<(f64, f64)> { Some((num(p, "x")?, num(p, "y")?)) };
        let point = |c: &Value, k: &str| -> Option<(f64, f64)> { xy(&points[c[k].as_str()?]) };
        let mut curves: HashMap<String, Vec<CurveId>> = HashMap::new();
        let mut left: Vec<String> = Vec::new();
        for (cid, c) in e["curves"].as_object().into_iter().flatten() {
            let construction = c["construction_geom"].as_bool() == Some(true);
            let kind = c["type"].as_str().unwrap_or("?");
            let ops: Option<Vec<SketchOp>> = match kind {
                "SketchLine" => (|| {
                    let (a, b) = (point(c, "start_point")?, point(c, "end_point")?);
                    let (a, b) = (to2(a.0, a.1), to2(b.0, b.1));
                    Some(if a.distance(b) < 1e-9 {
                        Vec::new()
                    } else {
                        vec![SketchOp::AddPolyline {
                            points: vec![a, b],
                            closed: false,
                            construction,
                            label: "Add line",
                        }]
                    })
                })(),
                "SketchCircle" => (|| {
                    let o = point(c, "center_point")?;
                    Some(vec![SketchOp::AddCircle {
                        center: to2(o.0, o.1),
                        radius: num(c, "radius")? * CM,
                        construction,
                    }])
                })(),
                // (from its start point round its centre by its sweep, as Fusion's own
                // importer redraws it)
                "SketchArc" => (|| {
                    let (o, a) = (point(c, "center_point")?, point(c, "start_point")?);
                    let sweep = num(c, "end_angle")? - num(c, "start_angle")?;
                    let (dx, dy) = (a.0 - o.0, a.1 - o.1);
                    let (sn, cs) = sweep.sin_cos();
                    let z = (o.0 + dx * cs - dy * sn, o.1 + dx * sn + dy * cs);
                    let (center, p0, p1) = (to2(o.0, o.1), to2(a.0, a.1), to2(z.0, z.1));
                    let (start, end) = if (sweep < 0.0) != mirrored {
                        (p1, p0)
                    } else {
                        (p0, p1)
                    };
                    Some(vec![SketchOp::AddArc {
                        center,
                        start,
                        end,
                        construction,
                    }])
                })(),
                "SketchEllipse" => (|| {
                    let o = point(c, "center_point")?;
                    let m = vec3(&c["major_axis"])?;
                    let len = (m[0] * m[0] + m[1] * m[1]).sqrt();
                    let r = num(c, "major_axis_radius")?;
                    Some(vec![SketchOp::AddEllipse {
                        center: to2(o.0, o.1),
                        major: to2(o.0 + m[0] / len * r, o.1 + m[1] / len * r),
                        minor: num(c, "minor_axis_radius")? * CM,
                        construction,
                    }])
                })(),
                // (anticlockwise from its start to its end, as an arc)
                "SketchEllipticalArc" => (|| {
                    let o = point(c, "center_point")?;
                    let (a, z) = (point(c, "start_point")?, point(c, "end_point")?);
                    let m = vec3(&c["major_axis"])?;
                    let len = (m[0] * m[0] + m[1] * m[1]).sqrt();
                    let r = num(c, "major_axis_radius")?;
                    let (p0, p1) = (to2(a.0, a.1), to2(z.0, z.1));
                    let (start, end) = if mirrored { (p1, p0) } else { (p0, p1) };
                    Some(vec![SketchOp::AddEllipseArc {
                        center: to2(o.0, o.1),
                        major: to2(o.0 + m[0] / len * r, o.1 + m[1] / len * r),
                        minor: num(c, "minor_axis_radius")? * CM,
                        start,
                        end,
                        construction,
                    }])
                })(),
                "SketchFittedSpline" | "SketchFixedSpline" => (|| {
                    let pts: Vec<Vec2> = c["control_points"]
                        .as_array()?
                        .iter()
                        .map(|p| xy(p).map(|p| to2(p.0, p.1)))
                        .collect::<Option<_>>()?;
                    let floats = |k: &str| -> Vec<f64> {
                        c[k].as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_f64)
                            .collect()
                    };
                    let deg = c["degree"].as_u64()? as usize;
                    let mut knots = floats("knots");
                    let mut weights = floats("weights");
                    let mut pts = pts;
                    // A periodic spline has its points once: the first `deg` again close it,
                    // over knots carried on by the same steps.
                    if c["periodic"].as_bool() == Some(true) && knots.len() == pts.len() + 1 {
                        let n = pts.len();
                        let period = knots[n] - knots[0];
                        let head: Vec<f64> = (n - deg..n).map(|i| knots[i] - period).collect();
                        let tail: Vec<f64> = (1..=deg).map(|i| knots[i] + period).collect();
                        knots = [head, knots, tail].concat();
                        pts.extend_from_within(..deg);
                        if !weights.is_empty() {
                            weights.extend_from_within(..deg);
                        }
                    }
                    // (Else through the points it was fitted to: near it, not on it.)
                    let periodic = c["periodic"].as_bool() == Some(true);
                    let samples = match nurbs_samples(deg, &knots, &pts, &weights, 8) {
                        Some(s) => s,
                        None => {
                            let mut fit: Vec<Vec2> = c["fit_points"]
                                .as_array()?
                                .iter()
                                .map(|p| xy(p).map(|p| to2(p.0, p.1)))
                                .collect::<Option<_>>()?;
                            if periodic {
                                fit.push(*fit.first()?);
                            }
                            fit
                        }
                    };
                    let closed = samples.first()?.distance(*samples.last()?) < 1e-9;
                    let (start_tangent, end_tangent) = if closed {
                        (None, None)
                    } else {
                        cadrs_sketch::spline::end_derivatives(&samples)
                    };
                    let mut points = samples;
                    if closed {
                        points.pop();
                    }
                    Some(vec![SketchOp::AddSpline {
                        points,
                        periodic: closed,
                        start_tangent,
                        end_tangent,
                        construction,
                    }])
                })(),
                _ => None,
            };
            let Some(ops) = ops else {
                left.push(kind.to_string());
                continue;
            };
            for op in ops {
                match self.b.add_curve(feature, op) {
                    Ok(Some(curve)) => curves.entry(cid.clone()).or_default().push(curve),
                    Ok(None) => {}
                    Err(_) => left.push(kind.to_string()),
                }
            }
        }
        // Each of Fusion's profiles is the cadrs region of its area, about its centroid.
        let mut profiles = HashMap::new();
        let regions = self
            .b
            .geometry(feature)
            .map(|g| cadrs_sketch::region::regions(&g))
            .unwrap_or_default();
        let debug = std::env::var_os("CADRS_FUSION_DEBUG").is_some();
        if debug && let Some(g) = self.b.geometry(feature) {
            // Curve ends no other curve ends at: where a loop is open.
            let ends: Vec<Vec2> = g
                .curves
                .iter()
                .filter(|(_, c)| !c.construction)
                .filter_map(|(id, _)| g.curve_ends(id))
                .flat_map(|(a, b)| [g.pos(a), g.pos(b)])
                .collect();
            for (i, p) in ends.iter().enumerate() {
                let near = ends
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(_, q)| q.distance(*p))
                    .fold(f64::MAX, f64::min);
                if near > 1e-9 {
                    eprintln!("  open end ({:.6}, {:.6}), nearest {near:.3e}", p.x, p.y);
                }
            }
        }
        if debug {
            eprintln!("{name}: {} regions", regions.len());
            for r in &regions {
                let c = r.centroid();
                eprintln!(
                    "  region {:.6} mm² at ({:.4}, {:.4}), {} holes",
                    r.area(),
                    c.x,
                    c.y,
                    r.holes.len()
                );
            }
        }
        for (pid, p) in e["profiles"].as_object().into_iter().flatten() {
            let props = &p["properties"];
            let (Some(area), Some(c)) = (num(props, "area"), xy(&props["centroid"])) else {
                continue;
            };
            let (area, c) = (area * CM * CM, to2(c.0, c.1));
            let size = area.abs().sqrt();
            let found = regions
                .iter()
                .filter(|r| (r.area() - area).abs() <= 1e-4 * area.abs() + 1e-9)
                .map(|r| (r.centroid().distance(c), r))
                .filter(|(d, _)| *d <= 0.02 * size + 1e-6)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if debug {
                eprintln!(
                    "  profile {} {:.6} mm² at ({:.4}, {:.4}): {}",
                    &pid[..8.min(pid.len())],
                    area,
                    c.x,
                    c.y,
                    if found.is_some() {
                        "found"
                    } else {
                        "NOT FOUND"
                    }
                );
            }
            if let Some((_, region)) = found {
                profiles.insert(pid.clone(), RegionRef::new(feature, region));
            }
        }
        self.drawn.insert(
            id,
            Drawn {
                feature,
                curves,
                profiles,
                regions: regions.len(),
                reversed,
            },
        );
        Ok(if left.is_empty() {
            Outcome::Built
        } else {
            left.sort();
            let n = left.len();
            left.dedup();
            Outcome::Partial(format!("{n} curves not drawn ({})", left.join(", ")))
        })
    }

    fn extrude(&mut self, id: &'a str, e: &'a Value, name: &str) -> Result<Outcome, String> {
        let mut regions = Vec::new();
        let mut reversed = None;
        let mut lift: Option<f64> = None;
        for p in e["profiles"].as_array().into_iter().flatten() {
            let (Some(sk), Some(pid)) = (p["sketch"].as_str(), p["profile"].as_str()) else {
                return Err("a profile is not named".into());
            };
            let d = self
                .drawn
                .get(sk)
                .ok_or("its profile's sketch was not drawn")?;
            let region = d.profiles.get(pid).ok_or_else(|| {
                let area = self.entities[sk]["profiles"][pid]["properties"]["area"]
                    .as_f64()
                    .unwrap_or(0.0);
                format!(
                    "a profile of {:.6} mm² is none of its sketch's {} regions",
                    area * CM * CM,
                    d.regions
                )
            })?;
            regions.push(region.clone());
            reversed.get_or_insert(d.reversed);
            // A Fusion sketch holds geometry off its plane (projected edges): the extrude
            // starts where its profile lies.
            let z = num(
                &self.entities[sk]["profiles"][pid]["properties"]["centroid"],
                "z",
            )
            .unwrap_or(0.0)
                * CM;
            match lift {
                None => lift = Some(z),
                Some(l) if (l - z).abs() > 1e-6 => {
                    return Err("its profiles lie at different heights off their sketch".into());
                }
                Some(_) => {}
            }
        }
        if regions.is_empty() {
            return Err("it has no profiles".into());
        }
        let side = |k: &str| -> Result<(f64, f64), String> {
            let v = &e[k];
            let d = num(&v["distance"], "value").ok_or(format!("its {k} has no distance"))?;
            Ok((d * CM, num(&v["taper_angle"], "value").unwrap_or(0.0)))
        };
        let (d1, t1) = side("extent_one")?;
        let extent = match e["extent_type"].as_str() {
            Some("OneSideFeatureExtentType") => Extent::OneSide {
                distance: d1,
                taper: t1,
            },
            Some("SymmetricFeatureExtentType") => Extent::Symmetric {
                distance: if e["extent_one"]["is_full_length"].as_bool() == Some(true) {
                    d1 / 2.0
                } else {
                    d1
                },
                taper: t1,
            },
            Some("TwoSidesFeatureExtentType") => {
                let (d2, t2) = side("extent_two")?;
                Extent::TwoSides {
                    one: d1,
                    two: d2,
                    taper_one: t1,
                    taper_two: t2,
                }
            }
            k => return Err(format!("an extent {k:?} is not imported yet")),
        };
        for k in ["extent_one", "extent_two"] {
            match e[k]["type"].as_str() {
                None | Some("DistanceExtentDefinition" | "SymmetricExtentDefinition") => {}
                Some(k) => return Err(format!("an end {k} is not imported yet")),
            }
        }
        let start_offset = match e["start_extent"]["type"].as_str() {
            Some("ProfilePlaneStartDefinition") | None => 0.0,
            Some("OffsetStartDefinition") => {
                num(&e["start_extent"]["offset"], "value").ok_or("its start offset is not read")?
                    * CM
            }
            Some(k) => return Err(format!("a start {k} is not imported yet")),
        };
        let op = match e["operation"].as_str() {
            Some("NewBodyFeatureOperation") => BooleanOp::New,
            Some("JoinFeatureOperation") => BooleanOp::Add,
            Some("CutFeatureOperation") => BooleanOp::Remove,
            Some("IntersectFeatureOperation") => BooleanOp::Intersect,
            k => return Err(format!("an operation {k:?} is not imported yet")),
        };
        let mut x = Extrude {
            op,
            solid: true,
            reversed: reversed.unwrap_or(false),
            extent,
            start_offset: start_offset + lift.unwrap_or(0.0),
        }
        .feature();
        // (For narrowing a failure down: `CADRS_FUSION_PICK="Extrude4:0,3"` keeps those of
        // that extrude's profiles.)
        if let Some((_, picks)) = std::env::var("CADRS_FUSION_PICK")
            .ok()
            .as_deref()
            .and_then(|v| v.split_once(':'))
            .filter(|(n, _)| *n == name)
        {
            let keep: Vec<usize> = picks.split(',').filter_map(|i| i.parse().ok()).collect();
            let mut i = 0;
            regions.retain(|_| {
                i += 1;
                keep.contains(&(i - 1))
            });
        }
        x.regions = regions;
        // Fusion cuts every body the extrude runs into. (Named so, a boolean that fails says
        // why: left to find what it overlaps, cadrs takes a failed test as no overlap.)
        x.merge_all = matches!(op, BooleanOp::Remove | BooleanOp::Intersect);
        x.merge_faces = true;
        let f = self
            .b
            .add(&Value::Null, name, "Extrude", FeatureKind::Extrude(x))?;
        let outcome = self.b.outcome(f, None);
        if std::env::var_os("CADRS_FUSION_DEBUG").is_some() {
            for p in self.b.s.parts(self.b.el) {
                eprintln!(
                    "{name}: {} {:?}",
                    p.name,
                    p.mass.as_ref().map(|m| (m.volume, m.surface_area))
                );
                for f in &p.solid.faces {
                    eprintln!("    {:?} area {:?} r {:?}", f.kind, f.area, f.radius);
                }
            }
        }
        self.after.push(After {
            entity: id.to_string(),
            measured: measure(&self.b.s.parts(self.b.el)),
        });
        Ok(outcome)
    }
}

impl Drawn {
    /// How many of the sketch's Fusion curves were drawn.
    #[allow(dead_code)]
    fn drawn_curves(&self) -> usize {
        self.curves.len()
    }
}
