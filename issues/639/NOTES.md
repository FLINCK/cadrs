# Issue 639: a section view's pick lands on what was cut away

## What happened
With a section view on, clicking what shows through the cut (an inner wall, a part behind the
one cut away) selected the face that is no longer drawn.

## Why
`sectioned_hit` (`crates/cadrs_app/src/parts.rs`) asks a part twice: from the camera, and again
from where the pick ray leaves the removed part. `Solid::pick_where` takes its ray as a whole
line (hits behind the origin count, at a negative distance), so the second cast from the exit
point found the removed face again, in front of everything behind the cut.

A sketch on the removed side of a section is not drawn (`sketch_draw`), but `pick_region` still
picked its regions.

## The fix
- `Solid::pick_where_from` and `SolidRef::pick_where_from` (`cadrs_core`): a pick no nearer
  than a distance along the line. `pick_where` is the same with no bound.
- `sectioned_hit` casts once more from the camera, no nearer than the exit point.
- `pick_region` skips the sketches a section view does not draw (`section_view::plane_removed`).

Edges and vertices are picked where `visible` says they show, which asks `pick_opaque_face`:
they follow.

## Test
`parts::tests::a_section_view_picks_what_shows_through_the_cut` (`cargo test -r -p cadrs_app
--lib a_section_view_picks`): two cylinders one above the other, a section that removes the
upper one; the lower one's top is picked, a cap stops the pick, a part left whole is picked as
before, a sketch above the cut has no region to pick. `fix/test-output.txt` has it failing
before and passing after.

## Left out
- Sketch points and curves of a sketch that is not drawn are still picked where a field asks
  for them (`pick_sketch_point`, `pick_sketch_curve`): they have no plane to test in the cache.
- No scenario: the unit test covers the pick; no screenshots, as the cloud session has no GPU.
- The issue's screenshots could not be downloaded here, so the report was read from its text.
