//! What the Fusion 360 Gallery's reconstruction designs use: each kind of sketch curve,
//! constraint, dimension, sketch plane and extrude setting, with how many there are and how
//! many designs have one, beside whether cadrs's importer builds it.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// How many of a kind there are, and in how many designs.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Count {
    pub uses: usize,
    pub designs: usize,
}

#[derive(Debug, Default)]
pub struct Census {
    pub designs: usize,
    /// By category ("sketch curve", …), then kind.
    pub counts: BTreeMap<&'static str, BTreeMap<String, Count>>,
}

impl Census {
    /// Counts one design (its JSON).
    pub fn add(&mut self, design: &Value) {
        self.designs += 1;
        let mut seen: BTreeSet<(&'static str, String)> = BTreeSet::new();
        let mut hit = |census: &mut Self, category: &'static str, kind: String| {
            let c = census
                .counts
                .entry(category)
                .or_default()
                .entry(kind.clone())
                .or_default();
            c.uses += 1;
            if seen.insert((category, kind)) {
                c.designs += 1;
            }
        };
        let ty = |v: &Value| v["type"].as_str().unwrap_or("(none)").to_string();
        let entities = design["entities"].as_object();
        let (mut sketches, mut extrudes) = (0, 0);
        for e in entities.into_iter().flat_map(|m| m.values()) {
            match e["type"].as_str() {
                Some("Sketch") => {
                    sketches += 1;
                    for c in e["curves"].as_object().into_iter().flat_map(|m| m.values()) {
                        let construction = c["construction_geom"].as_bool() == Some(true);
                        hit(
                            self,
                            "sketch curve",
                            format!(
                                "{}{}",
                                ty(c),
                                if construction { " (construction)" } else { "" }
                            ),
                        );
                    }
                    for c in e["constraints"]
                        .as_object()
                        .into_iter()
                        .flat_map(|m| m.values())
                    {
                        hit(self, "sketch constraint", ty(c));
                    }
                    for c in e["dimensions"]
                        .as_object()
                        .into_iter()
                        .flat_map(|m| m.values())
                    {
                        hit(self, "sketch dimension", ty(c));
                    }
                    hit(self, "sketch plane", ty(&e["reference_plane"]));
                    for p in e["profiles"]
                        .as_object()
                        .into_iter()
                        .flat_map(|m| m.values())
                    {
                        let loops = p["loops"].as_array().map_or(0, Vec::len);
                        hit(
                            self,
                            "profile",
                            if loops > 1 { "with holes" } else { "one loop" }.into(),
                        );
                        for c in p["loops"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .flat_map(|l| l["profile_curves"].as_array().into_iter().flatten())
                        {
                            hit(self, "profile curve", ty(c));
                        }
                    }
                }
                Some("ExtrudeFeature") => {
                    extrudes += 1;
                    let s = |k: &str| e[k].as_str().unwrap_or("(none)").to_string();
                    hit(self, "extrude operation", s("operation"));
                    hit(self, "extrude extent", s("extent_type"));
                    hit(self, "extrude start", ty(&e["start_extent"]));
                    for side in ["extent_one", "extent_two"] {
                        if e[side].is_object() {
                            hit(self, "extrude end", ty(&e[side]));
                            let taper = e[side]["taper_angle"]["value"].as_f64().unwrap_or(0.0);
                            if taper.abs() > 1e-12 {
                                hit(self, "extrude taper", "tapered side".into());
                            }
                        }
                    }
                    let profiles = e["profiles"].as_array().map_or(0, Vec::len);
                    hit(
                        self,
                        "extrude profiles",
                        if profiles > 1 { "several" } else { "one" }.into(),
                    );
                }
                Some(other) => hit(self, "feature", other.to_string()),
                None => {}
            }
        }
        hit(self, "feature", "Sketch".into());
        let _ = (sketches, extrudes);
        let p = &design["properties"];
        hit(
            self,
            "bodies",
            match p["body_count"].as_u64() {
                Some(1) => "one".into(),
                Some(n) if n > 1 => "several".into(),
                _ => "none".into(),
            },
        );
        for t in p["surface_types"].as_array().into_iter().flatten() {
            let n = t["face_count"].as_u64().unwrap_or(1) as usize;
            let kind = t["surface_type"].as_str().unwrap_or("(none)").to_string();
            hit(self, "face surface", kind.clone());
            if let Some(c) = self
                .counts
                .get_mut("face surface")
                .and_then(|m| m.get_mut(&kind))
            {
                c.uses += n.saturating_sub(1);
            }
        }
    }

    /// The census as Markdown tables, one per category, each kind's row ending with what
    /// `built` says cadrs's importer makes of it.
    pub fn markdown(&self, built: impl Fn(&str, &str) -> &'static str) -> String {
        let mut s = format!("{} designs\n", self.designs);
        for (category, kinds) in &self.counts {
            s += &format!(
                "\n### {category}\n\n| Kind | Uses | Designs | cadrs |\n|---|---:|---:|---|\n"
            );
            let mut rows: Vec<_> = kinds.iter().collect();
            rows.sort_by_key(|(_, c)| std::cmp::Reverse(c.uses));
            for (kind, c) in rows {
                s += &format!(
                    "| {kind} | {} | {} | {} |\n",
                    c.uses,
                    c.designs,
                    built(category, kind)
                );
            }
        }
        s
    }
}
