//! Whether a committed fixture is what its sample builds today.

use cadrs_core::Document;

/// How far two floats of a fixture may be apart: of 1, or of the larger where that is more.
const TOLERANCE: f64 = 1e-9;

/// Panics with `what` unless `stored` is `built`, floats to [`TOLERANCE`]: solved poses and
/// kernel-derived frames change in their last bits with the build and with the kernel.
#[track_caller]
pub fn assert_current(stored: &Document, built: &Document, what: &str) {
    if stored == built {
        return;
    }
    if let Some(at) = first_difference(&format!("{stored:?}"), &format!("{built:?}")) {
        panic!("{what}: {at}");
    }
}

/// Where `stored` and `built` first differ by more than a float's [`TOLERANCE`], with what
/// each has there; None when they don't.
pub fn first_difference(stored: &str, built: &str) -> Option<String> {
    let (a, b) = (words(stored), words(built));
    let k = (0..a.len().max(b.len())).find(|&k| match (a.get(k), b.get(k)) {
        (Some(x), Some(y)) => x != y && !close(x, y),
        _ => true,
    })?;
    let shown = |w: &[&str]| w[k.saturating_sub(12)..(k + 1).min(w.len())].concat();
    Some(format!(
        "stored `{}`, built `{}`",
        shown(&a).trim(),
        shown(&b).trim()
    ))
}

/// Whether both are float literals (with a point or an exponent: an id or a hash is neither)
/// within [`TOLERANCE`].
fn close(x: &str, y: &str) -> bool {
    let float = |w: &str| {
        if w.contains(['.', 'e', 'E']) {
            w.parse::<f64>().ok()
        } else {
            None
        }
    };
    match (float(x), float(y)) {
        (Some(x), Some(y)) => (x - y).abs() <= TOLERANCE * x.abs().max(y.abs()).max(1.0),
        _ => false,
    }
}

/// `text` as its runs of what a number or a name is written with, and each other character.
fn words(text: &str) -> Vec<&str> {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '-');
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if !part(c) {
            if start < i {
                out.push(&text[start..i]);
            }
            out.push(&text[i..i + c.len_utf8()]);
            start = i + c.len_utf8();
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

#[test]
fn floats_differ_by_more_than_the_tolerance_or_not_at_all() {
    let same = |a, b| first_difference(a, b).is_none();
    assert!(same(
        "origin: [7.315301745404126e-15, -38.099999999999994, 282.1459459459459]",
        "origin: [6.502490440359223e-15, -38.1, 282.145945945946]"
    ));
    assert!(same("z: -0.0", "z: -7.105427357601002e-15"));
    assert!(same("x: 1e-15", "x: 0.0"));
    assert!(!same("depth: 25.4", "depth: 25.400001"));
    assert!(!same("x: 1e6", "x: 1000000.01"));
    // Whole numbers, ids and hashes are compared as written.
    assert!(!same(
        "region: 11279143951857319432",
        "region: 11279143951857319433"
    ));
    assert!(!same("index: 1", "index: 2"));
    assert!(!same("Id(3b070000-0000-1e10)", "Id(3b070000-0000-1e11)"));
    assert!(!same("a: 1.0", "a: 1.0, b: 2.0"));
    let at = first_difference("flip: true, x: 1.5", "flip: true, x: 2.5").unwrap();
    assert!(at.contains("x: 1.5") && at.contains("x: 2.5"), "{at}");
}
