# cadrs_fusion

Imports Fusion designs as cadrs documents with their design history (issue #449).

- `.f3d` / `.f3z` (`import`): cadmpeg reads the file into its CADIR document, whose typed
  features `cadrs_cadir` builds; `src/f3d.rs` reads the records cadmpeg leaves untyped
  (Fusion's parameter scopes: extrudes, combines, work planes, fillets, chamfers, shells,
  patterns, mirrors, revolves, lofts, body removal, mesh features) and makes the user
  parameters variables. A work axis is a construction line, which cadrs has no axis feature
  for. A rectangular pattern's computing is the cadrs pattern's *Open ends*
  (`cadrs_core::pattern::OpenEnds`): Optimized runs each copy of a cut on to the part's
  boundary, Identical leaves out the copies that would have to, Adjust copies the seed as it
  is. Components are placed by their occurrences, nested and rotated.
- The Fusion 360 Gallery's reconstruction JSON (`gallery::import`): sketches with their
  constraints and dimensions, and extrudes of every extent, start and operation. A dimension
  has the value its sketch measures, Fusion's to within the dataset's single precision, so
  that adding it moves nothing.
- `src/semantics.rs`: what a Fusion extrude's settings mean as a cadrs extrude, shared by
  both. Faces an extrude continues are merged, as Fusion merges them
  (`ExtrudeFeature::merge_faces`). A tapered two-sided extrude with both ends on one side is
  the farther side's body from the profile plane less the nearer side's.
- Kernel rules `KernelRules::Fusion` (`CADRS_RULES=fusion`): cadrs's, merging at Fusion's
  1e-5 mm.

The history is replayed through the command layer and compared with the body the file
saved, which is kept as an Import in a Part Studio of its own. What the file names by its own
topology and cadmpeg does not decode (a fillet's edges, a shell's openings, a thin extrude's
curves, a pattern's seed) is chosen against that saved body, and the report says so.

Not imported yet: sketch constraints and dimensions of a `.f3d` (cadmpeg does not type them),
Split, Sweep, Delete Face, joints (components are bodies in one Part Studio, not
an assembly).

## Commands

`cadrs-fusion import <files>` prints each file's report and the per-feature coverage table;
`cadir <file>` the CADIR document cadmpeg reads. For the gallery (which its licence keeps out
of this repository and CI): `sweep <dir>` imports every saved body, `replay <dir>` replays
every design and measures it after each extrude against the body saved there, `gallery
<design.json>` one design.

## Tests

`tests/gallery.rs`: designs written as the gallery's JSON. `tests/corpus.rs`: cadmpeg's
public Fusion files, found in `CADMPEG_CORPUS`, beside this checkout, or in cargo's checkout
of cadmpeg; it prints the coverage table (`-- --nocapture`) and fails when a file whose
history built its saved body no longer does.
