//! The kernel's literal `1e-N` tolerances only go down (issue #597): each source file may hold
//! at most the count `tolerance_literals.txt` gives it, and a file that holds fewer lowers its
//! count there. `CADRS_BLESS=1` rewrites the list from the sources.
//!
//! A new tolerance reads `native::tol` (`CONFUSION`, `point()`, `REL`, `ANGULAR`, …) or a named
//! multiple of one; a literal that is no tolerance (a solver's step, an iteration's bound) is a
//! named constant saying what it bounds.

use std::collections::BTreeMap;
use std::path::Path;

const BUDGET: &str = "tests/tolerance_literals.txt";

/// Literals like `1e-9`, `2.5e-7`, `1E-12` in `line` outside a `//` comment.
fn literals(line: &str) -> usize {
    let code = line.split("//").next().unwrap_or("");
    let b = code.as_bytes();
    let mut n = 0;
    let mut i = 0;
    while i < b.len() {
        let starts = b[i].is_ascii_digit()
            && (i == 0
                || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'.'));
        if !starts {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.' || b[j] == b'_') {
            j += 1;
        }
        if j + 1 < b.len()
            && (b[j] == b'e' || b[j] == b'E')
            && b[j + 1] == b'-'
            && b.get(j + 2).is_some_and(u8::is_ascii_digit)
        {
            n += 1;
            j += 2;
        }
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
            j += 1;
        }
        i = j;
    }
    n
}

fn scan(dir: &Path, root: &Path, out: &mut BTreeMap<String, usize>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            scan(&p, root, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            let n: usize = std::fs::read_to_string(&p)
                .unwrap()
                .lines()
                .map(literals)
                .sum();
            if n > 0 {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, n);
            }
        }
    }
}

fn render(counts: &BTreeMap<String, usize>) -> String {
    let total: usize = counts.values().sum();
    let mut s = format!(
        "# Literal 1e-N per source file of cadrs_kernel (tests/tolerance_literals.rs); {total} in all.\n"
    );
    for (f, n) in counts {
        s.push_str(&format!("{n} {f}\n"));
    }
    s
}

#[test]
fn literal_tolerances_only_go_down() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut now = BTreeMap::new();
    scan(&root.join("src"), root, &mut now);
    let budget_path = root.join(BUDGET);
    if std::env::var_os("CADRS_BLESS").is_some() {
        std::fs::write(&budget_path, render(&now)).unwrap();
        return;
    }
    let budget: BTreeMap<String, usize> = std::fs::read_to_string(&budget_path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let (n, f) = l.split_once(' ').unwrap();
            (f.to_string(), n.parse().unwrap())
        })
        .collect();
    let mut over = Vec::new();
    let mut under = Vec::new();
    let files: std::collections::BTreeSet<_> = now.keys().chain(budget.keys()).collect();
    for f in files {
        let (n, b) = (
            now.get(f).copied().unwrap_or(0),
            budget.get(f).copied().unwrap_or(0),
        );
        if n > b {
            over.push(format!("{f}: {n} (at most {b})"));
        } else if n < b {
            under.push(format!("{f}: {n} (listed {b})"));
        }
    }
    assert!(
        over.is_empty(),
        "new literal 1e-N tolerances; use native::tol or a named constant:\n{}",
        over.join("\n")
    );
    assert!(
        under.is_empty(),
        "fewer literal 1e-N tolerances than listed: lower {BUDGET} (CADRS_BLESS=1 rewrites it):\n{}",
        under.join("\n")
    );
}

#[test]
fn counts_literals() {
    assert_eq!(literals("let a = 1e-9 + 2.5e-7 * x1e-3;"), 2);
    assert_eq!(literals("x < 1E-12 // not 1e-6"), 1);
    assert_eq!(literals("let e = 1e6; let v = v2e-1;"), 0);
}
