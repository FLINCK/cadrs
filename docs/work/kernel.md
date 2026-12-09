# Kernel work list

Measured at `68228ad7` (2026-12-09) unless an entry says otherwise. "Histories" are the 400
random feature histories of `procedural_measures::histories_of_features_keep_what_any_solid_keeps`
(`--ignored`, seeds 20261208, 101 and 303).

## Reported issues

- ☐ #629: a round running over two faces that join smoothly (a root round that ends below the
  top) is refused. `issue_reports::a_round_over_a_root_and_the_lower_face_measures_as_onshapes`
  and `a_round_wider_than_a_side_bounded_by_a_root_and_the_lower_face` (both ignored).
- ☐ #629: overflow is built only for a round filling a straight edge between flat faces; a convex
  edge (a rim narrower than its round), curved edges and chains are still refused.
- ◐ #629: with the r30 root the result is good to 4e-6 mm³, not exact: the cut between the two
  cylinders is a fitted curve. `issue_reports::a_round_wider_than_the_face_beside_its_edge_runs_onto_the_next`.
- ☐ #629: Allow edge overflow off is tested on the plain shape only.
- ☐ #628: sides that lean with a middle face not parallel to their line (the exact blend is a
  cone) and faces that are not flat are refused.
- ☐ #628, #629: nothing is pushed; the issues are not answered.

## Results that are valid but not exact

- ☐ Histories whose result fails an identity: seed 20261208 cases 93, 155; seed 101 cases 179,
  222, 246, 315; seed 303 cases 63, 180, 260, 264, 323 (at `a650f099`).
- ☐ 35 features over the three seeds return a body over ten times looser than their input: shell
  14, round 10, grow 9, chamfer 2 (at `a650f099`).
- ☐ A fill's tool is kept inside the material by rays at five points of its edge
  (`blend::room_behind`); a wall thinner between those points is not seen.
- ☐ A strip narrower than the point tolerance is dropped (a round 6e-4 higher than its riser:
  2e-9 of the volume); `a_round_higher_than_the_riser_it_rolls_on_is_cut_by_the_tread` skips it.
- ☐ A wedge cut by a drilled hole is 3e-9 off; three-solid booleans, seed 8 cases 279 and 293,
  are refused.

## Refusals

- ☐ Histories failing: 117, 117 and 126 of 400 (at `a650f099`), nearly all refused steps.
- ☐ By kind on seed 20261208: a round too large for the face beside its edge (16 left after #629),
  a shell whose walls would intersect (12), a shell thicker than a round (7), moved faces that no
  longer meet at a corner, tubes round tightly curved rims, a concave face that should vanish
  under growth, 12 rounds and chamfers not traced (case 174 needs a rolling ball's strip on a
  spine that is no ellipse).

## Speed

- ☐ The fast suite runs 2.72e12 instructions against 2.638e12 at `cfe671f8` (+3.2%):
  `nurbs::Band::solve` doubled (interpolation in blends); where from is not found.
- ☐ Slow histories, seed 20261208: case 359 20 s (a refused chamfer's tool booleans), 166 15 s
  (a grow with 73 broken booleans, 61 never mended), 262 9 s, 1 8 s; most take 0.1–0.5 s.
- ☐ The boolean's retries mend few of the booleans that break: of 931 over the three seeds, 800
  are mended by no rung, and "wide merge 1" by none at all (at `cfe671f8`).
- ☐ Shell and grow run one boolean per face.

## Exactness the user can see

- ☐ Nothing in the app calls `Kernel::max_tolerance`; a face's fit error is not reported.

## Rolling ball's surface (rated 8.1 at `ee6876a7`)

- ☐ Exact only between a plane and a cylinder along an ellipse; other contacts (cone, sphere,
  torus, a second cylinder) and spines (circle, B-spline) are fitted.
- ☐ The spline it falls back to does not report the tolerance it reached; `section_through` has
  no sign of not converging.
- ☐ A strip read from STEP is not recognised as one; the partial fallback has no test on a real
  body; the cache keeps eight, first in first out; the writer has `unreachable!` arms.

## Tests and measures

- ☐ The histories have no full round, no base that is a union, a sweep or a revolve.
- ☐ No list of the kernel's operations that no generator runs.
- ☐ The slow set (`--ignored` without the histories): 12 of 25 fail (at `cfe671f8`).
- ☐ Not rerun on this kernel: brep-bench (592 of 612 on 2026-12-08), the Fusion replay (8267 of
  8625 on 2026-12-08), the independent ratings (kernel 6.3, rolling ball 8.1 at `ee6876a7`).

## Structure (from the review at `ee6876a7`)

- ☐ `boolean::run` is 3,078 lines and `fillet::trim` nearly as long.
- ☐ A refusal does not always say where; boolean early returns, sweeps and surfacing operations
  are not held to the full check that features are.
- ☐ 1,084 tolerance literals remain in the kernel's source by the review's count.

## Housekeeping

- ☐ `claude/rolling-ball-surface` is local only. In `~/work/brep-bench` two new cadrs cases and a
  `Cargo.toml` path are uncommitted.
