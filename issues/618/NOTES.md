# #618 Fillet stays green after its edge's name is gone, then breaks when a dimension moves the edge

## The problem

Picking an extrude's sketch regions again gives them new keys (`RegionRef::key()` hashes the
region's boundary curves), so every face the extrude sweeps gets a new `region` in its name.
A fillet on an edge of such a face kept the old name, found the edge only by where it was
(the geometric fallback of `naming::resolve`), and failed with "The selected edges no longer
exist" as soon as a dimension moved the edge.

1. What problem did they have? A reference that had silently lost its name and broke later,
   far from its cause.
2. Does solving it fit cadrs? Yes: references that follow the geometry are what a parametric
   model is for.
3. The best way: of the three things the issue offers, the third. A side face is still the
   side of the same sketch curve of the same region, so the reference keeps resolving by name.

## What was done

A region drawn across by one more curve, or with one curve taken off its boundary, is the
same region to the person who picks it again. So a region now also says what its key would be
with one boundary curve fewer, or with one more of its sketch's curves
(`RegionRef::other_keys`). The sweep keeps them (`ProfileGroup::other_keys`, `OpGeom`), the
part's solid lists them (`Solid::region_keys`), and `Solid::canonical_face` (which every
`resolve_face`, `resolve_edge` and vertex lookup goes through first) reads a side or cap
named with a key that no face of the solid has any more as the same side or cap under the
region's key now. The name then resolves exactly: no fallback, nothing to move away from.

Not read that way, on purpose:
- a key that some face of the solid still has (that region is still swept: its face is gone,
  not renamed);
- a key that two regions with this face could have had (no guessing);
- a region more than one curve away, or whose sketch is too big to try (`OTHER_KEYS`): those
  fall back to the position as before.

A first attempt matched any side of the same sketch curve of the same operation once the
name's region was gone from the body. `naming::lost_references_and_the_geometric_fallback`
showed why that is wrong: a region *removed* from an extrude leaves its neighbour's wall on
the same curve, and a reference to the removed region's edge jumped to it. That test is
right, and is unchanged.

## Tests

- `crates/cadrs_core/tests/applied.rs`:
  - `a_fillet_follows_its_edge_after_the_extrudes_regions_are_picked_again`: the issue's
    steps, with a second fillet on an edge between a side and a cap of the region (output
    before and after in `fix/test-output.txt`);
  - `a_regions_other_keys_are_its_keys_a_curve_fewer_or_more`.

## Left out

- Rewriting the stored reference to the name it resolved to (the issue's first suggestion):
  the reference now resolves by name on every rebuild, so nothing needs writing back.
- A warning for a reference found by position only (the second suggestion): new text on the
  feature list in twelve languages, a change to what is seen, so not part of a bugfix.
- A curve *deleted* from the sketch and the region picked again: the old key can't be worked
  out without the deleted curve's id, so such a reference still falls back to its position.
- A vertex is named by the three smallest names of the faces around it; with a new key
  another three can be the smallest, and a reference to such a vertex still falls back to its
  position.
