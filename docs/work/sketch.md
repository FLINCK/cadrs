# Sketch work list

Checked against `8b5a9793` (2026-12-09). "Journey N" is `docs/user-journeys.md`'s.

### ☐ Hide does not hide a sketch made after a Plane feature (headless)
A scenario makes Plane 1 in its dialog, then a sketch (drawn, or `Custom("sketch …")`), then
picks the sketch's Hide: `ExpectValue("sketches-shown", …)` still counts it.

- **Wanted:** the sketch is hidden in the view, as one made before the Plane is.
- **Done when:** `all_planes_and_sketches_visibility` passes with its sketches made after its
  planes.
- **Known:** the document has it hidden (`Element::sketch_visibility` is `Some(false)`) and
  `PartCache::visibility` follows, but `PartCache::hidden_sketches` stays empty, with no rebuild
  pending (2026-12-10, on `25b59ab` with #216's change). Not looked at in a windowed run.

### ◐ A guided first sketch, and hints offered unasked
The Profile inspector lists loose ends and the Constraint manager marks errors
(`sketch_diagnostics.rs`), both behind the sketch dialog's diagnostics icon; nothing guides a
first sketch or says unasked that a shape doesn't close or a dimension over-constrains.

- **Done when:** someone who has never used CAD has a dimensioned file in under ten minutes
  without reading documentation (journey 1).

### ◐ A sketch as SVG, and printed at 1:1
A sketch's menu exports DXF and DWG (`viewport-export-sketch`, `export_dialog::Fmt::FLAT`); there
is no SVG and no printing.
