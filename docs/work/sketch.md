# Sketch work list

Checked against `8b5a9793` (2026-12-09). "Journey N" is `docs/user-journeys.md`'s.

### ◐ A guided first sketch, and hints offered unasked
The Profile inspector lists loose ends and the Constraint manager marks errors
(`sketch_diagnostics.rs`), both behind the sketch dialog's diagnostics icon; nothing guides a
first sketch or says unasked that a shape doesn't close or a dimension over-constrains.

- **Done when:** someone who has never used CAD has a dimensioned file in under ten minutes
  without reading documentation (journey 1).

### ◐ A sketch as SVG, and printed at 1:1
A sketch's menu exports DXF and DWG (`viewport-export-sketch`, `export_dialog::Fmt::FLAT`); there
is no SVG and no printing.
