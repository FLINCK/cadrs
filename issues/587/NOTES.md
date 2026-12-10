# 587: creating a mate connector from a selection

The issue: with a face or two edges selected, Ctrl+M should make the mate connector from them;
and on a face like the one in its screenshot the connector does not find the face's middle. The
issue's file and screenshot could not be downloaded here, so the work follows its text.

## What was wrong

- **Part Studio, two edges selected**: `pattern::initial` filled the dialog's origin from the
  first selected entity and dropped the second. (A single face already worked.)
- **Assembly**: `connector_tool::open_new` cleared the selection and opened an empty dialog.
- **A face that is neither flat nor of revolution** (an elliptic or spline wall, a freeform
  patch): `mate::origin_frame` refused it ("A mate connector needs a flat face or a face of
  revolution"), and in an assembly `implicit_points` offered no point of its own for it.

## What changed

- `pattern::initial`: the selection's second entity is the **Between entity** and the origin
  type is *Between entities*.
- `connector_tool::open_new`: the dialog opens on the first selected entity's own point (a
  face's middle, an edge's midpoint or centre), between it and a second selected entity of the
  same instance; ✓ is ready at once.
- `Solid::face_near`, used by `mate::origin_frame` and by the assembly's `FaceCentroid` point:
  such a face takes a connector on the face where it is nearest its centroid, Z out of it.

## Tests

- `crates/cadrs_core/tests/pattern.rs`: `a_mate_connector_on_a_freeform_face`,
  `a_freeform_face_offers_an_implicit_connector` (an elliptic cylinder's wall).
- `scenarios/mate_connector_preselect.ron`, `mate_connector_preselect_assembly.ron`, with the
  probes `connector-x|y|z <feature>`, `local-connectors`, `local-connector-x|y|z <name>`.
- `fix/test-output.txt`: before and after.

## Left

- The connector still opens in its dialog for ✓, as the tool does without a selection; it is
  not made without the dialog.
- Whether the face in the issue's screenshot is of the freeform kind is not confirmed.
- No screenshots: this was done in a cloud session with no GPU.
