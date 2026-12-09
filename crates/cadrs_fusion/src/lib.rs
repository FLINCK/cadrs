//! Fusion designs imported with their history as cadrs features (issue #449).
//!
//! - **`.f3d` / `.f3z`** ([`import`]): cadmpeg reads the file into its CADIR document, whose
//!   typed features `cadrs_cadir` builds; the records cadmpeg leaves untyped (Fusion's
//!   parameter scopes, CADIR's `native.f3d` layer) are read here ([`f3d`]).
//! - **Every importer's contract**: the history is replayed through the command layer, its
//!   result compared with the body the file saved, the saved body kept as an Import in a Part
//!   Studio of its own, and each feature's outcome listed in the [`Report`].

pub mod census;
mod f3d;
pub mod gallery;
pub mod measure;
pub mod replay;
pub mod semantics;
pub mod sweep;

use cadrs_cadir::{Builder, Native, s, st};
pub use cadrs_cadir::{Imported, Outcome, Report, Row, Shape};
use serde_json::Value;

/// Fusion's reading of a CADIR document's native layer.
struct Fusion<'a> {
    scopes: f3d::Scopes<'a>,
    /// The variables made of the user parameters, by the parameter's CADIR id.
    vars: f3d::Vars,
    /// The work axes drawn so far.
    axes: Vec<f3d::WorkAxis>,
}

impl<'a> Native<'a> for Fusion<'a> {
    fn left_out(&self, f: &Value) -> Option<String> {
        let sc = self.scopes.by_id.get(st(f, &["native_ref"])?)?;
        (s(sc, &["tail_flags", "rolled_back"]).and_then(|b| b.as_bool()) == Some(true))
            .then(|| "rolled back (after the timeline marker)".into())
    }

    fn begin(&mut self, b: &mut Builder<'a>, report: &mut Report) {
        self.vars = f3d::variables(b, report);
    }

    fn kind(&self, f: &Value) -> Option<String> {
        let op = s(f, &["definition", "operation"])?;
        let native = st(op, &["value", "kind"]).and_then(|k| k.strip_prefix("f3d:"));
        let scoped = st(f, &["native_ref"])
            .and_then(|n| self.scopes.by_id.get(n))
            .and_then(|sc| st(sc, &["kind"]));
        scoped.or(native).map(str::to_string)
    }

    fn feature(
        &mut self,
        b: &mut Builder<'a>,
        f: &Value,
        name: &str,
        kind: &str,
        op: &Value,
    ) -> Option<Result<Outcome, String>> {
        let v = s(op, &["value"]).unwrap_or(&Value::Null);
        let scope = st(f, &["native_ref"]).filter(|n| self.scopes.by_id.contains_key(n));
        let mut cx = f3d::Cx {
            b,
            f3d: &self.scopes,
            vars: &self.vars,
            axes: &mut self.axes,
        };
        match (kind, st(v, &["kind"])) {
            ("native", Some("f3d:NewComponent")) => Some(Ok(Outcome::Partial(
                "a component begun: its features follow, placed by its occurrence".into(),
            ))),
            ("native", Some("f3d:Extrude" | "f3d:MeshTessellate")) => Some(cx.f3d(f, name, scope?)),
            ("native", Some("f3d:reverse_shape")) => Some(Ok(Outcome::Partial(
                "it turns a surface's normals, which changes nothing in cadrs".into(),
            ))),
            ("native", Some("f3d:insert_bodies")) => Some(cx.insert_bodies(f, name)),
            ("unresolved", _) => {
                let n = st(f, &["native_ref"])?;
                (n.starts_with("f3d:") && n.contains(":design-parameter-scope#"))
                    .then(|| cx.f3d(f, name, n))
            }
            ("extract", _) => Some(cx.insert_bodies(f, name)),
            ("sketch", _) => None,
            // A pattern cadmpeg types names its seeds; its scope's reader has to guess them.
            ("pattern", _) => {
                let n = scope.filter(|n| cx.reads(n))?;
                Some(
                    cx.b.feature(f, name, kind, op)
                        .or_else(|_| cx.f3d(f, name, n)),
                )
            }
            // Any other feature cadmpeg types is read from its scope: its picks are Fusion's own.
            _ => {
                let n = scope?;
                cx.reads(n).then(|| cx.f3d(f, name, n))
            }
        }
    }
}

fn fusion<'a>(ir: &'a Value) -> Option<Box<dyn Native<'a> + 'a>> {
    Some(Box::new(Fusion {
        scopes: f3d::scopes(ir),
        vars: f3d::Vars::default(),
        axes: Vec::new(),
    }))
}

/// Imports the Fusion file `bytes` (named `file_name`) with its design history.
pub fn import(file_name: &str, bytes: &[u8]) -> Result<Imported, String> {
    cadrs_cadir::import_with(file_name, bytes, fusion)
}

/// How the features of `reports` came out, by kind: the importer's coverage table.
pub fn coverage<'a>(reports: impl IntoIterator<Item = &'a Report>) -> String {
    let mut by_kind: std::collections::BTreeMap<&str, [usize; 3]> = Default::default();
    for row in reports.into_iter().flat_map(|r| &r.rows) {
        let n = by_kind.entry(row.kind.as_str()).or_default();
        match row.outcome {
            Outcome::Built => n[0] += 1,
            Outcome::Partial(_) => n[1] += 1,
            Outcome::Skipped(_) => n[2] += 1,
        }
    }
    let mut out = format!(
        "{:<22} {:>6} {:>6} {:>12}\n",
        "feature", "built", "partly", "not imported"
    );
    for (kind, [built, partly, skipped]) in by_kind {
        out += &format!("{kind:<22} {built:>6} {partly:>6} {skipped:>12}\n");
    }
    out
}
