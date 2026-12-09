//! Fusion features cadmpeg leaves untyped (`unresolved`), built from the records CADIR's native
//! layer (`native.f3d`) keeps: each feature's parameter scope (`design_parameter_scopes`), whose
//! extrude prologue gives its operation, extent and direction, its fixed parameters the
//! distances, and its profile the sketch (by the entity id the sketch's own scope has). Fusion's
//! lengths there are in cm.

use crate::semantics::{Extent, Extrude};
use std::collections::HashMap;

use cadrs_core::document::{BooleanOp, ExtrudeFeature, FeatureKind};
use serde_json::Value;

use cadrs_cadir::{Builder, Outcome, arr, fmt_num, num, s, st};

/// Fusion's parameter scopes by id, each sketch scope's id by its entity id, and each sketch
/// curve's CADIR entity by Fusion's curve id (its identity's primary id).
pub struct Scopes<'a> {
    pub by_id: HashMap<&'a str, &'a Value>,
    pub sketch_by_entity: HashMap<&'a str, &'a str>,
    pub entity_by_curve: HashMap<i64, Vec<&'a str>>,
    /// Each scope's CADIR feature by the scope's record index (how a Combine names the feature
    /// that made a body).
    pub feature_by_record: HashMap<i64, &'a str>,
}

pub fn scopes(ir: &Value) -> Scopes<'_> {
    let mut by_id = HashMap::new();
    let mut sketch_by_entity = HashMap::new();
    for sc in arr(ir, &["native", "f3d", "design_parameter_scopes"]) {
        let Some(id) = st(sc, &["id"]) else { continue };
        by_id.insert(id, sc);
        if st(sc, &["kind"]) == Some("Sketch")
            && let Some(e) = st(sc, &["entity_id"])
        {
            sketch_by_entity.insert(e, id);
        }
    }
    let mut primary: HashMap<&str, i64> = HashMap::new();
    for c in arr(ir, &["native", "f3d", "sketch_curve_identities"]) {
        if let (Some(id), Some(p)) = (
            st(c, &["id"]),
            s(c, &["primary_id"]).and_then(|v| v.as_i64()),
        ) {
            primary.insert(id, p);
        }
    }
    let mut entity_by_curve: HashMap<i64, Vec<&str>> = HashMap::new();
    for e in arr(ir, &["design", "sketch_entities"]) {
        if let (Some(id), Some(n)) = (st(e, &["id"]), st(e, &["native_ref"]))
            && let Some(&p) = primary.get(n)
        {
            entity_by_curve.entry(p).or_default().push(id);
        }
    }
    let mut feature_of_scope: HashMap<&str, &str> = HashMap::new();
    for f in arr(ir, &["design", "features"]) {
        if let (Some(id), Some(n)) = (st(f, &["id"]), st(f, &["native_ref"])) {
            feature_of_scope.insert(n, id);
        }
    }
    let mut feature_by_record = HashMap::new();
    for (id, sc) in &by_id {
        if let (Some(r), Some(f)) = (
            s(sc, &["record_index"]).and_then(|v| v.as_i64()),
            feature_of_scope.get(id),
        ) {
            feature_by_record.insert(r, *f);
        }
    }
    Scopes {
        by_id,
        sketch_by_entity,
        entity_by_curve,
        feature_by_record,
    }
}

/// The variables made of Fusion's user parameters: each parameter's CADIR id and its
/// variable's name.
#[derive(Default)]
pub(crate) struct Vars {
    by_param: HashMap<String, String>,
}

/// A parameter's expression in cadrs's grammar: its references as `#variable`s, Fusion's
/// `3[mm]` as `3 mm`. `None` when it names a parameter that is no variable.
fn expression(p: &Value, names: &HashMap<String, String>) -> Option<String> {
    let name_of = |r: &Value| {
        st(r, &["target", "value"])
            .and_then(|id| names.get(id))
            .map(|n| format!("#{n}"))
    };
    let d = s(p, &["definition", "value"])?;
    let mut text = String::new();
    match st(d, &["kind"])? {
        "neutral" => {
            text = st(d, &["value", "text"])?.to_string();
            // (the highest first: `$1` is the start of `$10`)
            for (i, r) in arr(d, &["value", "refs"]).iter().enumerate().rev() {
                text = text.replace(&format!("${i}"), &name_of(r)?);
            }
        }
        "source" => {
            for tok in arr(d, &["value", "tokens"]) {
                match st(tok, &["kind"])? {
                    "reference" => text += &name_of(s(tok, &["value"])?)?,
                    _ => text += st(tok, &["value"])?,
                }
            }
        }
        _ => return None,
    }
    Some(text.replace('[', " ").replace(']', ""))
}

/// Fusion's user parameters (those no feature owns) as Variable features, each after the ones
/// it names; one whose expression cadrs reads to another value keeps its value alone.
pub(crate) fn variables(b: &mut Builder<'_>, report: &mut cadrs_cadir::Report) -> Vars {
    use cadrs_core::variables::{VariableFeature, VariableType};
    let params: Vec<&Value> = arr(b.ir, &["design", "parameters"])
        .iter()
        .filter(|p| s(p, &["owner"]).is_none_or(Value::is_null))
        .filter(|p| st(p, &["name"]).is_some_and(|n| !n.is_empty()))
        .collect();
    let mut vars = Vars::default();
    let mut left = params;
    while !left.is_empty() {
        // (those whose references are all made; none such: the rest by their values)
        let ready: Vec<bool> = left
            .iter()
            .map(|p| expression(p, &vars.by_param).is_some())
            .collect();
        let stuck = !ready.contains(&true);
        let mut rest = Vec::new();
        for (p, ready) in left.into_iter().zip(ready) {
            if !ready && !stuck {
                rest.push(p);
                continue;
            }
            let (Some(id), Some(name), Some(v)) = (
                st(p, &["id"]),
                st(p, &["name"]),
                num(p, &["value", "value"]),
            ) else {
                continue;
            };
            let quantity = |k: &str| num(p, &["kind", "value", k]) == Some(1.0);
            let (ty, value, unit) = if quantity("length") {
                (VariableType::Length, v * b.scale, " mm")
            } else if quantity("angle") {
                (VariableType::Angle, v.to_degrees(), " deg")
            } else {
                (VariableType::Number, v, "")
            };
            let literal = format!("{}{unit}", fmt_num(value));
            let expr = expression(p, &vars.by_param).unwrap_or_else(|| literal.clone());
            let kind = |expr: &str| {
                let mut x = VariableFeature::typed(ty, name, expr);
                x.description = "Fusion user parameter".into();
                FeatureKind::Variable(x)
            };
            let Ok(f) = b.add(&Value::Null, name, "Variable", kind(&expr)) else {
                report
                    .notes
                    .push(format!("the parameter {name} was not made a variable"));
                continue;
            };
            let got =
                b.s.doc
                    .element(b.el)
                    .and_then(|e| e.feature(f))
                    .and_then(|x| match &x.kind {
                        FeatureKind::Variable(x) => Some(x.value),
                        _ => None,
                    });
            let same = got.is_some_and(|g| (g - value).abs() <= 1e-9 * value.abs().max(1.0));
            let outcome = if b.error(f).is_some() || !same {
                b.set_kind(f, kind(&literal));
                Outcome::Partial(format!("its expression `{expr}` is not read: its value"))
            } else {
                Outcome::Built
            };
            report.rows.push(cadrs_cadir::Row {
                name: name.to_string(),
                kind: "User parameter".into(),
                outcome,
            });
            vars.by_param.insert(id.to_string(), name.to_string());
        }
        left = rest;
    }
    vars
}

/// The builder with Fusion's scopes beside it: what every reading below works on.
pub(crate) struct Cx<'b, 'a> {
    pub b: &'b mut Builder<'a>,
    pub f3d: &'b Scopes<'a>,
    pub vars: &'b Vars,
    pub axes: &'b mut Vec<WorkAxis>,
}

/// A work axis as drawn: a construction line (`curve` of `sketch`) from `origin` along `dir`.
pub(crate) struct WorkAxis {
    origin: [f64; 3],
    dir: [f64; 3],
    sketch: cadrs_core::ids::FeatureId,
    curve: cadrs_sketch::CurveId,
}

impl<'a> std::ops::Deref for Cx<'_, 'a> {
    type Target = Builder<'a>;
    fn deref(&self) -> &Builder<'a> {
        self.b
    }
}

impl std::ops::DerefMut for Cx<'_, '_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.b
    }
}

impl Cx<'_, '_> {
    /// Fusion's copy of bodies into a component (Copy/Paste, a Base Feature): the bodies the
    /// other components' features made, copied in place, now this feature's component's.
    pub(crate) fn insert_bodies(&mut self, f: &Value, name: &str) -> Result<Outcome, String> {
        use cadrs_core::transform::{TransformFeature, TransformType};
        let here = st(f, &["component"]).ok_or("its component is not named")?;
        // (the copies keep their bodies' place in the assembly: each source component's copied
        // as one of its own features, so its placement moves them with it)
        let mut by_source: Vec<(String, Vec<cadrs_core::ids::PartId>)> = Vec::new();
        for p in self.s.parts(self.el) {
            let Some(c) = self.component_of.get(&p.feature).filter(|c| *c != here) else {
                continue;
            };
            match by_source.iter_mut().find(|(x, _)| x == c) {
                Some((_, v)) => v.push(p.id),
                None => by_source.push((c.clone(), vec![p.id])),
            }
        }
        if by_source.is_empty() {
            return Err("no bodies to copy".into());
        }
        let mut last = None;
        for (c, parts) in by_source {
            let x = TransformFeature {
                transform_type: TransformType::TranslateXyz,
                parts,
                copy: true,
                dx_expr: "0 mm".into(),
                dy_expr: "0 mm".into(),
                dz_expr: "0 mm".into(),
                ..TransformFeature::default()
            };
            let id = self.add(f, name, "Transform", FeatureKind::Transform(x))?;
            self.component_of.insert(id, c);
            last = Some(id);
        }
        Ok(self.outcome(
            last.expect("one copy at least"),
            Some("the bodies of the other components taken as those it copies".into()),
        ))
    }
}

impl Cx<'_, '_> {
    /// Whether [`Self::f3d`] builds the kind of feature `scope` records.
    pub(crate) fn reads(&self, scope: &str) -> bool {
        let kind = self.f3d.by_id.get(scope).and_then(|sc| st(sc, &["kind"]));
        matches!(
            kind,
            Some(
                "Extrude"
                    | "Combine"
                    | "WorkPlane"
                    | "WorkAxis"
                    | "Fillet"
                    | "Chamfer"
                    | "Component Insert"
                    | "Shell"
                    | "R-Pattern"
                    | "C-Pattern"
                    | "Mirror"
                    | "RemoveBody"
                    | "Revolve"
                    | "Loft"
                    | "MeshTessellate"
                    | "Convert Mesh"
            )
        )
    }

    /// A Fusion feature from its parameter scope `scope`.
    pub(crate) fn f3d(&mut self, f: &Value, name: &str, scope: &str) -> Result<Outcome, String> {
        let sc = *self
            .f3d
            .by_id
            .get(scope)
            .ok_or("its Fusion record is not in the file")?;
        match st(sc, &["kind"]) {
            Some("Extrude") => self.f3d_extrude(f, name, sc),
            Some("Combine") => self.f3d_combine(f, name, sc),
            Some("WorkPlane") => self.f3d_work_plane(f, name, sc),
            Some("WorkAxis") => self.f3d_work_axis(name, sc),
            Some("Fillet") => self.f3d_fillet(f, name),
            Some("Chamfer") => self.f3d_chamfer(f, name),
            Some("Component Insert") => Ok(Outcome::Partial(
                "a component inserted: its bodies placed by its occurrences".into(),
            )),
            Some("Shell") => self.f3d_shell(f, name, sc),
            Some("R-Pattern") => self.f3d_rect_pattern(f, name, sc),
            Some("C-Pattern") => self.f3d_circ_pattern(f, name, sc),
            Some("Mirror") => self.f3d_mirror(f, name, sc),
            Some("RemoveBody") => self.f3d_remove_body(f, name),
            Some("Revolve") => self.f3d_revolve(f, name, sc),
            Some("Loft") => self.f3d_loft(f, name, sc),
            // (a mesh beside each body: no body in cadrs or in the saved body, until converted)
            Some("MeshTessellate") => {
                self.meshed = self.s.parts(self.el).iter().map(|p| p.id).collect();
                Ok(Outcome::Partial(
                    "a mesh of each body, which is no body until it is converted".into(),
                ))
            }
            Some("Convert Mesh") => self.f3d_mesh_copy(f, name),
            Some(k) => Err(format!("Fusion {k} is not imported yet")),
            None => Err("its Fusion record has no kind".into()),
        }
    }

    /// An extrude: its profile sketch (the whole sketch: the regions it picks are named by
    /// Fusion's curve ids, not mapped yet), its operation, one side, two sides or symmetric by
    /// distance, its direction.
    fn f3d_extrude(&mut self, f: &Value, name: &str, sc: &Value) -> Result<Outcome, String> {
        let p = s(sc, &["extrude_prologue"]).ok_or("its extrude data is not read")?;
        // (its profile's sketch, else (no profile recorded: an open profile's) the latest)
        let mut sketch_id = String::new();
        let sketch = match st(sc, &["extrude_profile", "entity_id"]) {
            Some(entity) => {
                let sketch_scope = *self
                    .f3d
                    .sketch_by_entity
                    .get(entity)
                    .ok_or("its profile is not a sketch")?;
                sketch_id = self
                    .native_sketches
                    .get(sketch_scope)
                    .ok_or("its profile sketch is not in the design")?
                    .to_string();
                self.sketch(&sketch_id, "")?;
                self.drawn
                    .get(&sketch_id)
                    .ok_or("its sketch was not drawn")?
                    .feature
            }
            None => self
                .s
                .doc
                .element(self.el)
                .and_then(|e| {
                    e.features()
                        .iter()
                        .rev()
                        .find(|y| y.sketch().is_some())
                        .map(|y| y.id)
                })
                .ok_or("its profile is not read")?,
        };
        let fixed = s(sc, &["fixed_extrude_parameters"]).unwrap_or(&Value::Null);
        // (cm; a parameter's scalar, or the value itself)
        let cm = |key: &str| {
            num(fixed, &[key, "scalar", "value"])
                .or_else(|| num(fixed, &[key, "value"]))
                .map(|v| v * 10.0)
        };
        let mut partial = None;
        let taper = num(fixed, &["taper_angle", "value"])
            .or_else(|| num(fixed, &["taper_angle", "scalar", "value"]))
            .unwrap_or(0.0);
        let op = match st(p, &["operation"]) {
            Some("join") => BooleanOp::Add,
            Some("cut") => BooleanOp::Remove,
            Some("intersect") => BooleanOp::Intersect,
            _ => BooleanOp::New,
        };
        // (no fixed distances: parameter-driven ones; the last two lengths the feature owns are
        // its along and against distances, as a fixed one's parameters come)
        let owned = st(f, &["id"])
            .map(|fid| self.owned_lengths(fid))
            .unwrap_or_default();
        let from_params = cm("along_distance").is_none() && owned.len() >= 2;
        let (along, against) = if from_params {
            (Some(owned[owned.len() - 2]), Some(owned[owned.len() - 1]))
        } else {
            (cm("along_distance"), cm("against_distance"))
        };
        if from_params {
            partial = Some("its distances taken from the parameters it owns".into());
        }
        let distance = || along.ok_or("its distance is not read");
        let extent = match st(p, &["extent"]) {
            Some("one_sided_distance") => Extent::OneSide {
                distance: distance()?,
                taper,
            },
            // (Fusion's symmetric distance is each side's)
            Some("symmetric_distance") => Extent::Symmetric {
                distance: distance()?,
                taper,
            },
            Some("two_sided_distance") => Extent::TwoSides {
                one: distance()?,
                two: against.ok_or("its second distance is not read")?,
                taper_one: taper,
                taper_two: num(fixed, &["side_two_taper_angle", "value"])
                    .or_else(|| num(fixed, &["side_two_taper_angle", "scalar", "value"]))
                    .unwrap_or(taper),
            },
            // (the face or body it runs to is not read)
            Some("one_sided_to_face" | "one_sided_to_object") => {
                partial = Some("the face it ends at is not read: up to the next one".into());
                Extent::ToNext { taper }
            }
            Some("one_sided_through_all" | "one_sided_all") => Extent::All { taper },
            Some(e) => return Err(format!("an extent {e} is not imported yet")),
            None => return Err("its extent is not read".into()),
        };
        let fusion = Extrude {
            op,
            solid: s(p, &["solid_operation"]).and_then(|b| b.as_bool()) != Some(false),
            reversed: s(p, &["direction_reversed"]).and_then(|b| b.as_bool()) == Some(true),
            extent,
            start_offset: cm("side_one_offset").unwrap_or(0.0),
        };
        // (two tapered sides on one side: the body, then the cut out of it)
        let (mut x, cut) = match fusion.hollowed().filter(|_| op == BooleanOp::New) {
            Some((body, cut)) => (body, Some(cut)),
            None => (fusion.feature(), None),
        };
        x.sketches = vec![sketch];
        x.merge_faces = true;
        // (a one-sided distance that is a user parameter: the depth as that variable)
        if let Extent::OneSide { distance, .. } = extent
            && distance > 0.0
            && let Some(v) = st(f, &["id"]).and_then(|fid| self.owned_variable(fid, 0, distance))
        {
            x.depth_expr = v;
        }
        // (a thin extrude: no fixed distances, and two wall thicknesses before them)
        let thin = from_params && fixed.is_null() && owned.len() == 4;
        if thin {
            x.body = cadrs_core::document::BodyType::Thin;
            x.thin = cadrs_core::document::ThinWall {
                thickness1: owned[0],
                thickness1_expr: format!("{} mm", fmt_num(owned[0])),
                thickness2: owned[1],
                thickness2_expr: format!("{} mm", fmt_num(owned[1])),
                ..Default::default()
            };
            partial = Some("a thin extrude: its wall's sides taken as its two thicknesses".into());
        }
        // The regions it picks: each the cadrs region bounded by those curves.
        let picked = self.f3d_regions(sc, &sketch_id, sketch);
        if !picked.is_empty() {
            x.sketches.clear();
            x.regions = picked;
        } else if !arr(sc, &["extrude_profile", "region_selection", "regions"]).is_empty() {
            partial = Some("the regions it picks were not found: the whole sketch".into());
        }
        let regions_unfound =
            partial.as_deref() == Some("the regions it picks were not found: the whole sketch");
        let id = self.add(f, name, "Extrude", FeatureKind::Extrude(x.clone()))?;
        // (a thin extrude names no curves: each chain of the sketch's, the wall on either side
        // or both, the one whose part the saved body holds)
        if thin && let Some(g) = self.geometry(sketch) {
            let mut best: Option<(f64, ExtrudeFeature)> = None;
            for chain in chains(&g) {
                for (one, two, flip) in [
                    (owned[0], 0.0, false),
                    (owned[0], 0.0, true),
                    (owned[0], owned[1], false),
                ] {
                    let mut y = x.clone();
                    y.curves = chain.iter().map(|c| (sketch, *c)).collect();
                    y.thin.thickness1 = one;
                    y.thin.thickness2 = two;
                    y.thin.thickness2_expr = format!("{} mm", fmt_num(two));
                    y.thin.flip_wall = flip;
                    self.set_kind(id, FeatureKind::Extrude(y.clone()));
                    if self.error(id).is_none()
                        && let Some(off) = self.off_saved(id)
                        && best.as_ref().is_none_or(|(b, _)| off < *b)
                    {
                        best = Some((off, y));
                    }
                }
            }
            match best {
                Some((off, y)) if off < 1e-3 => {
                    self.set_kind(id, FeatureKind::Extrude(y));
                    partial = Some(
                        "a thin extrude: its curves and its wall's side chosen against the saved body"
                            .into(),
                    );
                }
                _ => self.set_kind(id, FeatureKind::Extrude(x.clone())),
            }
        }
        // (the regions it picks not found: each region alone, then all but one, the set that
        // builds the saved body)
        if regions_unfound
            && let Some(want) = self.exact
            && let Some(g) = self.geometry(sketch)
        {
            let regs = cadrs_sketch::region::regions(&g);
            let n = regs.len();
            if (2..=12).contains(&n) {
                let mut sets: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
                sets.extend((0..n).map(|k| (0..n).filter(|&i| i != k).collect()));
                // (then, adding material, the regions whose own result lies within the saved
                // body's extent: together, then every few of them)
                let mut inside: Vec<usize> = Vec::new();
                let mut chosen = None;
                let mut k = 0;
                while k < sets.len() {
                    let set = sets[k].clone();
                    k += 1;
                    let (ok, shape) = self.f3d_try_regions(id, &x, sketch, &regs, &set, &want);
                    if ok {
                        chosen = Some(set);
                        break;
                    }
                    if set.len() == 1
                        && x.op != BooleanOp::Remove
                        && shape.is_some_and(|g| {
                            (0..3).all(|j| {
                                g.bbox[j] >= want.bbox[j] - 0.05
                                    && g.bbox[j + 3] <= want.bbox[j + 3] + 0.05
                            })
                        })
                    {
                        inside.push(set[0]);
                    }
                    if k == n && inside.len() >= 2 && inside.len() <= 8 {
                        let m = inside.len();
                        let mut subsets: Vec<Vec<usize>> = (1u32..(1 << m))
                            .filter(|b| b.count_ones() >= 2)
                            .map(|b| {
                                (0..m)
                                    .filter(|&i| b & (1 << i) != 0)
                                    .map(|i| inside[i])
                                    .collect()
                            })
                            .collect();
                        subsets.sort_by_key(|v: &Vec<usize>| std::cmp::Reverse(v.len()));
                        for (j, sub) in subsets.into_iter().enumerate() {
                            sets.insert(k + j, sub);
                        }
                    }
                }
                if let Some(set) = chosen {
                    x.sketches.clear();
                    x.regions = set
                        .iter()
                        .map(|&i| cadrs_core::document::RegionRef::new(sketch, &regs[i]))
                        .collect();
                    partial = Some(format!(
                        "{} of its sketch's {n} regions, chosen against the saved body",
                        set.len()
                    ));
                }
                self.set_kind(id, FeatureKind::Extrude(x.clone()));
            }
        }
        if let Some(mut cut) = cut
            && self.error(id).is_none()
        {
            cut.regions = x.regions.clone();
            cut.sketches = x.sketches.clone();
            cut.merge_faces = true;
            cut.merge_scope = self
                .s
                .parts(self.el)
                .iter()
                .filter(|p| p.feature == id)
                .map(|p| p.id)
                .collect();
            cut.merge_scope_set = true;
            let side = format!("{name} (side two)");
            let c = self.add(&Value::Null, &side, "Extrude", FeatureKind::Extrude(cut))?;
            return Ok(match self.error(c) {
                Some(e) => Outcome::Partial(format!("its second side's cut: {e}")),
                None => self.outcome(id, partial),
            });
        }
        if self.error(id).is_some() && !x.symmetric {
            let mut y = x.clone();
            y.flip = !y.flip;
            self.set_kind(id, FeatureKind::Extrude(y));
            if self.error(id).is_some() {
                self.set_kind(id, FeatureKind::Extrude(x));
            }
        }
        Ok(self.outcome(id, partial))
    }
}

impl Cx<'_, '_> {
    /// The cadrs regions of `sketch` (CADIR sketch `sketch_id`) an extrude's region selection
    /// names: each Fusion region's curves, the cadrs region bounded by exactly those, else the
    /// regions within their outline.
    fn f3d_regions(
        &self,
        sc: &Value,
        sketch_id: &str,
        sketch: cadrs_core::ids::FeatureId,
    ) -> Vec<cadrs_core::document::RegionRef> {
        use std::collections::BTreeSet;
        let Some(drawn) = self.drawn.get(sketch_id) else {
            return Vec::new();
        };
        let Some(g) = self.geometry(sketch) else {
            return Vec::new();
        };
        let regs = cadrs_sketch::region::regions(&g);
        let mut out = Vec::new();
        let curves_of = |r: &Value| -> BTreeSet<cadrs_sketch::CurveId> {
            arr(r, &["members"])
                .iter()
                .filter_map(|m| s(m, &["curve_primary_id"]).and_then(|v| v.as_i64()))
                .flat_map(|p| {
                    self.f3d
                        .entity_by_curve
                        .get(&p)
                        .cloned()
                        .unwrap_or_default()
                })
                .filter_map(|e| drawn.curves.get(e).copied())
                .collect()
        };
        let picked = arr(sc, &["extrude_profile", "region_selection", "regions"]);
        // (several loops may be one region's: its outline and its holes)
        if picked.len() > 1 {
            let all: BTreeSet<cadrs_sketch::CurveId> = picked.iter().flat_map(curves_of).collect();
            let one = regs.iter().find(|reg| {
                reg.outer_curves
                    .iter()
                    .chain(reg.hole_curves.iter().flatten())
                    .copied()
                    .collect::<BTreeSet<_>>()
                    == all
            });
            if let Some(reg) = one {
                return vec![cadrs_core::document::RegionRef::new(sketch, reg)];
            }
        }
        for r in picked {
            let want = curves_of(r);
            if want.is_empty() {
                return Vec::new();
            }
            let bounded = |reg: &&cadrs_sketch::region::Region| {
                let have: BTreeSet<cadrs_sketch::CurveId> = reg
                    .outer_curves
                    .iter()
                    .chain(reg.hole_curves.iter().flatten())
                    .copied()
                    .collect();
                have == want
            };
            let found = regs.iter().find(bounded);
            match found {
                Some(reg) => out.push(cadrs_core::document::RegionRef::new(sketch, reg)),
                None => {
                    // (cut up by the sketch's other curves, as projected edges do: the
                    // regions within the outline its own curves draw)
                    let mut only = g.clone();
                    let others: Vec<_> = g.curves.keys().filter(|c| !want.contains(c)).collect();
                    for c in others {
                        only.remove_curve(c);
                    }
                    let outlines = cadrs_sketch::region::regions(&only);
                    let Some(outline) = outlines.iter().find(bounded) else {
                        return Vec::new();
                    };
                    let n = out.len();
                    out.extend(
                        regs.iter()
                            .map(|reg| cadrs_core::document::RegionRef::new(sketch, reg))
                            .filter(|r| outline.contains(r.seed)),
                    );
                    if out.len() == n {
                        return Vec::new();
                    }
                }
            }
        }
        out.dedup();
        out
    }
}

impl Cx<'_, '_> {
    /// The part the Fusion feature recorded at `record` made (the first of its parts now).
    fn f3d_body(&self, record: i64) -> Option<cadrs_core::ids::PartId> {
        let f = self.f3d.feature_by_record.get(&record)?;
        let fid = *self.built.get(*f)?;
        self.s
            .parts(self.el)
            .iter()
            .map(|p| p.id)
            .find(|p| p.feature == fid)
    }

    /// A Combine: its target body joined with, cut by or intersected with its tools (each body
    /// named by the feature that made it), the tools kept where it says.
    fn f3d_combine(&mut self, f: &Value, name: &str, sc: &Value) -> Result<Outcome, String> {
        use cadrs_core::document::{BooleanFeature, BooleanKind};
        let c = s(sc, &["combine_operation"]).ok_or("its combine data is not read")?;
        let body = |b: &Value| {
            s(b, &["body_node", "creating_scope_record_index"]).and_then(|v| v.as_i64())
        };
        let target = s(c, &["target"])
            .and_then(body)
            .and_then(|r| self.f3d_body(r))
            .ok_or("its target body was not built")?;
        let tools: Vec<cadrs_core::ids::PartId> = arr(c, &["tools"])
            .iter()
            .map(|t| body(t).and_then(|r| self.f3d_body(r)))
            .collect::<Option<_>>()
            .ok_or("a tool body was not built")?;
        if tools.is_empty() {
            return Err("it has no tools".into());
        }
        // (into a new component: the result made there, the target left as it was)
        let new_component = st(c, &["destination", "kind"]) == Some("new_component");
        let keep_tools = s(c, &["keep_tools"]).and_then(|b| b.as_bool()) == Some(true);
        let target = if new_component {
            // (a copy of the target combined, the target itself left)
            use cadrs_core::transform::{TransformFeature, TransformType};
            let before: Vec<cadrs_core::ids::PartId> =
                self.s.parts(self.el).iter().map(|p| p.id).collect();
            let copy = TransformFeature {
                transform_type: TransformType::TranslateXyz,
                parts: vec![target],
                copy: true,
                dx_expr: "0 mm".into(),
                dy_expr: "0 mm".into(),
                dz_expr: "0 mm".into(),
                ..TransformFeature::default()
            };
            self.add(
                f,
                &format!("{name} (copy)"),
                "Transform",
                FeatureKind::Transform(copy),
            )?;
            self.s
                .parts(self.el)
                .iter()
                .map(|p| p.id)
                .find(|p| !before.contains(p))
                .ok_or("the target's copy was not made")?
        } else {
            target
        };
        let x = match st(c, &["operation"]) {
            Some("join") => BooleanFeature {
                op: BooleanKind::Union,
                tools: std::iter::once(target).chain(tools).collect(),
                keep_tools,
                ..BooleanFeature::default()
            },
            Some("cut") => BooleanFeature {
                op: BooleanKind::Subtract,
                targets: vec![target],
                tools,
                keep_tools,
                ..BooleanFeature::default()
            },
            Some("intersect") => BooleanFeature {
                op: BooleanKind::Intersect,
                targets: vec![target],
                tools,
                keep_tools,
                ..BooleanFeature::default()
            },
            o => return Err(format!("a combine {o:?} is not imported yet")),
        };
        let id = self.add(f, name, "Boolean", FeatureKind::Boolean(x))?;
        Ok(self.outcome(id, None))
    }
}

impl Cx<'_, '_> {
    /// A Fusion point or direction (cm, Fusion's axes) in cadrs's model space (mm).
    fn f3d_vec(&self, v: [f64; 3], point: bool) -> Option<[f64; 3]> {
        let k = if point { 10.0 / self.scale } else { 1.0 };
        let j = serde_json::json!({"x": v[0] * k, "y": v[1] * k, "z": v[2] * k});
        if point { self.point(&j) } else { self.dir(&j) }
    }

    /// A construction plane: its transform's origin and x, y axes, as a fixed plane.
    fn f3d_work_plane(&mut self, f: &Value, name: &str, sc: &Value) -> Result<Outcome, String> {
        use cadrs_core::plane::{PlaneFeature, PlaneType};
        let t = arr(sc, &["work_plane_transform"]);
        let row = |i: usize| -> Option<[f64; 4]> {
            let r = t.get(i)?.as_array()?;
            Some([
                r.first()?.as_f64()?,
                r.get(1)?.as_f64()?,
                r.get(2)?.as_f64()?,
                r.get(3)?.as_f64()?,
            ])
        };
        let (r0, r1, r2) = (
            row(0).ok_or("its transform is not read")?,
            row(1).ok_or("its transform is not read")?,
            row(2).ok_or("its transform is not read")?,
        );
        let origin = self
            .f3d_vec([r0[3], r1[3], r2[3]], true)
            .ok_or("bad origin")?;
        let u = self
            .f3d_vec([r0[0], r1[0], r2[0]], false)
            .ok_or("bad axis")?;
        let v = self
            .f3d_vec([r0[1], r1[1], r2[1]], false)
            .ok_or("bad axis")?;
        let id = self.add(
            f,
            name,
            "Plane",
            FeatureKind::Plane(PlaneFeature {
                kind: PlaneType::Fixed,
                fixed: Some(cadrs_sketch::PlaneFrame { origin, u, v }),
                ..PlaneFeature::default()
            }),
        )?;
        Ok(self.outcome(id, None))
    }

    /// A rectangular pattern cadmpeg didn't type: each direction's displacement (its length
    /// the spacing), the counts; the seed the only body there is.
    fn f3d_rect_pattern(&mut self, f: &Value, name: &str, sc: &Value) -> Result<Outcome, String> {
        use cadrs_core::document::DirectionRef;
        use cadrs_core::pattern::{LinearDirection, PatternFeature, PatternKind, PatternType};
        use cadrs_sketch::PlaneRef;
        let c =
            s(sc, &["rectangular_pattern_construction"]).ok_or("its pattern data is not read")?;
        // (seed kind 2: bodies, the only one there is; 1: features, taken as the last extrude or
        // revolve before it, as Fusion's selection isn't mapped yet)
        let dist = s(c, &["distribution"]).unwrap_or(&Value::Null);
        let features = num(dist, &["seed_kind", "value"]) != Some(2.0);
        let mut partial = None;
        let (parts_seed, feature_seed) = if features {
            let last = self
                .order
                .iter()
                .rev()
                .find(|id| {
                    self.s
                        .doc
                        .element(self.el)
                        .and_then(|e| e.feature(**id))
                        .is_some_and(|x| {
                            matches!(x.kind, FeatureKind::Extrude(_) | FeatureKind::Revolve(_))
                        })
                })
                .copied()
                .ok_or("no feature before it to pattern")?;
            partial = Some("the feature it patterns taken as the last one before it".into());
            (Vec::new(), vec![last])
        } else {
            let parts = self.s.parts(self.el);
            let [seed] = parts.as_slice() else {
                return Err(format!("its seeds are not named ({} bodies)", parts.len()));
            };
            (vec![seed.id], Vec::new())
        };
        let centered = s(dist, &["symmetric", "value"]).and_then(|b| b.as_bool()) == Some(true);
        let dirs = arr(c, &["directions"]);
        let dir_of = |b: &Self, d: &Value| -> Option<(DirectionRef, bool, f64)> {
            let v: Vec<f64> = arr(d, &["displacement"])
                .iter()
                .filter_map(|x| x.as_f64())
                .collect();
            let [x, y, z] = v.as_slice() else { return None };
            let len = (x * x + y * y + z * z).sqrt();
            if len < 1e-12 {
                return None;
            }
            let r = b.f3d_vec([x / len, y / len, z / len], false)?;
            let k = (0..3).find(|&k| r[k].abs() > 1.0 - 1e-9)?;
            let plane = [PlaneRef::Right, PlaneRef::Front, PlaneRef::Top][k];
            let n = plane.frame().normal();
            Some((
                DirectionRef::PlaneNormal(plane),
                cadrs_cadir::dot(n, r) < 0.0,
                len * 10.0,
            ))
        };
        let count = |key: &str| s(c, &[key]).and_then(|v| v.as_u64()).unwrap_or(1) as u32;
        // (the spacing: the extent, cm, between instances, or from the first to the last)
        let total = s(c, &["distribution", "total_extent", "value"]).and_then(|b| b.as_bool())
            == Some(true);
        let spacing = |key: &str, n: u32| {
            num(c, &[key]).map(|e| {
                let e = e * 10.0;
                if total && n > 1 {
                    e / f64::from(n - 1)
                } else {
                    e
                }
            })
        };
        let first = dirs.first().ok_or("its direction is not read")?;
        let (d1, f1, _) = dir_of(self, first).ok_or("its direction is not an axis")?;
        // (one instance along the first, one direction recorded: that direction the second's,
        // its count and extent)
        let along_second = count("u_count") <= 1 && count("v_count") > 1 && dirs.len() == 1;
        let (uc, ue) = if along_second {
            ("v_count", "v_extent")
        } else {
            ("u_count", "u_extent")
        };
        let p1 = spacing(ue, count(uc)).ok_or("its spacing is not read")?;
        let mut x = PatternFeature {
            kind: PatternKind::Linear,
            pattern_type: if features {
                PatternType::Feature
            } else {
                PatternType::Part
            },
            parts: parts_seed,
            features: feature_seed,
            open_ends: open_ends(c),
            first: LinearDirection {
                direction: Some(d1),
                distance: p1,
                distance_expr: format!("{} mm", fmt_num(p1)),
                count: count(uc),
                flip: f1,
                centered,
                ..LinearDirection::default()
            },
            ..PatternFeature::default()
        };
        if count("v_count") > 1
            && let Some(second) = dirs.get(1)
        {
            let (d2, f2, _) = dir_of(self, second).ok_or("its second direction is not an axis")?;
            let p2 = spacing("v_extent", count("v_count")).ok_or("its spacing is not read")?;
            x.second_on = true;
            x.second = LinearDirection {
                direction: Some(d2),
                distance: p2,
                distance_expr: format!("{} mm", fmt_num(p2)),
                count: count("v_count"),
                flip: f2,
                ..LinearDirection::default()
            };
        }
        let (u_count, v_count) = (x.first.count, if x.second_on { x.second.count } else { 1 });
        let id = self.add(f, name, "Pattern", FeatureKind::Pattern(x.clone()))?;
        // (its suppressed instances: Fusion's numbers for them aren't decoded, so the instances
        // left out that build the saved body, where one set of that many does)
        let suppressed = arr(dist, &["suppressed", "value"]).len();
        if (1..=2).contains(&suppressed)
            && let Some(want) = self.exact
        {
            let cells: Vec<[u32; 2]> = (0..u_count)
                .flat_map(|i| (0..v_count).map(move |j| [i, j]))
                .filter(|c| *c != [0, 0])
                .collect();
            let mut sets: Vec<Vec<[u32; 2]>> = Vec::new();
            // (that many, then (an index Fusion numbers past the grid) fewer)
            for (a, &ca) in cells.iter().enumerate() {
                if suppressed == 2 {
                    for &cb in &cells[a + 1..] {
                        sets.push(vec![ca, cb]);
                    }
                }
            }
            sets.extend(cells.iter().map(|&c| vec![c]));
            let mut found = false;
            for set in sets {
                let mut y = x.clone();
                y.skip_on = true;
                y.skipped = set;
                self.set_kind(id, FeatureKind::Pattern(y));
                if cadrs_cadir::Shape::of(&self.s.parts(self.el)).is_some_and(|g| want.matches(&g))
                {
                    found = true;
                    break;
                }
            }
            if found {
                partial = Some("its suppressed instances chosen against the saved body".into());
            } else {
                self.set_kind(id, FeatureKind::Pattern(x));
                partial = Some(format!(
                    "its {suppressed} suppressed instances are not read (no set builds the saved body)"
                ));
            }
        }
        Ok(self.outcome(id, partial))
    }
}

impl Cx<'_, '_> {
    /// A constant fillet: its radius the length parameter it owns; its edges those of the parts
    /// now that the saved body no longer has (Fusion names them by faces of the saved body).
    fn f3d_fillet(&mut self, f: &Value, name: &str) -> Result<Outcome, String> {
        use cadrs_core::applied::FilletFeature;
        let fid = st(f, &["id"]).ok_or("no id")?;
        let r = self
            .owned_lengths(fid)
            .first()
            .copied()
            .ok_or("its radius is not read")?;
        let entities = self.edges_off_saved(r)?;
        let n = entities.len();
        let x = FilletFeature {
            entities,
            size: r,
            size_expr: self.length_expr(fid, 0, r),
            tangent_propagation: true,
            ..FilletFeature::default()
        };
        let id = self.add(f, name, "Fillet", FeatureKind::Fillet(x))?;
        Ok(self.outcome(id, Some(format!("its {n} edges found from the saved body"))))
    }

    /// An equal-distance chamfer of the distance it owns; like a fillet's, its edges are the
    /// ones off the saved body.
    fn f3d_chamfer(&mut self, f: &Value, name: &str) -> Result<Outcome, String> {
        use cadrs_core::applied::ChamferFeature;
        let fid = st(f, &["id"]).ok_or("no id")?;
        let lengths = self.owned_lengths(fid);
        let d = *lengths.first().ok_or("its distance is not read")?;
        if lengths.len() > 1 {
            return Err("a chamfer of two distances is not imported yet".into());
        }
        let entities = self.edges_off_saved(d)?;
        let n = entities.len();
        let x = ChamferFeature {
            entities,
            distance: d,
            distance_expr: self.length_expr(fid, 0, d),
            tangent_propagation: true,
            ..ChamferFeature::default()
        };
        let id = self.add(f, name, "Chamfer", FeatureKind::Chamfer(x))?;
        Ok(self.outcome(id, Some(format!("its {n} edges found from the saved body"))))
    }

    /// A shell of its thickness; the faces it opens are the ones off the saved body.
    fn f3d_shell(&mut self, f: &Value, name: &str, sc: &Value) -> Result<Outcome, String> {
        use cadrs_core::applied::ShellFeature;
        let o = s(sc, &["direct_face_operation"]).ok_or("its shell data is not read")?;
        let t = num(o, &["thickness"]).ok_or("its thickness is not read")? * self.scale;
        let faces = self.faces_off_saved(t)?;
        let n = faces.len();
        let x = ShellFeature {
            faces,
            thickness: t,
            thickness_expr: st(f, &["id"])
                .map(|fid| self.length_expr(fid, 0, t))
                .unwrap_or_else(|| format!("{} mm", fmt_num(t))),
            outward: s(o, &["outward"]).and_then(|b| b.as_bool()) == Some(true),
            ..ShellFeature::default()
        };
        let id = self.add(f, name, "Shell", FeatureKind::Shell(x.clone()))?;
        let mut said = format!("the {n} faces it opens found from the saved body");
        if self.error(id).is_some() {
            // (the faces found may be more than it opens: the flat ones alone, then the largest)
            let flat: Vec<_> = self.flat_faces(&x.faces);
            let mut tries = vec![flat.clone()];
            tries.extend(flat.first().map(|f| vec![*f]));
            for faces in tries.into_iter().filter(|f| !f.is_empty()) {
                let k = faces.len();
                self.set_kind(id, FeatureKind::Shell(ShellFeature { faces, ..x.clone() }));
                if self.error(id).is_none() {
                    said = format!("{k} flat faces off the saved body taken as those it opens");
                    break;
                }
            }
            if self.error(id).is_some() {
                self.set_kind(id, FeatureKind::Shell(x));
            }
        }
        Ok(self.outcome(id, Some(said)))
    }

    /// Those of `faces` that are planar, the largest first.
    fn flat_faces(
        &self,
        faces: &[cadrs_core::document::FaceRef],
    ) -> Vec<cadrs_core::document::FaceRef> {
        let parts = self.s.parts(self.el);
        let mut flat: Vec<(f64, cadrs_core::document::FaceRef)> = faces
            .iter()
            .filter_map(|r| {
                let part = parts.iter().find(|p| p.id == r.part)?;
                let f = part.solid.faces.iter().find(|f| f.name == r.face)?;
                f.plane.is_some().then(|| (f.area.unwrap_or(0.0), *r))
            })
            .collect();
        flat.sort_by(|a, b| b.0.total_cmp(&a.0));
        flat.into_iter().map(|(_, r)| r).collect()
    }

    /// The variable that the `k`th length parameter feature `fid` owns is (`#name`): one of
    /// `value` mm whose whole expression is a user parameter.
    fn owned_variable(&self, fid: &str, k: usize, value: f64) -> Option<String> {
        let p = arr(self.ir, &["design", "parameters"])
            .iter()
            .filter(|p| st(p, &["owner", "value"]) == Some(fid))
            .filter(|p| num(p, &["kind", "value", "length"]) == Some(1.0))
            .nth(k)
            // (the parameter that holds this length, not another of the feature's)
            .filter(|p| {
                num(p, &["value", "value"])
                    .is_some_and(|v| (v * self.scale - value).abs() <= 1e-9 * value.abs().max(1.0))
            })?;
        let d = s(p, &["definition", "value", "value"])?;
        let refs = arr(d, &["refs"]);
        (st(d, &["text"]) == Some("$0") && refs.len() == 1)
            .then(|| st(&refs[0], &["target", "value"]))
            .flatten()
            .and_then(|id| self.vars.by_param.get(id))
            .map(|n| format!("#{n}"))
    }

    /// A length as typed: the variable that the `k`th length parameter of `fid` is, else
    /// `value` in mm.
    fn length_expr(&self, fid: &str, k: usize, value: f64) -> String {
        self.owned_variable(fid, k, value)
            .unwrap_or_else(|| format!("{} mm", fmt_num(value)))
    }

    /// The length parameters (mm) feature `fid` owns, in order.
    fn owned_lengths(&self, fid: &str) -> Vec<f64> {
        arr(self.ir, &["design", "parameters"])
            .iter()
            .filter(|p| st(p, &["owner", "value"]) == Some(fid))
            .filter(|p| num(p, &["kind", "value", "length"]) == Some(1.0))
            .filter_map(|p| num(p, &["value", "value"]))
            .map(|v| v * self.scale)
            .collect()
    }
}

/// A pattern's computing (of its record `c`): Optimized (0) runs each copy on to the part's
/// boundary, Identical (1) leaves out the copies that would have to, Adjust (2) copies as is.
fn open_ends(c: &Value) -> cadrs_core::pattern::OpenEnds {
    use cadrs_core::pattern::OpenEnds;
    match num(c, &["distribution", "compute_option", "value"]) {
        Some(0.0) => OpenEnds::Extend,
        Some(1.0) => OpenEnds::Skip,
        _ => OpenEnds::AsSeed,
    }
}

impl Cx<'_, '_> {
    /// A sketch `name` on a plane through the axis, holding one construction line from `o`
    /// along `d`.
    fn axis_line(
        &mut self,
        name: &str,
        o: [f64; 3],
        d: [f64; 3],
    ) -> Result<(cadrs_core::ids::FeatureId, cadrs_sketch::CurveId), String> {
        use cadrs_sketch::{SketchOp, Vec2};
        let t = if d[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let y = cadrs_cadir::cross(t, d);
        let n = cadrs_cadir::dot(y, y).sqrt();
        let y = [y[0] / n, y[1] / n, y[2] / n];
        let frame = cadrs_cadir::Frame { origin: o, x: d, y };
        let plane = self.plane_for(&frame, name)?;
        let sketch = cadrs_core::ids::FeatureId::new();
        let element = self.el;
        self.exec(&cadrs_core::commands::AddSketch {
            element,
            feature: sketch,
            plane: Some(plane),
        })?;
        self.rename(sketch, name);
        let pf = plane.frame();
        let to2 = |p: [f64; 3]| {
            let w = cadrs_cadir::sub(p, pf.origin);
            Vec2::new(cadrs_cadir::dot(w, pf.u), cadrs_cadir::dot(w, pf.v))
        };
        let b = [o[0] + d[0] * 10.0, o[1] + d[1] * 10.0, o[2] + d[2] * 10.0];
        let curve = self
            .add_curve(
                sketch,
                SketchOp::AddPolyline {
                    points: vec![to2(o), to2(b)],
                    closed: false,
                    construction: true,
                    label: "Add line",
                },
            )?
            .ok_or("its axis line was not drawn")?;
        Ok((sketch, curve))
    }

    /// The work axis drawn along the line through `o` with direction `d`, if any.
    fn work_axis_along(
        &self,
        o: [f64; 3],
        d: [f64; 3],
    ) -> Option<(cadrs_core::ids::FeatureId, cadrs_sketch::CurveId)> {
        self.axes
            .iter()
            .find(|a| {
                let w = cadrs_cadir::sub(o, a.origin);
                let off = cadrs_cadir::cross(w, a.dir);
                cadrs_cadir::dot(a.dir, d) > 1.0 - 1e-9 && cadrs_cadir::norm3(off) < 1e-6
            })
            .map(|a| (a.sketch, a.curve))
    }

    /// A work axis: cadrs has no axis feature, so a sketch of its name with a construction line
    /// along it, which a later pattern about that line takes as its axis.
    fn f3d_work_axis(&mut self, name: &str, sc: &Value) -> Result<Outcome, String> {
        let c = arr(sc, &["work_axis_construction", "candidates"])
            .first()
            .ok_or("its axis is not read")?;
        let v3 = |k: &str| -> Option<[f64; 3]> {
            let a: Vec<f64> = arr(c, &[k])
                .iter()
                .filter_map(|x| num(x, &["value"]))
                .collect();
            (a.len() == 3).then(|| [a[0], a[1], a[2]])
        };
        let (o, d) = (
            v3("origin").ok_or("its axis is not read")?,
            v3("displacement").ok_or("its axis is not read")?,
        );
        let n = cadrs_cadir::norm3(d);
        if n < 1e-12 {
            return Err("its axis has no direction".into());
        }
        let origin = self.f3d_vec(o, true).ok_or("bad axis")?;
        let dir = self
            .f3d_vec([d[0] / n, d[1] / n, d[2] / n], false)
            .ok_or("bad axis")?;
        let (sketch, curve) = self.axis_line(name, origin, dir)?;
        self.axes.push(WorkAxis {
            origin,
            dir,
            sketch,
            curve,
        });
        Ok(self.outcome(
            sketch,
            Some("a construction line along it: cadrs has no axis feature".into()),
        ))
    }

    /// A circular pattern of features: its axis (inline in the record: an origin axis, else a
    /// construction line drawn along it), its count and angle (the instances spread evenly over
    /// a whole turn); the feature it patterns, and any suppressed instances, chosen against the
    /// saved body (Fusion's numbers for them aren't decoded), else the last extrude or revolve.
    fn f3d_circ_pattern(&mut self, f: &Value, name: &str, sc: &Value) -> Result<Outcome, String> {
        use cadrs_core::document::{AxisRef, OriginAxis};
        use cadrs_core::pattern::{LinearDirection, PatternFeature, PatternKind, PatternType};
        let c = s(sc, &["circular_pattern_construction"]).ok_or("its pattern data is not read")?;
        let count = s(c, &["count"])
            .and_then(|v| v.as_u64())
            .ok_or("its count is not read")? as u32;
        let angle = num(c, &["angle"])
            .ok_or("its angle is not read")?
            .to_degrees();
        let v3 = |k: &str| -> Option<[f64; 3]> {
            let a: Vec<f64> = arr(c, &["axis", k])
                .iter()
                .filter_map(|x| x.as_f64())
                .collect();
            (a.len() == 3).then(|| [a[0], a[1], a[2]])
        };
        let (o, d) = (
            v3("origin").ok_or("its axis is not read")?,
            v3("direction").ok_or("its axis is not read")?,
        );
        let (o, d) = (
            self.f3d_vec(o, true).ok_or("bad axis")?,
            self.f3d_vec(d, false).ok_or("bad axis")?,
        );
        let on_origin = o.iter().all(|x| x.abs() < 1e-9);
        let k = (0..3).find(|&k| d[k].abs() > 1.0 - 1e-9);
        let axis = match (on_origin, k) {
            (true, Some(0)) if d[0] > 0.0 => AxisRef::Origin(OriginAxis::X),
            (true, Some(1)) if d[1] > 0.0 => AxisRef::Origin(OriginAxis::Y),
            (true, Some(2)) if d[2] > 0.0 => AxisRef::Origin(OriginAxis::Z),
            _ => {
                let (sketch, curve) = match self.work_axis_along(o, d) {
                    Some(a) => a,
                    None => self.axis_line(&format!("{name} axis"), o, d)?,
                };
                AxisRef::SketchCurve { sketch, curve }
            }
        };
        let solids: Vec<cadrs_core::ids::FeatureId> = self
            .order
            .iter()
            .rev()
            .filter(|f| {
                self.s
                    .doc
                    .element(self.el)
                    .and_then(|e| e.feature(**f))
                    .is_some_and(|y| {
                        matches!(y.kind, FeatureKind::Extrude(_) | FeatureKind::Revolve(_))
                    })
            })
            .copied()
            .collect();
        let seed = *solids.first().ok_or("no feature before it to pattern")?;
        let symmetric = s(c, &["symmetric", "value"]).and_then(|b| b.as_bool()) == Some(true);
        let full = (angle - 360.0).abs() < 1e-6;
        let x = PatternFeature {
            kind: PatternKind::Circular,
            pattern_type: PatternType::Feature,
            features: vec![seed],
            axis: Some(axis),
            angle,
            angle_expr: format!("{} deg", fmt_num(angle)),
            equal_spacing: full,
            first: LinearDirection {
                count,
                centered: symmetric,
                ..LinearDirection::default()
            },
            ..PatternFeature::default()
        };
        let id = self.add(f, name, "Pattern", FeatureKind::Pattern(x.clone()))?;
        let mut partial =
            Some("the feature it patterns taken as the last one before it".to_string());
        if let Some(want) = self.exact {
            let suppressed = arr(c, &["suppressed", "value"]).len();
            let skips: Vec<Vec<[u32; 2]>> = match suppressed {
                0 => vec![Vec::new()],
                1 => (1..count).map(|i| vec![[i, 0]]).collect(),
                2 => (1..count)
                    .flat_map(|i| (i + 1..count).map(move |j| vec![[i, 0], [j, 0]]))
                    .collect(),
                _ => Vec::new(),
            };
            let mut found = false;
            'seeds: for &sd in &solids {
                for set in &skips {
                    let mut y = x.clone();
                    y.features = vec![sd];
                    y.skip_on = !set.is_empty();
                    y.skipped = set.clone();
                    self.set_kind(id, FeatureKind::Pattern(y));
                    if cadrs_cadir::Shape::of(&self.s.parts(self.el))
                        .is_some_and(|g| want.matches(&g))
                    {
                        found = true;
                        break 'seeds;
                    }
                }
            }
            if found {
                partial = Some("the feature it patterns and its suppressed instances chosen against the saved body".into());
            } else {
                self.set_kind(id, FeatureKind::Pattern(x));
            }
        }
        Ok(self.outcome(id, partial))
    }
}

impl Cx<'_, '_> {
    /// A mirror of bodies about its plane (origin and normal in the record; a plane through the
    /// origin along an axis as that default plane, else a fixed plane), each body there now
    /// mirrored as a new one (its seeds are named natively).
    fn f3d_mirror(&mut self, f: &Value, name: &str, sc: &Value) -> Result<Outcome, String> {
        use cadrs_core::pattern::{MirrorFeature, MirrorPlane, PatternType};
        let m = s(sc, &["mirror_construction"]).ok_or("its mirror data is not read")?;
        let n = self
            .dir(s(m, &["plane_normal"]).ok_or("its plane is not read")?)
            .ok_or("bad plane")?;
        let o = s(m, &["plane_origin"])
            .and_then(|p| {
                let k = 10.0 / self.scale;
                let j = serde_json::json!({"x": num(p, &["x"])? * k, "y": num(p, &["y"])? * k, "z": num(p, &["z"])? * k});
                self.point(&j)
            })
            .ok_or("its plane is not read")?;
        let t = if n[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let u = cadrs_cadir::cross(t, n);
        let l = cadrs_cadir::dot(u, u).sqrt();
        let u = [u[0] / l, u[1] / l, u[2] / l];
        let v = cadrs_cadir::cross(n, u);
        let plane = self.plane_for(
            &cadrs_cadir::Frame {
                origin: o,
                x: u,
                y: v,
            },
            &format!("{name} plane"),
        )?;
        let parts: Vec<cadrs_core::ids::PartId> =
            self.s.parts(self.el).iter().map(|p| p.id).collect();
        if parts.is_empty() {
            return Err("no body to mirror".into());
        }
        let x = MirrorFeature {
            mirror_type: PatternType::Part,
            parts,
            plane: Some(MirrorPlane::Plane(plane)),
            op: cadrs_core::document::BooleanOp::New,
            ..MirrorFeature::default()
        };
        let id = self.add(f, name, "Mirror", FeatureKind::Mirror(x))?;
        Ok(self.outcome(
            id,
            Some("the bodies it mirrors taken as every body there".into()),
        ))
    }

    /// A body removed (Fusion names it only as "Body1" and the like): the body whose removal
    /// builds the saved body, else none.
    fn f3d_remove_body(&mut self, f: &Value, name: &str) -> Result<Outcome, String> {
        use cadrs_core::document::DeletePartFeature;
        let want = self
            .exact
            .ok_or("no saved body to choose the body it removes by")?;
        let parts: Vec<cadrs_core::ids::PartId> =
            self.s.parts(self.el).iter().map(|p| p.id).collect();
        let first = *parts.first().ok_or("no body to remove")?;
        let id = self.add(
            f,
            name,
            "Delete part",
            FeatureKind::DeletePart(DeletePartFeature { parts: vec![first] }),
        )?;
        for p in &parts {
            self.set_kind(
                id,
                FeatureKind::DeletePart(DeletePartFeature { parts: vec![*p] }),
            );
            if cadrs_cadir::Shape::of(&self.s.parts(self.el)).is_some_and(|g| want.matches(&g)) {
                return Ok(self.outcome(
                    id,
                    Some("the body it removes chosen against the saved body".into()),
                ));
            }
        }
        self.set_kind(
            id,
            FeatureKind::DeletePart(DeletePartFeature { parts: vec![first] }),
        );
        Ok(self.outcome(
            id,
            Some("the body it removes is not named: the first taken".into()),
        ))
    }
}

/// The sketch's drawn curves in chains: those joined end to end, a closed curve alone.
fn chains(g: &cadrs_sketch::Sketch) -> Vec<Vec<cadrs_sketch::CurveId>> {
    let ends = |c: cadrs_sketch::CurveId| -> Vec<cadrs_sketch::Vec2> {
        g.curve_ends(c)
            .map(|(a, b)| vec![g.points[a].pos, g.points[b].pos])
            .unwrap_or_default()
    };
    let mut chains: Vec<Vec<cadrs_sketch::CurveId>> = Vec::new();
    for (c, _) in g.curves.iter().filter(|(_, k)| !k.construction) {
        let touching = |chain: &Vec<cadrs_sketch::CurveId>| {
            chain.iter().any(|o| {
                ends(*o)
                    .iter()
                    .any(|p| ends(c).iter().any(|q| (*p - *q).length() < 1e-6))
            })
        };
        let (mut joined, apart): (Vec<_>, Vec<_>) = chains.into_iter().partition(touching);
        let mut chain: Vec<_> = joined.drain(..).flatten().collect();
        chain.push(c);
        chains = apart;
        chains.push(chain);
    }
    chains
}

impl Cx<'_, '_> {
    /// A revolve: the latest sketch before it (the record names no profile), its angles (one
    /// side, or symmetric), solid or surface; its axis (not in the record) the one of the
    /// model's axes or the sketch's lines that builds the saved body, else the model's Z.
    fn f3d_revolve(&mut self, f: &Value, name: &str, sc: &Value) -> Result<Outcome, String> {
        use cadrs_core::document::{AxisRef, BodyType, OriginAxis, RevolveFeature, RevolveType};
        let c = s(sc, &["path_feature_construction"]).ok_or("its revolve data is not read")?;
        let sketch = self
            .s
            .doc
            .element(self.el)
            .and_then(|e| {
                e.features()
                    .iter()
                    .rev()
                    .find(|y| y.sketch().is_some())
                    .map(|y| y.id)
            })
            .ok_or("no sketch before it")?;
        let a1 = num(c, &["angle"])
            .ok_or("its angle is not read")?
            .to_degrees();
        let second = s(c, &["second_side"]);
        let symmetric = second
            .and_then(|x| s(x, &["symmetric"]))
            .and_then(|b| b.as_bool())
            == Some(true);
        let a2 = second.and_then(|x| num(x, &["angle"])).map(f64::to_degrees);
        let (kind, angle) = if symmetric {
            (RevolveType::Symmetric, a1 + a2.unwrap_or(a1))
        } else if (a1.abs() - 360.0).abs() < 1e-6 {
            (RevolveType::Full, 360.0)
        } else {
            (RevolveType::Blind, a1.abs())
        };
        let op = match st(c, &["operation"]) {
            Some("join") => BooleanOp::Add,
            Some("cut") => BooleanOp::Remove,
            Some("intersect") => BooleanOp::Intersect,
            _ => BooleanOp::New,
        };
        let solid = s(c, &["solid"]).and_then(|b| b.as_bool()) != Some(false);
        let mut axes = vec![
            AxisRef::Origin(OriginAxis::Z),
            AxisRef::Origin(OriginAxis::X),
            AxisRef::Origin(OriginAxis::Y),
        ];
        if let Some(g) = self.geometry(sketch) {
            for (id, cv) in &g.curves {
                if matches!(cv.kind, cadrs_sketch::CurveKind::Line { .. }) {
                    axes.push(AxisRef::SketchCurve { sketch, curve: id });
                }
            }
        }
        let x = RevolveFeature {
            sketches: vec![sketch],
            body: if solid {
                BodyType::Solid
            } else {
                BodyType::Surface
            },
            op,
            axis: Some(axes[0]),
            kind,
            angle,
            angle_expr: format!("{} deg", fmt_num(angle)),
            ..RevolveFeature::default()
        };
        let id = self.add(f, name, "Revolve", FeatureKind::Revolve(x.clone()))?;
        if let Some(want) = self.exact {
            for axis in &axes {
                for flip in [false, true] {
                    let mut y = x.clone();
                    y.axis = Some(*axis);
                    y.flip = flip;
                    self.set_kind(id, FeatureKind::Revolve(y));
                    if self.error(id).is_none()
                        && cadrs_cadir::Shape::of(&self.s.parts(self.el))
                            .is_some_and(|g| want.matches(&g))
                    {
                        return Ok(
                            self.outcome(id, Some("its axis chosen against the saved body".into()))
                        );
                    }
                }
            }
            // (none builds it, other features to come: the axis whose result lies within the
            // saved body's extent, the most of its area without passing it)
            let mut best: Option<(f64, AxisRef, bool)> = None;
            for axis in &axes {
                for flip in [false, true] {
                    let mut y = x.clone();
                    y.axis = Some(*axis);
                    y.flip = flip;
                    self.set_kind(id, FeatureKind::Revolve(y));
                    if self.error(id).is_some() {
                        continue;
                    }
                    let Some(g) = cadrs_cadir::Shape::of(&self.s.parts(self.el)) else {
                        continue;
                    };
                    let inside = (0..3).all(|k| {
                        g.bbox[k] >= want.bbox[k] - 0.05 && g.bbox[k + 3] <= want.bbox[k + 3] + 0.05
                    });
                    if inside
                        && g.area <= want.area * 1.001
                        && best.as_ref().is_none_or(|b| g.area > b.0)
                    {
                        best = Some((g.area, *axis, flip));
                    }
                }
            }
            if let Some((_, axis, flip)) = best {
                let mut y = x;
                y.axis = Some(axis);
                y.flip = flip;
                self.set_kind(id, FeatureKind::Revolve(y));
                return Ok(self.outcome(
                    id,
                    Some("its axis the one whose result fits within the saved body".into()),
                ));
            }
            self.set_kind(id, FeatureKind::Revolve(x));
        }
        Ok(self.outcome(
            id,
            Some("its axis is not in the record: the model's Z taken".into()),
        ))
    }
}

impl Cx<'_, '_> {
    /// A loft through its sections (the record numbers them, not mapped yet: the latest that
    /// many sketches, in order), no rails; solid or surface (not read) the one that builds the
    /// saved body, else solid.
    fn f3d_loft(&mut self, f: &Value, name: &str, sc: &Value) -> Result<Outcome, String> {
        use cadrs_core::advanced::{LoftFeature, LoftProfile};
        use cadrs_core::document::BodyType;
        let c = s(sc, &["path_feature_construction"]).ok_or("its loft data is not read")?;
        if !arr(c, &["rail_groups"]).is_empty() {
            return Err("its rails are not imported yet".into());
        }
        let n = arr(c, &["section_records"]).len();
        if n < 2 {
            return Err("its sections are not read".into());
        }
        let sketches: Vec<cadrs_core::ids::FeatureId> = self
            .s
            .doc
            .element(self.el)
            .map(|e| {
                e.features()
                    .iter()
                    .filter(|y| y.sketch().is_some())
                    .map(|y| y.id)
                    .collect()
            })
            .unwrap_or_default();
        if sketches.len() < n {
            return Err("fewer sketches before it than its sections".into());
        }
        let op = match st(c, &["operation"]) {
            Some("join") => BooleanOp::Add,
            Some("cut") => BooleanOp::Remove,
            Some("intersect") => BooleanOp::Intersect,
            _ => BooleanOp::New,
        };
        let x = LoftFeature {
            profiles: sketches[sketches.len() - n..]
                .iter()
                .map(|&k| LoftProfile::Sketch(k))
                .collect(),
            op,
            ..LoftFeature::default()
        };
        let id = self.add(f, name, "Loft", FeatureKind::Loft(x.clone()))?;
        if let Some(want) = self.exact {
            for body in [BodyType::Solid, BodyType::Surface] {
                let mut y = x.clone();
                y.body = body;
                self.set_kind(id, FeatureKind::Loft(y));
                if self.error(id).is_none()
                    && cadrs_cadir::Shape::of(&self.s.parts(self.el))
                        .is_some_and(|g| want.matches(&g))
                {
                    return Ok(self.outcome(id, Some("its sections the latest sketches; solid or surface chosen against the saved body".into())));
                }
            }
            self.set_kind(id, FeatureKind::Loft(x));
        }
        Ok(self.outcome(id, Some("its sections taken as the latest sketches".into())))
    }
}

impl Cx<'_, '_> {
    /// Meshes converted into solids: an exact copy of each body tessellated (the converted
    /// mesh's faces are its triangles; the copy is the more accurate).
    fn f3d_mesh_copy(&mut self, f: &Value, name: &str) -> Result<Outcome, String> {
        use cadrs_core::transform::{TransformFeature, TransformType};
        let parts = std::mem::take(&mut self.meshed);
        if parts.is_empty() {
            return Err("no mesh to convert".into());
        }
        let x = TransformFeature {
            transform_type: TransformType::TranslateXyz,
            parts,
            copy: true,
            dx_expr: "0 mm".into(),
            dy_expr: "0 mm".into(),
            dz_expr: "0 mm".into(),
            ..TransformFeature::default()
        };
        let id = self.add(f, name, "Transform", FeatureKind::Transform(x))?;
        Ok(self.outcome(
            id,
            Some("each mesh made as an exact copy of its body".into()),
        ))
    }
}

impl Cx<'_, '_> {
    /// Extrude `id` (`x`) of `set` of `regs` instead: whether it builds `want`, and what it
    /// builds.
    fn f3d_try_regions(
        &mut self,
        id: cadrs_core::ids::FeatureId,
        x: &ExtrudeFeature,
        sketch: cadrs_core::ids::FeatureId,
        regs: &[cadrs_sketch::region::Region],
        set: &[usize],
        want: &cadrs_cadir::Shape,
    ) -> (bool, Option<cadrs_cadir::Shape>) {
        let mut y = x.clone();
        y.sketches.clear();
        y.regions = set
            .iter()
            .map(|&i| cadrs_core::document::RegionRef::new(sketch, &regs[i]))
            .collect();
        self.set_kind(id, FeatureKind::Extrude(y));
        if self.error(id).is_some() {
            return (false, None);
        }
        let g = cadrs_cadir::Shape::of(&self.s.parts(self.el));
        (g.is_some_and(|g| want.matches(&g)), g)
    }
}
