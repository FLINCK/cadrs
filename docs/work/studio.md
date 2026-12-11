# One studio work list

Checked against `8b5a9793` (2026-12-09). Part Studios and assemblies are one kind of tab (PR #543,
merged 2026-12-08): a studio holds features, instances and mates; the node graph is the model, the
list on the left its flat reading.

## Modelling

### ☐ Features that cut or drill a placed instance (#376)
A feature acts on the studio's own parts only.

- **Wanted:** a feature's scope names an instance; the cut is made in the instance's frame and
  kept as that instance's override of its source part.
- **Known:** #376 is open; its case is a hole drilled through two parts after they are welded.

### ☐ Hidden parts are still taken by the other automatic scopes (#662)
A new extrude's or revolve's Add leaves a hidden part alone (`merge_skip`); its Remove and
Intersect still cut one they overlap, and a sweep, loft, rib or pattern Add still joins one.

- **Known:** the rebuild can't read visibility (showing a part again would change the model), so
  the dialog records the hidden parts in the feature (`extrude::skip_unseen_parts`); the other
  features have no such field.
- **Open:** whether a Remove through a hidden part should cut it (Onshape's does). Default: it
  does.

### ☐ A derived mate connector is taken by fewer fields than the Part Studio's own (#647)
A mate connector a Derived feature brought in is not taken as a sketch's plane
(`sketch::plane_of_pick`) or a Tag form's origin, and the fields that take one (Transform,
pattern, mirror, hole, revolve axis, form locations) show it as "Mate connector", not by its name.

- **Wanted:** every field that takes a Mate connector feature takes a derived one, named as its
  row under the Derived feature is.
- **Known:** a derived connector's id is `derived::derived_entity(..)`, no feature of the element:
  `pattern::has_connector` finds it in `PartCache::derived`, `ConnectorRef::label` reads the
  features only. A Derived feature's Locations take one from a Derived feature above it, by name
  (`derived_ui::is_location`, scenario `derived_on_derived_connector`). The rebuild reads every
  connector from `state.connectors`, except a Tag form's origin (`sheetmetal_form.rs`).

### ☐ Sketch and construction planes as mate references (#434)
A mate dialog takes the three default planes only (`mate_dialog.rs`: `Pick::Plane(PlaneKind)` →
`connector_tool::plane_connector`, a connector on the Origin).

### ☐ A mixed studio's own parts are left out of Simulation bonds
`cadrs_app_simulation`'s `bonds_of` reads `sim::assembly_bonds` whenever the studio has an
assembly model, never `studio_bonds` of its own parts with it.

### ☐ A board edited in context reads a mixed studio as an assembly only
In a studio with parts and instances (`cadrs_app_eda/src/board_in_studio.rs`) (not verified).

### ☐ A command that changes what a mate reads solves the mates before it returns
`cadrs_core::command` calls `configuration::refresh_reading` inline (undo and redo too), which
runs `assembly::resolve_after_update`, so the command waits for the parts' rebuilds.

- **Wanted:** the solve in the background.

### ☐ A configured subassembly's property with no column is the studio's in every configuration
A part's is kept for that configuration alone: one rule for both (#490).

### ☐ What a studio builds is remembered by its element alone, for the whole process
`cadrs_core::assembly::structure::OWN_PARTS` is a static map by `ElementId`.

- **Known:** two documents open on the same element ask for each other's rebuilds; an export, a
  BOM or a drawing source made before a placed studio was first built has none of its own parts.

### ☐ A configured subassembly's property without a column is the studio's in every configuration
A part's is kept for that configuration alone (#490).

- **Wanted:** one rule for both.

## The list and the node view

### ◐ One list for parts and instances, with folders across both
The Parts list holds a studio's own parts and its placed parts in one tree (`711f09b3`), but a
part folder takes own parts only: `part_folders.rs` acts on `PartRow`, a placed part is a
`PlacedRow`. An instance's folders are the feature list's.

### ☐ An opened Studio node's nodes are not edited in place
The box is read-only (`node_view/studio_box.rs`); edits are made in the source studio's tab.

### ☐ The node graph has no branches to pick
The list follows the configuration shown.

- **Wanted:** switching branches in the graph changes the list.

### ☐ A wire whose name nothing defines is kept and does nothing
`node_view/studio_nodes.rs`: `connect` writes any `#name`, `wires` draws only names that a
Variable or an input defines.

- **Wanted:** refused, or shown as an error on the node.

### ☐ N, P and Delete on a feature work only while a mixed studio is worked as a Part Studio
`viewport.rs` (N, P) and `sketch.rs` (Delete) ask for `ActiveKind::PartStudio`; `plane_display.rs`
hides the default planes while it is worked as an assembly (`assembly::AssemblyMode`).

## Names, files and sessions

### ☐ New documents start with "Part Studio 1", not "CAD Studio 1"
`Document::with_part_studio` (the documents page) and `Document::new` (which adds "Assembly 1");
the menu's entry is Create CAD Studio, naming "CAD Studio N".

### ☐ "Suppressed" and "Configuration" in a column's name are English in every language
`cadrs_core/src/configuration.rs:844`.

### ☐ `list_faces` and `list_edges` name a part "Part 1" after it is renamed
`mcp.rs`'s `face_json` gives the build's `p.name`; a pick gives
`cadrs_core::parts::display_name`.

### ☐ A shared session has no version check
An earlier cadrs in the session drops the studio content it doesn't know; `cadrs_net::transfer`'s
`ALPN` is `cadrs/doc/2`, as before version 6 files (`store::STUDIO_VERSION`).

- **Known:** a file with the new content is written as version 6, which an earlier cadrs refuses
  to open.

### ☐ A picked Plane feature is placed with the suppressed features built
`cadrs_core::parts::plane_feature_ref` rebuilds the list it is handed, and four dialogs hand it
`Element::features()`, suppressed and rolled-back features included.

- **Wanted:** the plane's frame as the view's rebuild made it (`PartCache::planes`, or
  `Element::active_part_features`).
- **Done when:** a test like `a_face_made_after_a_suppressed_feature_gives_a_sketch_plane` for a
  Plane feature on a face, picked as a mirror plane.
- **Known:** the callers are `pattern::plane_of` (directions, mirror planes), `advanced::plane_of`
  (Plane entities, Split tools, sweep directions), `frame_ui`'s trim planes and
  `sheetmetal_features_ui::target_of`. It only shows for a plane made from parts (a face, an edge,
  a point) below a suppressed feature that changes them. `pattern`'s `mate::frame` call takes the
  raw list too, unchecked. `Element::part_features` itself leaves suppressed features out since
  the sketch-on-face fix, and the sketch, extrude, image and MCP `add_sketch` plane lookups build
  `active_part_features`.
- **Open:** a pick whose plane lookup fails is dropped without a word (`sketch::pick_plane`).
