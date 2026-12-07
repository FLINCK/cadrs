//! Tier 3 of the Fusion 360 Gallery checks: each reconstruction design's history replayed in
//! cadrs ([`crate::gallery`]), the parts after every extrude measured against the body the
//! dataset saved at that point, and the final parts against the properties Fusion recorded.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use crate::Outcome;
use crate::measure::{Measured, differences};
use crate::sweep::{Run, panic_text};

/// The differences that say the shape is another one (not only cut into other faces).
fn shape_differs(diffs: &[(&'static str, String)]) -> bool {
    diffs
        .iter()
        .any(|(k, _)| !matches!(*k, "faces" | "edges" | "mesh"))
}

fn diffs_json(diffs: &[(&'static str, String)]) -> Value {
    json!(diffs.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>())
}

/// One design's result line.
pub fn item(design: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(design).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let id = design.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let dir = design.parent().unwrap_or(Path::new("."));
    let saved = std::fs::read(dir.join(format!("{id}.step"))).ok();
    let replayed = std::panic::catch_unwind(|| crate::gallery::import(id, &v, saved.as_deref()));
    let r = match replayed {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => return Ok(json!({"id": id, "outcome": "error", "said": e})),
        Err(e) => return Ok(json!({"id": id, "outcome": "panic", "said": panic_text(e)})),
    };
    let constraints: Vec<Value> = r
        .constraints
        .iter()
        .map(|((kind, came), n)| json!([kind, came.label(), n]))
        .collect();
    let rows: Vec<Value> = r
        .report
        .rows
        .iter()
        .map(|row| {
            let (o, said) = match &row.outcome {
                Outcome::Built => ("built", ""),
                Outcome::Partial(w) => ("partly", w.as_str()),
                Outcome::Skipped(w) => ("skipped", w.as_str()),
            };
            json!({"name": row.name, "kind": row.kind, "outcome": o, "said": said})
        })
        .collect();
    // The body the dataset saved after each extrude, by the extrude's entity.
    let files: BTreeMap<&str, &str> = v["sequence"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s["entity"].as_str()?, s["step"].as_str()?)))
        .collect();
    let mut steps = Vec::new();
    let mut first_bad = None;
    for (i, a) in r.after.iter().enumerate() {
        let Some(file) = files.get(a.entity.as_str()) else {
            continue;
        };
        let name = v["entities"][&a.entity]["name"].as_str().unwrap_or("");
        let want = match crate::sweep::body(&dir.join(file)) {
            Ok((m, _, _)) => m,
            Err(e) => {
                steps.push(json!({"name": name, "saved": e}));
                continue;
            }
        };
        let diffs = differences(&a.measured, &want);
        if shape_differs(&diffs) && first_bad.is_none() {
            first_bad = Some(i);
        }
        steps.push(json!({"name": name, "diffs": diffs_json(&diffs)}));
    }
    let last = r.after.last().map(|a| a.measured.clone());
    // Against the body the dataset saved, as cadrs reads it: the properties Fusion recorded
    // are of another state of some designs (another count of bodies, another centre of mass).
    let recorded = Measured::recorded(&v["properties"]);
    let body = crate::sweep::body(&dir.join(format!("{id}.step")))
        .ok()
        .map(|(m, _, _)| m);
    let inconsistent =
        matches!((&body, &recorded), (Some(b), Some(r)) if shape_differs(&differences(b, r)));
    // (they disagree: the history may build either)
    let against = |want: &Option<Measured>| match (&last, want) {
        (Some(got), Some(want)) => differences(got, want),
        (None, _) => vec![("no body", "no extrude was built".to_string())],
        _ => Vec::new(),
    };
    let mut final_diffs = against(&recorded.clone().or(body.clone()));
    if inconsistent && shape_differs(&final_diffs) {
        final_diffs = against(&body);
    }
    let all_built = r
        .report
        .rows
        .iter()
        .all(|row| matches!(row.outcome, Outcome::Built));
    let outcome = if shape_differs(&final_diffs) {
        if all_built { "differs" } else { "incomplete" }
    } else if !all_built {
        "partly"
    } else if first_bad.is_some() {
        "differs on the way"
    } else if final_diffs
        .iter()
        .any(|(k, _)| matches!(*k, "faces" | "edges"))
    {
        "other faces"
    } else {
        "pass"
    };
    Ok(json!({
        "id": id,
        "result": outcome,
        "rows": rows,
        "steps": steps,
        "first_bad": first_bad.map(|i| steps.get(i).cloned()),
        "final": diffs_json(&final_diffs),
        "recorded_is_not_the_body": inconsistent,
        "constraints": constraints,
    }))
}

/// A message with its numbers taken out, so the same failure on other values counts as one.
fn normalised(s: &str) -> String {
    let mut out = String::new();
    let mut in_number = false;
    for c in s.chars() {
        if c.is_ascii_digit() || (in_number && matches!(c, '.' | 'e' | '-')) {
            if !in_number {
                out.push('#');
            }
            in_number = true;
        } else {
            in_number = false;
            out.push(c);
        }
    }
    out.chars().take(110).collect()
}

/// Replay results as a summary: how the designs ended, why features were left out, and the
/// kinds of difference at the first extrude that goes wrong.
/// The time of the designs whose history builds the part with the same faces: CPU time
/// where it was recorded (`cpu_seconds`), else wall time; the total, the spread and the slowest.
fn times(results: &[Value]) -> String {
    let mut all: Vec<(f64, &str)> = results
        .iter()
        .filter(|r| r["result"] == "pass")
        .filter_map(|r| {
            let t = r["cpu_seconds"].as_f64().or(r["seconds"].as_f64())?;
            Some((t, r["id"].as_str()?))
        })
        .collect();
    if all.is_empty() {
        return String::new();
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |q: f64| all[((all.len() - 1) as f64 * q) as usize].0;
    let total: f64 = all.iter().map(|t| t.0).sum();
    let mut s = format!(
        "  time of the {} that pass: {total:.0} s; median {:.2} s, 90% under {:.2} s, 99% under {:.2} s\n",
        all.len(),
        at(0.5),
        at(0.9),
        at(0.99)
    );
    for (t, id) in all.iter().rev().take(10) {
        s.push_str(&format!("    {t:>7.2} s  {id}\n"));
    }
    s
}

pub fn summary(results: &[Value]) -> String {
    let mut s = format!("{} designs\n", results.len());
    s.push_str(&times(results));
    let few = |ids: &[&str]| ids.iter().take(4).copied().collect::<Vec<_>>().join(", ");
    let mut ends: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut whys: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut firsts: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut finals: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for r in results {
        let id = r["id"].as_str().unwrap_or("");
        let end = r["result"]
            .as_str()
            .or(r["outcome"].as_str())
            .unwrap_or("?")
            .to_string();
        if let Some(said) = r["said"].as_str() {
            whys.entry(format!("{end}: {}", normalised(said)))
                .or_default()
                .push(id);
        }
        ends.entry(end).or_default().push(id);
        for row in r["rows"].as_array().into_iter().flatten() {
            if row["outcome"] != "built" {
                let key = format!(
                    "{} {}: {}",
                    row["kind"].as_str().unwrap_or(""),
                    row["outcome"].as_str().unwrap_or(""),
                    normalised(row["said"].as_str().unwrap_or(""))
                );
                let v = whys.entry(key).or_default();
                if !v.contains(&id) {
                    v.push(id);
                }
            }
        }
        let kinds = |d: &Value| -> String {
            let mut k: Vec<&str> = d
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x[0].as_str())
                .collect();
            k.sort();
            k.join(" + ")
        };
        if r["first_bad"].is_object() {
            firsts
                .entry(kinds(&r["first_bad"]["diffs"]))
                .or_default()
                .push(id);
        }
        if r["final"].as_array().is_some_and(|a| !a.is_empty()) {
            finals.entry(kinds(&r["final"])).or_default().push(id);
        }
    }
    for (k, ids) in &ends {
        s += &format!("  {k}: {} ({})\n", ids.len(), few(ids));
    }
    let mut table = |title: &str, m: BTreeMap<String, Vec<&str>>| {
        if m.is_empty() {
            return;
        }
        s += &format!("\n{title}\n");
        let mut rows: Vec<_> = m.into_iter().collect();
        rows.sort_by_key(|(_, ids)| std::cmp::Reverse(ids.len()));
        for (k, ids) in rows.iter().take(40) {
            s += &format!("  {:>5}  {k} ({})\n", ids.len(), few(ids));
        }
    };
    table("Features not built as they are (designs):", whys);
    table(
        "The first extrude that differs from its saved body, by what differs:",
        firsts,
    );
    table(
        "The final parts against Fusion's recorded properties, by what differs:",
        finals,
    );
    // Fusion's sketch constraints, by type and what became of them.
    let mut constraints: BTreeMap<(String, String), (u64, Vec<&str>)> = BTreeMap::new();
    for r in results {
        let id = r["id"].as_str().unwrap_or("");
        for c in r["constraints"].as_array().into_iter().flatten() {
            let key = (
                c[0].as_str().unwrap_or("").to_string(),
                c[1].as_str().unwrap_or("").to_string(),
            );
            let e = constraints.entry(key).or_default();
            e.0 += c[2].as_u64().unwrap_or(0);
            e.1.push(id);
        }
    }
    if !constraints.is_empty() {
        s += "\nSketch constraints (constraints, designs):\n";
        for ((kind, came), (n, ids)) in &constraints {
            s += &format!("  {n:>7} {:>5}  {kind}: {came} ({})\n", ids.len(), few(ids));
        }
    }
    s
}

/// `replay <dir> […]`: the folder's designs replayed, the summary printed.
pub fn run(args: &[String]) -> ExitCode {
    let done = Run::parse(args, "target/fusion/replay.jsonl")
        .and_then(|(dir, run)| run.over(&dir, "replay-item"));
    match done {
        Ok(results) => {
            print!("{}", summary(&results));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("replay: {e}");
            ExitCode::from(2)
        }
    }
}
