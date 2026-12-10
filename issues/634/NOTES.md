# Issue 634: a curve feature can't be picked in the view, hidden, or built on

## What happened
A Helix (or a package's edges from Publish Geometry) is drawn in the 3D view, but a click on it
selected the face under it. So it could not be chosen in the view for a sweep's path or a
plane, and neither its menu nor H would hide it.

## Why
- `pick_scene_selected` (`crates/cadrs_app/src/parts.rs`) picked sketch curves, edges, faces,
  regions and planes, never the curves of `PartCache::curves`. The list's row was the only way
  to pick one (the sweep's Path took `Pick::Feature` from there already).
- The view drew a curve unless `sketch_visibility` said hidden, but nothing set that for a
  curve feature: the row's menu offered Hide / Show to sketches, Planes and Forms only, and H
  took a curve feature's row for a part feature's (its parts: none).
- A Plane's entities had no curve feature among them (`PlaneEntity`).

## The fix
- `PartCache::shown_curves` (kept by `plane_display::sync_shown_curves`): the curves the view
  draws. `PickFilter::curve_features` and `pick_curve_feature`: one within 6 px of the pointer
  is picked as `Pick::Feature`, before the edges and faces it lies on. On in modeling, in the
  sweep's Path and in the Plane's entities.
- Hide / Show in a curve feature's menu, and H on it selected: `SetSketchVisibility`, as a
  Plane's (the existing "Hide" / "Show" text). A hidden curve is not picked.
- `PlaneEntity::Curve(FeatureId)`: a plane on a curve feature (Curve point: at its start, or at
  the point nearest a picked point, square to it there). The plane is the curve's child.

## Left as it was
- No "Curves" group in the parts list: a curve feature is listed as its feature, a Derived
  feature's curves under its row. A group of their own is a new feature.
- A curve a Derived feature brought in is picked and highlighted in the view, but the sweep's
  Path and the Plane take only this tab's own curve features (their fields name a feature of
  this list). Its eye under the Derived row hides it, as before.
- A hidden curve feature's row is not greyed out as a hidden Plane's is.
- The curve pattern's and the frame's path fields still take a curve feature from the list
  only.

## Tests
- `scenarios/curve_feature_pick.ron`: a helix on a cylinder clicked in the view is selected; H
  hides and shows it; hidden, it is not picked; picked in the view for a sweep's path, the coil
  builds. Failing before (`fix/test-output.txt`), passing after.
- `parts::tests::a_shown_curve_feature_is_picked_in_the_view` (`cadrs_app`).
- `surfacing::a_plane_stands_on_a_helix` (`cadrs_core`).
