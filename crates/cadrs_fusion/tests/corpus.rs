//! cadmpeg's public Fusion files imported with their history: none may fail to read, and no
//! file whose history built its saved body may stop doing so. Its `corpus/` is looked for in
//! `CADMPEG_CORPUS`, beside this checkout, then in cargo's checkout of the cadmpeg this builds with (as in
//! CI); the test is skipped when it is in none.

use std::path::PathBuf;

fn corpus() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CADMPEG_CORPUS") {
        return Some(PathBuf::from(p));
    }
    let beside = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../cadmpeg/corpus");
    if beside.is_dir() {
        return Some(beside);
    }
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cargo")))?;
    // (the checkout of the revision Cargo.lock names)
    let lock =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock"))
            .ok()?;
    let rev = lock
        .lines()
        .find(|l| l.starts_with("source = \"git+") && l.contains("/cadmpeg?"))?
        .rsplit('#')
        .next()?
        .get(..7)?
        .to_string();
    let dirs = |d: PathBuf| std::fs::read_dir(d).into_iter().flatten().flatten();
    dirs(home.join("git/checkouts"))
        .filter(|d| d.file_name().to_string_lossy().starts_with("cadmpeg-"))
        .map(|d| d.path().join(&rev).join("corpus"))
        .find(|p| p.is_dir())
}

/// The files whose history does not build the saved body yet.
const NOT_YET: [&str; 46] = [
    // (shell openings, splits, a sweep and a face deletion)
    "1WireRGBWController.f3d",
    // (an extrude that starts off its sketch's plane, or from a face)
    "extrude_from_face_bottom_minus5.f3d",
    "extrude_from_face_top_minus5.f3d",
    "extrude_offset_start_minus5.f3d",
    "extrude_offset_start_plus5.f3d",
    "extrude_offset_start_plus5_reversed.f3d",
    "extrude_sign_bottom_neg.f3d",
    "extrude_sign_bottom_pos_reversed.f3d",
    "extrude_sign_top_neg_reversed.f3d",
    "extrude_sign_top_pos.f3d",
    // (a join that takes in a new body; a mirror's plane)
    "join_absorbs_new_body_control.f3d",
    "join_absorbs_new_body_mirror.f3d",
    // (thin extrudes)
    "thin_extrude_center.f3d",
    "thin_extrude_inside.f3d",
    "thin_extrude_open_arc_side1.f3d",
    "thin_extrude_open_arc_side2.f3d",
    "thin_extrude_open_chord_crossing_mirrored_side1.f3d",
    "thin_extrude_open_chord_crossing_side1.f3d",
    "thin_extrude_open_chord_crossing_z_side1.f3d",
    "thin_extrude_open_face_side1.f3d",
    "thin_extrude_open_face_side2.f3d",
    "thin_extrude_open_far_end_side1.f3d",
    "thin_extrude_open_line_reversed_side1.f3d",
    "thin_extrude_open_line_side1.f3d",
    "thin_extrude_open_opposed_side1.f3d",
    "thin_extrude_open_s_far_end_side1.f3d",
    "thin_extrude_open_side1.f3d",
    "thin_extrude_open_side2.f3d",
    "thin_extrude_open_u_far_end_side1.f3d",
    "thin_extrude_open_xz_far_end_side1.f3d",
    "thin_extrude_open_xz_side1.f3d",
    "thin_extrude_open_xz_side2.f3d",
    "thin_extrude_outside.f3d",
    "thin_extrude_square_cw_side1.f3d",
    "thin_extrude_square_cw_side2.f3d",
    "thin_extrude_square_hole_ccw_side1.f3d",
    "thin_extrude_square_hole_ccw_side2.f3d",
    "thin_extrude_symmetric.f3d",
    "thin_extrude_to_object.f3d",
    "thin_extrude_to_object_two_sided.f3d",
    "thin_extrude_two_sided.f3d",
    // (primitives, joints, holes, threads, stored shapes among other features)
    "component_insert_moved_by_joint.f3z",
    "cylinder_primitive_prefixed_489.f3d",
    "hidden_part_in_linked_design.f3z",
    "joint_record_freedom_lanes.f3d",
    "occurrence_carriers_gating_attributes.f3z",
];

#[test]
fn fusion_files_import_with_their_history() {
    let Some(root) = corpus() else {
        eprintln!("no cadmpeg corpus: skipped");
        return;
    };
    let mut files: Vec<PathBuf> = [root.clone(), root.join("f3d")]
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("f3d") || e.eq_ignore_ascii_case("f3z"))
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no Fusion files in {}", root.display());
    let (mut reports, mut failed) = (Vec::new(), Vec::new());
    for p in &files {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(p).unwrap();
        match cadrs_fusion::import(&name, &bytes) {
            Ok(i) => {
                let expected = !NOT_YET.contains(&name.as_str());
                if i.report.matches() != expected {
                    failed.push(format!(
                        "{name}: the history {} the saved body\n{}",
                        if expected {
                            "no longer builds"
                        } else {
                            "now builds"
                        },
                        i.report.text()
                    ));
                }
                // Its user parameters are variables, their expressions as Fusion has them.
                if name == "1WireRGBWController.f3d" {
                    let made = i
                        .report
                        .count(|o| matches!(o, cadrs_fusion::Outcome::Built));
                    let params = i
                        .report
                        .rows
                        .iter()
                        .filter(|r| r.kind == "User parameter")
                        .inspect(|r| {
                            assert!(
                                matches!(r.outcome, cadrs_fusion::Outcome::Built),
                                "{}: {:?}",
                                r.name,
                                r.outcome
                            )
                        })
                        .count();
                    assert_eq!(params, 26, "{made} rows built");
                }
                reports.push(i.report);
            }
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    // The coverage table, as CI's log shows it.
    println!("{}", cadrs_fusion::coverage(&reports));
    let builds = reports.iter().filter(|r| r.matches()).count();
    println!(
        "{builds} of {} files: the history builds the part",
        files.len()
    );
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
