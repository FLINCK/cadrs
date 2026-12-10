# Fillets and chamfers

How fillets (and, where they share code, chamfers) are built in `cadrs_kernel` as it stands on
branch `part3d`. Written from the source; line numbers are those of the checkout it was written
from and drift. A statement marked *(guess)* is not shown by the code.

Files, all under `crates/cadrs_kernel/`:

| File | What is in it |
|---|---|
| `src/native/fillet.rs` | The local fillet: strips, balls, welds, ends, corners, trimming (18k lines). `src/native/fillet/fan.rs` and `seam.rs` hold two helpers |
| `src/native/fillet_geom.rs` | The rolling ball's maths: `Ball`, `Contact`, `Spine`, `Strip`, exact and B-spline fillet surfaces |
| `src/native/blend.rs` | The entry (`fillet`, `chamfer`), edge filtering, the decision to fall back, the tool-and-boolean blend |
| `src/native/blend_chain.rs` | The tool body along a tangent chain (`chain_tool`) |
| `src/native/blend_corner.rs`, `blend_setback.rs`, `blend_setback_g2.rs` | Smooth and set-back corners (other entry points) |
| `src/native/rim_blend.rs`, `fillet_prism.rs`, `convex_chamfer.rs` | Closed forms that skip the general machinery |
| `src/native/kernel.rs` | The `Kernel` trait methods (`fillet_with`, `chamfer_with`, `tangent_chain`), scaling, dumps |
| `src/lib.rs`, `src/types.rs` | `tangent_chain_of`, `TANGENT_ANGLE`, `FilletSpec`, `ChamferOpts`, `KernelError` |

## 1. Entry points and options

What our Rust layer calls (`RustKernel/src/cad.rs`, over `RustKernel/src/ops.rs`):

- `cad::fillet` calls `Kernel::fillet_with(body, edges, &FilletSpec::radius(r))`. The kernel
  propagates along tangent chains itself.
- `cad::chamfer` gathers each picked edge's `tangent_chain` itself, picks first, then calls
  `Kernel::chamfer_with(body, chained, &ChamferOpts)`. The chamfer methods take only the edges
  they are given and do not propagate. The picks come first because the kernel keeps the sides
  of the distances along a chain as its first edge has them.
- `ops::picked` maps the result's `FaceOrigin::Edge` edge numbers back to the numbers callers
  see (seams left out).

`FilletSpec` (`types.rs:1391`):

| Field | Meaning |
|---|---|
| `size` | `Radius(r)`, `Width(w)` (distance between the contacts) or `Setback(d)` (contact distance along the faces) |
| `profile` | `Circular` (default), `Conic`, `Curvature`, `CurvatureShoulder`, `Thumbweight`, `Asymmetric`, G2 |
| `allow_overflow` | Off: a fillet that runs onto a face other than the faces at its edge or around the edge's end vertices is refused (`check_overflow`, `blend.rs:3662`) |
| `propagate` | On (default): picked edges' tangent chains are filleted too. Off: only the picked edges, each stopping square where it runs on smoothly into an unpicked edge |

`FilletSpec::radius(r)` is circular, overflow allowed, propagating. `FilletSpec::radius` is what
our layer uses, so the app only reaches the circular, constant-radius, overflow-allowed path.

Other entry points that reach the same local code:

| Method | Path |
|---|---|
| `Kernel::fillet` | `blend::fillet`, then `without_slivers` (only under Parasolid/Onshape rules). `fillet_with` does not call `without_slivers` |
| `fillet_with` | `blend::fillet` (`kernel.rs:2496`) |
| `fillet_variable`, `fillet_variable_smooth` | `blend::fillet_variable` (`blend.rs:5138`): `law_fits`, then `fillet_laws_local`, then `fillet_variable_tool` for straight edges between flat faces |
| `fillet_partial`, `fillet_smooth`, `fillet_setback`, `fillet_faces`, `full_round` | Their own modules; not covered here |
| `chamfer`, `chamfer_with` | `blend::chamfer` (section 7) |

Every public method runs inside `at_working_size` (`kernel.rs:792`). Models smaller than
`boolean::SMALL_MODEL` (0.25 mm diagonal) are scaled up to `WORKING_SIZE` (64) and the result
scaled back. Sizes in the spec are scaled with them (`fillet_scaled`).

## 2. Which edges are filled

```mermaid
flowchart TD
    A["picked edges"] --> B["real_edges: drop degenerate edges and seams<br/>blend.rs:1354"]
    B --> C{"propagate?"}
    C -- yes --> D["NativeKernel::tangent_chain per picked edge<br/>kernel.rs:3612"]
    C -- no --> E["picked edges only"]
    D --> F["all: picks plus chains, no duplicates"]
    E --> F
    F --> G["sharp_edges: drop smooth edges<br/>blend.rs:1337"]
    G --> H{"any left?"}
    H -- no --> I["Err TangentFaces: nothing to blend"]
    H -- yes --> J["sharp"]
```

- `real_edges` drops degenerate edges (a pole's or an apex's) and seams (one face's own edge on
  both sides). If nothing is left it is `InvalidParameter`.
- `sharp_edges` drops edges whose faces join smoothly: `smooth_within(b, e, tol::ANGULAR_POINT)`
  (`blend.rs:1299`) samples the two faces' outward normals at nine places along the edge and
  needs `n1·n2 > 0` and `|n1×n2| < sin(angle)` at all of them. If every picked edge is smooth,
  `KernelError::TangentFaces` ("the faces at the edge are tangent: nothing to blend").
- The local fillet is given `sharp`. The blend tool is given `all` (`fillet_together`,
  `blend.rs:3400`).

### Tangent chains

`tangent_chain_of` (`lib.rs:1959`) is a graph walk. `TANGENT_ANGLE` is 0.1 degrees
(`lib.rs:2012`).

```mermaid
flowchart TD
    S["start: the picked edge"] --> P["pop an edge cur"]
    P --> V["for each vertex of cur"]
    V --> O["for each other edge at that vertex"]
    O --> Q1{"already in chain?"}
    Q1 -- yes --> O
    Q1 -- no --> Q2{"o.smooth, or both sides the same face?"}
    Q2 -- yes --> O
    Q2 -- no --> Q3{"tangents parallel within 0.1 degrees?<br/>abs of dot at least cos TANGENT_ANGLE"}
    Q3 -- no --> O
    Q3 -- yes --> Q4{"joins cur other?<br/>NativeKernel rule"}
    Q4 -- no --> O
    Q4 -- yes --> ADD["add o to the chain and to the todo list"]
    ADD --> P
```

The rule `joins(a, b)` the native kernel passes (`kernel.rs:3624`):

- Convexity rule: if both `edge_convex(a)` and `edge_convex(b)` are known they must be equal.
  A fill for a concave edge does not run on round a convex one. `edge_convex` (`blend.rs:1266`)
  is `None` for degenerate edges and for tangent faces that are not a knife edge; an unknown
  convexity joins.
- Smooth-edge rule: `!smooth_within(b, b_edge, TANGENT_ANGLE)`. Asked only of edges reached, not
  of the pick. A chain from a sharp edge runs on along sharp edges only
  (`blend_regressions::tangent_chains_skip_smooth_edges`).
- The tangent test uses `abs(dot)`, so edges meeting end to end or end to start both count.
- The chain is returned in edge id order.
- The default trait implementation has no `joins` rule (always true). The native kernel's is
  the one above.

An edge's `smooth` flag in `EdgeInfo` is computed only for the non-`Light` detail level, which is
why the native `tangent_chain` asks `smooth_within` directly.

A kink bigger than 0.1 degrees ends a chain. See the test comment at
`tests/blend_regressions.rs:272` (a chain ends "where the rim runs on, past a 7 degree kink").

## 3. Overall decision: local fillet or blend tool

`fillet_together` (`blend.rs:3400`) in order:

```mermaid
flowchart TD
    A["fillet_together"] --> B["size must be positive"]
    B --> C["real_edges, then all = picks plus chains"]
    C --> D{"profile not Circular?"}
    D -- yes --> D1["only straight edges between planes, or rims<br/>else InvalidParameter"]
    D -- no --> E
    D1 --> E["Circular radius: full_round_corners<br/>if two faces are consumed whole and meet"]
    E --> F["concave_first: a concave edge at a corner<br/>of convex ones first, the rest after"]
    F --> G["swallow_narrow_faces: ball bridges a narrow face<br/>delete it, fillet the merged edge"]
    G --> H["sharp = sharp_edges, laws = radius per sharp edge<br/>Width or Setback turned into a radius where the angle is one"]
    H --> I{"laws exist, profile Circular,<br/>CADRS_NO_LOCAL_FILLET unset?"}
    I -- no --> T
    I -- yes --> L["local fillet inside leaving_apart"]
    L --> L1{"Unsupported APART?"}
    L1 -- yes --> L2["blend tool tried first"]
    L2 -- ok --> OV
    L2 -- error --> L3["local fillet again, with a set-back corner"]
    L1 -- no --> R
    L3 --> R{"local result"}
    R -- ok --> OV["check_overflow unless allow_overflow"]
    R -- "TooLarge NO_BALL or FOLDED,<br/>or local only" --> X["return the error"]
    R -- "any other error" --> T["blend tool: tool and boolean"]
    T --> OV
    OV --> Z["OpResult"]
```

Facts from the code:

- `full_round_corners`, `concave_first` and `swallow_narrow_faces` run before the local fillet,
  for `Circular` + `Radius` only. They build their own result or rewrite the body, then call
  `fillet` or `fillet_rest` again.
- `laws` is `None` (so the local fillet is skipped) if some sharp edge has a `Width` whose faces'
  angle varies and `width_law` finds no law, or a `Setback` whose faces' angle varies.
- A non-circular profile skips the local fillet entirely (`laws.filter(..Circular..)`). Only
  the blend tool and `prism_conic_uprights` build those.
- Local errors that stop the chain without a fallback: `TooLarge` with `why == NO_BALL`
  ("the fillet is too large for the faces at the edge") or `FOLDED`. The comments say the tool
  built from the same sections would cross itself (or take minutes), and OCCT refuses them
  too. `CADRS_LOCAL_FILLET_ONLY` (and `fillet_locally`) also stops there.
- The blend tool's own error, after a local failure, is rewritten by `KernelError::after`
  (`lib.rs:233`) to name both: "... (after the local fillet: ...)". An `Unsupported` second
  error becomes `BlendFailed { stage: "fallback" }`.
- When the blend tool also fails and `consumed_face` finds two full rounds meeting, the message
  is a `TooLarge`: "full rounds meeting at a corner aren't supported (a radius a little
  smaller works)".
- `fillet` (`blend.rs:3291`) wraps `fillet_together`. If it fails and the rules are Parasolid
  or Onshape, `fillet_apart` tries each unconnected convex edge group alone and intersects the
  results (Parasolid's way of too-large fillets on a thin wall).

## 4. The local fillet

Doc comment at the top of `fillet.rs` summarises it: constant-radius fillets by local trimming,
no boolean. Entry `fillet_edges_laws` (`fillet.rs:12687`) calls `local_blend` (`:13222`).

### 4.1 Pipeline

```mermaid
flowchart TD
    A["local_blend"] --> B["local_blend_as_is"]
    B --> C{"closed form applies?"}
    C -- yes --> Z["result built directly"]
    C -- no --> D["plan: strips, rolls, welds, ends, corners"]
    D --> E["prepare: build each open strip, in parallel"]
    E --> F["trim with cliffs"]
    F -- ok --> Z2["assemble inside trim"]
    F -- error --> G["trim without cliffs, then full check"]
    G -- ok --> Z2
    G -- error --> H{"plan used three-sided corners?"}
    H -- yes --> I["plan again with mitres, build again"]
    H -- no --> ERR["error"]
    I --> Z2
    ERR --> J["local_blend: seam::turned, try once more"]
```

1. **Closed forms** (`local_blend_as_is`), tried first:
   - `rim_blend::rim_chamfer`: a chamfer of one whole rim, same ball all the way round
     (skipped with `CADRS_NO_RIM_BLEND`).
   - `convex_all_edges`: every edge of a convex polyhedron of planes at one radius: the inset
     grown by a ball (`offset::round::grown_convex_with`).
   - `fillet_prism::prism_rim`, `prism_uprights`, `rims`: a prism's top loop or upright edges,
     or rims between a plane and a coaxial surface, at one radius.
   - These set `FULLY_CHECKED` so the caller's validity check is not repeated.
2. `loops_in_chart` and `open_seam_holes` rewrite faces whose loops or seams make the trimming
   ambiguous.
3. `plan` (`:6687`) finds each edge's strips and settles every vertex.
4. `prepare` (`:13419`) builds each open strip's surface, with its marched end curves. It runs
   once for both `trim` tries.
5. `trim` (`:13525`) puts strips, ends and corners into a copy of the body and calls `assemble`
   (`:16288`).
6. `trim` is tried with `cliffs = true` (rails that run off their faces mid-strip are cut by the
   faces beyond), then with `false`, accepted only if the result passes the full check
   (`check_with(CheckLevel::Full)`, or the fast one where the input itself fails the full one).
7. If `plan.first_tris` (three-sided corners were taken where a mitre could go instead), the
   plan is made again with mitres.
8. `local_blend` retries `local_blend_as_is` on a body with the seams turned away from the
   picked edges (`seam::turned`), unless the failure was `APART`, `TooLarge` or
   `InvalidParameter`.
9. The caller then runs `local_problem` (`blend.rs:2535`): the full check on the faces the blend
   changed, a failure becoming `InvalidResult` ("the local fillet isn't valid: ...").

A **work budget** (`Budget`, `fillet.rs:103`) of `BALL_SOLVES` = 1,000,000 ball solves is shared
by all strips. It is counted, not timed, so the same input always gets the same answer. Running
out gives `BudgetExhausted { stage: "fillet" }`.

### 4.2 Data

| Type | Meaning |
|---|---|
| `EdgeFillet` (`:311`) | One picked edge's fillet: the edge, its two faces (the one whose loop runs along the edge first, first), offsets `k` (negative inside a convex edge, positive outside a concave one), radius law, `flat` (chamfer), `ratio`, `spine`, `exact` kind, the middle ball `mid`, `reach`, `closed`, `welded` |
| `Ball` (`fillet_geom.rs:48`) | A ball touching both faces: centre and two `Contact`s (uv, point, normal). `flat` makes its section the line between the contacts (a chamfer) |
| `Spine` | The edge's curve, run on past its ends along the end tangents where the curve does not extend |
| `Strip` / `Exact` | The fillet surface with its rails (the contact curves, `v = 0` and `v = 1` iso-curves). Exact where closed form exists, else rational B-spline |
| `End` (`:1134`) | How a strip ends at a vertex (table below) |
| `Plan` (`:5931`) | Strips, their ends, and the corner objects: `corners`, `mitres`, `patches`, `tris`, `unevens`, `rims`, `caps`, `holes`, `knees`, `flushes`, `fans`, `welds`, `rounds` |
| `Pieces` (`:9445`) | What `trim` accumulates: cuts per face, new faces, section edges, patches, consumed faces |
| `NewFace` (`:9318`) | A face to add: surface, edges, source, the input face it lies beside |

### 4.3 Strips: the ball along an edge

`edge_fillet` (`:777`) sets up one picked edge:

1. Degenerate edge: `InvalidParameter`.
2. Convexity is sampled at seven places (`i` in 1..8 of the edge's parameter span). A `None`
   (faces tangent) gives `unsupported("a fillet along an edge whose faces are tangent")`. A
   change of sign gives `unsupported("a fillet along an edge that is convex in part")`.
3. The radius law must be positive (zero only at an end, where the strip ends in a point). A
   varying law must change slower than the edge runs (`|r'| < |g'|`, from Dahl; the check is
   eight samples per law piece) else `InvalidParameter`.
4. `exact_kind` looks for a closed form (cylinder along a straight edge between faces that do
   not change along it, torus round a circle between surfaces of revolution about its axis). A
   varying law or ratio has none.
5. `ef.mid`: the ball at the edge's middle. A contact is on a face; the centre lies in the plane
   square to the edge (a "section") at distance `r` from both faces. `None` gives
   `TooLarge(NO_BALL)`. A centre on the wrong side gives `InvalidGeometry`. A contact further
   than `reach` from the edge gives `TooLarge`.
6. `folded_centres` (`:995`): balls rolled from the middle out in 64 steps. If the centre ever
   runs back against the edge's direction (the edge bends towards the ball tighter than the
   radius), the surface would fold: `TooLarge(FOLDED)`. Not checked for chamfers (flat sections
   sweep no tube).

Along the spine each ball is solved by Newton on the two faces' (u, v), with the offset
surfaces' derivatives from the faces' second derivatives (`fillet_geom::ball_in_plane`,
`ball_tangent`). The offset surface is `S(u,v) + k n(u,v)`. A fourth condition fixes the centre:
the plane square to the edge, a third face (`ball3`), or a face boundary point (`rail_crossings`).

`build_strip` (`:7745`) makes the surface: exact if `ef.exact` and `exact_strip` succeeds, else
`nurbs_strip`: exact circular sections as rational quadratic arcs at stations, interpolated
along the edge, stations added until `strip_error` is under `fit_tol`. `fit_tol` is
`0.1 * tol::REL_CONFUSION * (1 + size)`, the comment explaining that 1e-5 rail error would show
in the area of a flat face along the whole edge. Failures: `"the fillet surface can't be built"`,
`"needs too many sections"`, `"the fillet's sections kink along the edge"` (all `BlendFailed`
stage `"surface"`).

### 4.4 Rolling onto the next face

`pieces_of` (`:6299`) returns the strips of one edge: one per pair of faces the ball touches,
in increasing spine parameter. The ball rolls over a smooth edge of one of the edge's faces
onto the face beyond.

- `first_roll` (`:5980`) finds where the ball, run from a given section, first has a contact
  leave its face across a smooth edge, by the rail crossing search (`crossings`).
  `traced_roll` (`:6138`) finds it by following the strip in steps of `TRACE_STEP` = 0.25
  radius (8 to 64 steps) and bisecting. It is for chamfers, whose crossings the offsets search
  may miss.
- `smooth_neighbour` decides whether an edge of a face joins the face beyond smoothly. Depth is
  bounded by `SMOOTH_DEPTH` = 32 faces (splines can have a dozen spans between the edge and the
  contact).
- Each strip records the roll at each end (`roll_ends`). A roll shared by two pieces is one
  section.
- Too many rolls: `"the fillet's ball rolls over too many faces"`; a roll straight back:
  `"the fillet's ball keeps rolling onto a face and straight back"` (`BlendFailed`, stage
  `"rolling ball"`).
- A closed edge whose ball rolls over a smooth edge, or whose vertex is a corner, is opened at
  its vertex and handled as an open edge whose first and last strips meet in a section.
  Otherwise a closed edge's strip is a band (`closed_strip`, `:11566`) with a seam.
- `drop_hair_pieces` (`:7351`) drops a piece a hair long between a roll and the edge's end.

### 4.5 Welding chain neighbours

Two strips are *welded* when both round the same way, their edges do not meet, and the face
between them is too narrow for both (`Weld`, `welds`, `:2503`). Where a full-radius ball would
reach past the other strip's far face (`clearance`, `reach_radius`), each strip's radius there
is the ball touching all three faces, so their rails on the shared face run together along its
contacts (a full round where they meet all along). `weld_law` (`:2365`) samples 32 places from
two radii before the edge to two after.

Refusals: `"a fillet welding to its neighbour down to nothing"` (the allowed radius reaches 0
within the edge), `"a fillet welded to its neighbour in more than one stretch"`, `"... in its
middle only"`; and `failed("weld", "the fillet's ball is lost welding it to its neighbour")` when
the full ball cannot be found at a sample.

Tangent chain neighbours (the next edge of a smooth chain) are not welds: they share a section
(next section).

### 4.6 Vertices

`plan` visits each vertex with picked ends (`:6687` onwards). `here` is the picked ends there,
`all` the edges at the vertex. Fans (`fan.rs`) are settled first.

```mermaid
flowchart TD
    V["vertex with picked ends"] --> N{"how many picked ends"}
    N -- one --> N1{"radius 0 there,<br/>or faces run on smoothly: pinch?"}
    N1 -- yes --> PT["End::Point"]
    N1 -- no --> N2{"edge runs on smoothly into an unpicked edge,<br/>or one between the same two faces?"}
    N2 -- yes --> SQ["End::Square: stop square to the edge"]
    N2 -- no --> FE["free_end: where each rail leaves its face"]
    FE --> FE1{"exits"}
    FE1 -- "free edge of a sheet" --> OP["End::Open"]
    FE1 -- "different faces" --> CH["End::Chain, else Cap, else traced chain"]
    FE1 -- "same face" --> FR["End::Free"]
    N -- two --> T2{"both pinch?"}
    T2 -- yes --> PT2["End::Point both"]
    T2 -- no --> T3{"convex and concave?"}
    T3 -- yes --> MX["End::Knee, or End::Flush for chamfers<br/>vertex of three edges only"]
    T3 -- no --> T4{"edges meet smoothly?"}
    T4 -- yes --> SC["End::Section: both stop in one shared section"]
    T4 -- no --> T5{"vertex of exactly three edge ends?"}
    T5 -- no --> SB1["APART if allowed, else set_back"]
    T5 -- yes --> MI["mitre, or three-sided corner tri_corner,<br/>else set_back"]
    N -- "three or more" --> T6{"chamfers?"}
    T6 -- yes --> ST["star_corner: End::Star, triangle Cap"]
    T6 -- no --> T7{"unequal radii, three planes?"}
    T7 -- yes --> UN["uneven_corner: ball and cones"]
    T7 -- no --> T8{"all one radius and one ball touches all faces?"}
    T8 -- yes --> SP["Corner: sphere patch"]
    T8 -- no --> T9["patch_corner, else set_back"]
```

Notes on the cases (`End` enum at `:1134`, each variant documented there):

- **Section** (tangent neighbour). Both strips stop at one section, the plane square to the
  edges at the vertex. If the two balls are not the same point (edges tangent only within
  `TANGENT_ANGLE`) the plan re-solves both in the plane square to the mean direction. If they
  still differ by more than a hair: `unsupported("tangent fillets whose sections don't meet")`.
- **Square** (`square_end`, `:2130`). A free-standing end where the edge continues smoothly into
  an edge left as it is: the strip is cut by the plane there, a face in the plane closes it.
- **Free end** (`free_end`, `:2965`). Each rail is followed on until it leaves its face
  across an edge. `rail_exit` looks first at the edges incident to the vertex (`Which::AtVertex`),
  then the others (`Elsewhere`). It is solved on the exact surfaces, not by intersecting
  curves. `marched_exit` follows the rail in short steps and bisects if that fails. The strip is
  cut by the face both rails run into (the end face).
- **Mitre** (`mitre`, `:3723`). Two picked edges at an angle at a vertex of three edges: the
  strips run into each other along a crease from the contact on their common face of the ball
  touching all three faces, to where the crease reaches another face.
- **Three-sided corner** (`TriCorner`, `tri_corner`). Where the third edge turns the other way
  (convex strips round a concave edge's end) the ball swings round the edge's end and a
  three-sided face fills the corner. Tried first (`tri_first`), mitres are the second plan.
- **Knee** and **Flush**: a convex and a concave fillet at a three-edge vertex. Knee: both stop
  where their rails cross on their common face, a three-sided face fills. Flush: a chamfer
  cutting and one filling, the cutting one's surface runs on over the filling one's end.
- **Corner**: three fillets of one radius (or more whose faces touch one ball, e.g. a square
  pyramid's apex): each strip stops at its section through that ball (`corner_ball`), and
  `corner_sphere` fills the corner.
- **Uneven corner** (`uneven_corner`, `:1363`): three radii at a corner of three planes: the
  largest ball and the cones it sweeps shrinking to each smaller fillet.
- **Patch** (`patch_corner`, `:4967`): other corners of picked edges only (unequal radii,
  concave and convex mixed, more than three). Each rail stops where it crosses the next strip's
  rail on its face, and one patch fills the corner.
- **Hole / set-back** (`set_back`, `:7417`): the fallback. Every edge at the vertex is set back
  a distance `d` from the vertex, each strip stops at its section there, each face round the
  vertex is cut from one set-back point to the next, one patch fills the hole (`hole_face`).
  `d` is chosen past where any two rails cross near the vertex.
- **Fan** (`fan.rs`): a chamfer wider than the turn it runs round. The corner's strip is
  dropped; the neighbours' rails stop at the apex where they cross on the face; a ruled face
  from the apex to the corner's rail on the other face fills.
- **Rim, Round corners** (`rim_corners`, `round_corners`): rounds tighter than the ball along a
  chain have no strip, and are replaced by corner surfaces between their neighbours.
- **APART** (`leaving_apart`, `:148`). Two rounds with no face in common at a vertex, of straight
  edges between planes, solid convex round it: the blend tool builds that corner exactly (each
  tool run on past the vertex, the two meeting where their surfaces cross). When the caller can
  turn to the tool it asks for this (`LEAVE_APART`) and the local fillet gives up with
  `Unsupported(APART)`. Otherwise `set_back` builds a set-back corner.

### 4.7 Ends, caps and the cut

A free end must say where the strip stops. The cut crosses faces round the vertex.

```mermaid
flowchart TD
    F["free end of strip at vertex v"] --> X["free_end: exits, the faces each rail leaves into"]
    X --> Q{"both exits into the same face?"}
    Q -- yes --> FR["End::Free: cut on that face"]
    Q -- no --> C1["end_chain: walk the faces round v,<br/>the cut crosses the edges at v"]
    C1 -- ok --> CHN["End::Chain with links"]
    C1 -- error --> C2{"cap_end: rail faces only touch at v,<br/>tangent there?"}
    C2 -- yes --> CAP["End::Cap: surface of the missing round,<br/>one end edge swept along the other"]
    C2 -- no --> C3["end_chain_traced: cut traced on each<br/>face in turn until the next face's surface"]
    C3 -- ok --> CHN
    C3 -- error --> ERR["the first end_chain error"]
```

- `end_chain` (`:5530`): from the first rail's exit it follows the faces round the vertex. On
  each it finds which edge of that face the strip crosses next (nearest crossing along the
  strip), recorded as a `Link` (the mark, the face after, whether the crossing is on the edge's
  extension `past` the vertex). It stops when it reaches the face the other rail leaves into.
- `end_chain_traced` (`:5712`): where the cut does not cross the faces' edges at the vertex,
  the cut is traced on each face in turn (`trace_cut`, `march_on`) until it reaches the next
  face's surface, on the edge's extension past the vertex. Depth is `vertex_edges + 4` steps.
- `cap_end` (`:2176`): the faces the rails leave into only touch at the vertex and are tangent
  there (the corner of rounds whose next round an outward shell took away). The strip is cut by
  the surface that round had.
- A fillet **adding** material (concave edge) can have its end curve outside the end face. Such
  curves go to `Pieces::patches`; the face grows to meet them (`grown_face`, `patch`).

Cliffs (`cliff`, `:9743`): a rail may run off its face mid-strip over an edge and back. The strip
is then cut by the faces beyond (one, or two meeting at an edge round a corner of the face).
Inside those faces the cut splits them; outside (a fillet adding material) they grow. A cut that
runs through a tangent junction is built in pieces (`OpenCut`, `join_cut`) and applied when it
reaches crossings at both ends. B-spline faces are extended a quarter of their box past it
(`grown_face`), as OCCT evaluates Bezier patches past their range.

### 4.8 Trimming and assembling

`trim` and `assemble`, in plain steps. There is no separate sewing step: new faces and cut
faces share edges that `trim` creates, so topology is built shared.

1. Rails are imprinted into their faces; end curves into the end faces. A `Pieces` struct holds,
   per face, the new cut edges.
2. New faces are queued (`NewFace`): each strip (`Origin::FromEdge`), corner spheres, patches,
   mitre or three-sided faces, hole faces (`Origin::FromVertex`).
3. `collapse` (`:14924`) folds up what strips meeting on a face leave behind: edges of no length,
   edges joining the same vertices along the same curve become one, faces whose cuts were all
   such pairs go whole, a new face with no area goes.
4. `assemble` (`:16288`): each cut face is split by `split_face`. The pieces holding the picked
   edges, and those reached from them across edges that are not new, are dropped. A face the
   removal reaches that nothing cut must lie wholly under the strip (`consumed`); else
   `failed("trimming", "the fillet's trimming leaks into faces it doesn't touch")`. A cut face
   removed whole with nothing consuming it: `TooLarge("the fillet consumes a whole face")`.
5. New faces' loops use each new edge against the way a kept piece uses it; p-curves are given
   or projected (`align` handles periodic surfaces, degenerate edges have given p-curves).
6. `unify::merge_edges`, tolerance fitting, `check_structure`. A failure is `InvalidResult`.

## 5. Naming and provenance

The local fillet and the tool path both return faces with a `FaceSrc` (`blend.rs:36`):
`Input(i)` (an input face, perhaps trimmed or grown) or `New(Origin)`.
`Tracked::into_result` (`blend.rs:132`) turns that into `History`:

- `FaceSrc::Input(i)` becomes `history.modified` (`(output face, input face)`).
- `FaceSrc::New(Origin::FromEdge { body, edge })` becomes `history.generated`: a strip, one per
  strip of that edge (an edge whose ball rolls onto other faces has several faces with the same
  origin edge).
- `FaceSrc::New(Origin::FromVertex { body, vertex })` is a corner patch: sphere, mitre, set-back
  or three-sided face, chamfer triangle (`Cap`).
- Input faces not seen in any `Input` go to `history.deleted`.

Our layer (`RustKernel/src/cad.rs`, `Session::provenance`) turns that into `FaceProv`:

- `FromEdge` becomes `FaceOrigin::Edge { operand, edge }`.
- `FromVertex` becomes one `FaceOrigin::Edge` for every edge of the input that meets that
  vertex. A corner face therefore has several edge origins.
- `modified` entries become `FaceOrigin::Face`; `Change` is `Modified`, `Split` (the same input
  face used by several outputs) or `Merged` (several origins); no origin means `Generated`.

In the tool path (`chain_tool`) each lofted piece's face is named after the chain edge it runs
along ("a chamfer round a cut fillet keeps a face per edge", `blend_chain.rs:633`).

`ops::picked` maps edge numbers to the public ones and drops origins on edges callers cannot
see (seams).

## 6. Chamfers

A chamfer is the same machinery with `flat = true`: the ball's section is the straight line
between its contacts, and the strip is a plane, or a cone along a circle, etc.
(`geom::exact_strip` has chamfer variants). A chamfer is expressed as a ball: `chamfer_radius`
(`:12261`) is `d tan(theta/2)` for equal distances `d` between faces meeting at one angle; two
distances become two offsets with a `ratio`; a distance and an angle are converted
(`chamfer_offsets_angled*`).

`blend::chamfer` (`blend.rs:3713`):

```mermaid
flowchart TD
    A["blend::chamfer"] --> B["real_edges, sharp_edges"]
    B --> C{"EqualDistance and Offset measure?"}
    C -- yes --> D["rims_chamfer_at: closed form for rims"]
    D -- "wider than a face: LeavesFace" --> D1["chamfer_tool"]
    D --> E["chamfer_equal_edges: local, ball offsets"]
    E -- error --> G
    C -- no --> F{"DistanceAngle, second face curves across?"}
    F -- yes --> F1["chamfer_edges_offsets_along: local"]
    F1 -- error --> H
    F -- no --> H["other specs: chamfer_edges_measured: local"]
    E --> G["chamfer_tool: tool and boolean"]
    H --> G
```

- `chamfer_with` first checks `chamfers_fit` when `overflow` is off, tries
  `convex_chamfer::chamfer` for convex polyhedra (Offset measurement), then `blend::chamfer`,
  then `flat_corners` if `ChamferCorners::Flat`.
- Equal distances: along a face curving across the edge (a cylinder along a straight edge) the
  distance is measured round it where `chamfer_offsets_along` can; elsewhere on the tangent
  planes (`d tan(theta/2)`), following the faces' angle along the edge (`chamfer_law`).
- Along a tangent chain, `along_chains` keeps the measurement one way all along: if any edge of
  the chain cannot be measured round the face, none is (so the sections meet where the edges
  do).
- The same `End` and corner kinds apply, with chamfer-only ones: `star_corner` (three chamfers,
  `End::Star`, closed by a triangle `Cap` if some cut and some fill), `Flush`, `Fan`.
  Four or more chamfers at a corner: `unsupported("chamfers meeting at a corner")`.
- `chamfer_edges_measured` refuses an edge whose faces do not meet at one angle:
  `unsupported("a chamfer along an edge whose faces don't meet at one angle")`.
- Local failure falls to `chamfer_tool` (`blend.rs:4467`), which uses the same blend tool as
  fillets; its error names the local one (`.after("the local chamfer", ..)`).
- `CADRS_NO_LOCAL_FILLET` skips the local chamfer too.

## 7. The blend tool (the fallback)

`blend::blend` (`blend.rs:1643`), called with `all` edges. It builds a **tool body** per edge
(or per chain), then combines each with the body by boolean.

```mermaid
flowchart TD
    A["blend: edges with section kinds"] --> B["check_overlaps"]
    B --> C["find tangent chains of picked edges<br/>with an edge the exact tools cannot take"]
    C --> D["each chain: chain_tool, then Subtract or Union"]
    D --> E["other edges, fills before cuts"]
    E --> F["edge_tool_range: exact prism or revolve, else edge_tool_general"]
    F --> G["trim tool ends: mitre planes, corner planes, trim_end at end faces"]
    G --> H["cur = cur.apply tool: boolean_bodies_flush"]
    H --> I["corner_tool for corners of three fillets"]
    I --> J["checks"]
```

- Convex edge: the tool is what the blend removes, `BoolOp::Subtract`. Concave edge: what it
  adds, `BoolOp::Union`. Fills (concave) go before cuts so a chamfer along a top edge can cut
  the top of a fill.
- The tool's section, in the plane square to the edge: the corner, the two contacts, the
  section curve (arc for a fillet, line for a chamfer, conic or quintic for other profiles).
  Swept along a straight edge between planes, or turned about the axis of a circular edge
  between coaxial surfaces. The tool runs past the edge's ends (`TOOL_MARGIN` 1e-3 mm outside
  its faces so no tool face lies on a body face), and the end faces trim it (`trim_end`).
- Where three circular fillets of one radius meet on lines: `corner_tool` (the block between
  the faces and the ball's centre, less the ball) leaves the exact sphere octant.
- **Tangent chains** (`blend_chain::chain_tool`, `:288`) where the exact tools do not apply
  (not a line between planes, not a circle between coaxial surfaces):
  1. **Stations**: sections taken along the chain with an adaptive step (as OCCT's walking), a
     step accepted when the chain's rails turn little enough (`c theta^3 / 384` under
     `RAIL_TOL`, comment: 1e-7). Steps grow by 1.5 up to a maximum. The chain's vertices and
     both ends are stations. A bound on stations and sections solved stops a march that does not
     settle (counted, not timed).
  2. **Sections**: at each station the ball (or chamfer) touches the faces where its contacts
     really are. A contact that falls off the edge's own face is found on a tangent-continuous
     neighbour (`walk` follows across the boundary by bisection). A section is line, arc, line
     (`Piece`s in a `Plane`), with its corner pushed out of the body.
  3. **Pieces**: where the contacts change faces, a station is bisected in: both pieces have it,
     so each piece's rails lie on one face each. This lets the boolean take a rail where the
     blend face is tangent to a face (`boolean::tangent_along_shared_edge`) instead of
     contouring two tangent surfaces.
  4. **Tool body**: each piece is lofted (`loft_pieces`), the pieces glued (`sweep::path::glue`,
     else `tagged_union`). Faces are named `Origin::FromEdge` of the chain edge they run along.
  5. The tool runs past each chain end by two sizes and a bit, unless the chain runs on smoothly
     (`continues_smoothly`) into an unpicked edge, where it stops square. A closed chain
     (smooth all round) has no ends.
  - `chain_tool_lofted` in `blend.rs` is the previous one, `#[allow(dead_code)]`.
- Then `Tracked::apply` (`blend.rs:56`): `boolean_bodies_flush`. A cavity flush with a face of a
  convex body, open through it, is joined rather than cut (`boolean::flush_cavity`). On a boolean
  error the target and tool are dumped (`tracked-target`, `tracked-tool` with
  `CADRS_DUMP_DIR`).
- Checks at the end of `blend`:
  - a tool that is not a solid: `InvalidResult("the blend's tool isn't a solid")`;
  - a tool whose bounding box is more than 16 times the body's: `"the blend's tool runs far
    outside the body"`;
  - volume: the result may lose no more than the cut tools hold and gain no more than the fill
    tools hold (`slack` = `REL_POINT * (|before| + cut + fill) + point`), else `"the blend changed
    the volume by ..."`;
  - `with_solids_of_input`: a blend never splits a solid; the largest are kept;
  - an input with solids and a result with none: `"the blend left an open body"`;
  - every picked edge must be gone: three samples on the old edge that still classify as
    `OnBoundary` give `"the blend left edge {e} as it was"`.
- `check_fits` (`blend.rs:2254`) refuses a blend whose contact lines would leave the faces, at
  fractions 0.1, 0.3, 0.5, 0.7, 0.9 of the edge: `TooLarge "the blend is too large for the faces
  at the edge"`. A chamfer is not refused unless strict (a chamfer wider than a wall may run on
  through it). Sampling is short of the edge's ends on purpose: a face meeting the next at a
  slant takes the contact off the edge there, and the neighbours' blends meet instead.

### What can go wrong in the boolean

- `OpenResult("the boolean left an open shell")` (`boolean.rs:6691`): faces out, solids in, no
  solid out. Returned by the boolean when the result has faces but no solid. The boolean retries
  at `Tolerances::retries` (default `[LOOP_GAP, 1e-4]`, the module docs say 1e-5 then 1e-4;
  `tol.rs:24`) for `OpenResult` and `InvalidResult`, and for `BooleanFailed` stages `"face
  closure"`, `"validity"` and the crossing stage; with `fuzzy_merge` first
  (`boolean.rs:1910`). `CADRS_DEBUG_NO_RETRY=1` shows the first run's failure.
- The comment at `blend.rs:3603` records why some failures skip the tool: tools built from
  sections that cross themselves cut "six like slivers four ways". That is the reason for the
  `NO_BALL` and `FOLDED` early returns.
- A failed `apply` dumps both the target and the tool (see section 9).

## 8. Gotchas and limitations

Messages are `KernelError::Unsupported` unless stated. Unsupported from the local fillet is not
an end: the blend tool is tried (section 3). Whether the result is a refusal for the user depends
on the tool also failing. The explanations are read from the code and doc comments; wording
inside quotes is the exact message.

### Edge selection and shape

| Message or error | Geometry that triggers it |
|---|---|
| `TangentFaces` "the faces at the edge are tangent: nothing to blend" | Every picked edge is smooth (normals within `ANGULAR_POINT` at nine places) |
| "a fillet along an edge whose faces are tangent" | Convexity is unknown at one of seven samples along the edge: the faces are tangent somewhere along it (`edge_fillet`) |
| "a fillet along an edge that is convex in part" | Convexity changes sign along the edge |
| `TooLarge` "the fillet is too large for the faces at the edge" (`NO_BALL`) | No ball touches both faces at the edge's middle (a round too large for a sliver, 2.5 degrees between its faces). Not retried with the tool |
| `TooLarge` "the fillet's radius is larger than the edge's curve ..." (`FOLDED`) | The edge bends toward the ball tighter than the radius, so the centre line runs back and the surface folds. Not retried with the tool |
| `InvalidParameter` "The fillet's radius changes faster along the edge than the edge runs" | A radius law with `abs(r') >= abs(g')` |
| `InvalidParameter` "Conic, curvature and asymmetric fillets work on straight edges between flat faces" | A non-circular profile on any other edge (rims aside) |
| `TooLarge` "the fillet consumes a whole face" | Trimming removed a cut face entirely and nothing declared it consumed |

### Ends

| Message | Geometry |
|---|---|
| "a fillet end that doesn't cross an edge round its vertex" | At a free end, the cut on the face the first rail leaves into crosses none of that face's edges, so `end_chain` has no next face (`:5662`) |
| "a fillet end whose faces don't go round its vertex" | Walking the faces round the vertex never reaches the face the other rail leaves into (the faces do not close round the vertex, or the walk exceeds `vertex_edges + 4` steps) (`:5700`, `:5720`) |
| "a fillet end whose faces meet past a vertex away from their edge's curve" | In `end_chain_traced`, where the faces' extensions meet is not on the edge's curve *(guess from the name; read `:5765`)* |
| "a rail that doesn't leave its face" | `free_end` finds no exit for a rail within the strip's reach (`:3112`, `:3127`) |
| "a fillet end past a short edge outside its end face" | The end runs past an edge shorter than the strip is high and the cut falls outside the end face (`:13675`) |
| "a fillet ending at a sheet's free edge on one side only" | One rail leaves across a sheet's free edge (`OPEN`) and the other does not |
| "a fillet whose rails end on different faces" | The two rails of one strip end on different faces where one is required (`:13434`) |
| "a fillet whose rail leaves its face and doesn't come back" (several places) | A rail runs off its face over an edge (a cliff) and no cut by the faces beyond joins up again, so an open cut is left in `Pieces::open_cuts` |
| "a fillet whose cut by a face crosses the whole strip" (`WHOLE_STRIP`) | A face cuts the strip right across, in a case not handled (a hole across the strip is handled by splitting it in two) |
| "a fillet's cut through a junction onto another face", "... round corners partly inside its faces", "a fillet's junction off its face past another face" | Cuts through tangent junctions that run onto a third face, or round a corner of the face with part inside and part outside |
| "a fillet whose rail runs off a sheet's free edge", "a welded fillet's rail running off its face" | Rails leaving across a sheet's free edge, or a welded strip's rail leaving its face |

### Corners

| Message | Geometry |
|---|---|
| "two fillets meeting at an angle with no face in common" (`APART`) | See 4.6. Internal: it makes `fillet_together` try the blend tool first |
| "a convex and a concave fillet meeting" | Two picked edges of opposite convexity at a vertex that does not have exactly three edges, or whose directions continue smoothly |
| "a convex and a concave fillet whose rails don't cross", "... meeting without one common face", "... where the third edge isn't between their other faces", "... rails cross past their vertex", "... where the section leaves its face" | The preconditions of `knee` (`:3388`): the two strips share one face; their rails cross on it before the vertex; the third edge lies between the faces beyond |
| "a mitre whose third edge isn't between two faces", "a mitre that turns back before it reaches a rail", "a mitre whose strip leaves across an open edge", "a mitre's end outside the face beyond" | Preconditions of `mitre` (`:3723`) |
| "a three-sided fillet corner without one common face", "... whose rail misses the third edge" | `tri_corner` preconditions |
| "chamfers meeting at a corner without one common face each", "... whose rails don't cross", "... whose strips don't meet in a point", "a chamfer corner whose triangle degenerates", "... plane misses a strip that isn't flat" | `star_corner` and the cap triangle |
| "chamfers meeting at a corner" | Four or more picked chamfers at one vertex |
| "a patched fillet corner whose faces aren't each between two strips", "... whose rails don't cross" | `patch_corner` preconditions |
| "a fillet corner whose faces don't go once round it", "a fillet corner of this kind", "... set back past its edges' middles", "... set back past an edge's end", "... whose rails don't cross" | `hole_corner`: the set-back corner's last resort |
| "tangent fillets whose sections don't meet" | Two strips of a smooth neighbour pair whose balls at the vertex are not the same ball, even in the plane square to their mean direction |
| `BlendFailed("corner", ...)` (57 sites) | A corner object could not be built; text names which (patch surface, strip without a section, ...) |

### Welds

| Message | Geometry |
|---|---|
| "a fillet welding to its neighbour down to nothing" | The welded radius falls to 0 within the edge |
| "a fillet welded to its neighbour in more than one stretch", "... in its middle only" | The weld has to be one stretch from an end, or all along |
| `BlendFailed("weld", "the fillet's ball is lost welding it to its neighbour")` | The ball of the full radius cannot be solved at a weld sample |

### Closed edges

A closed edge (a circle round a cylinder's end) has no ends. Its band has a seam where its faces'
seams are.

- "a closed fillet off its faces all round", "a closed fillet off both its faces", "a closed fillet off one face all round and off the other in part", "a closed fillet whose rail runs off over another loop", "... crosses its face's seam twice", "... off its face all round, not cut by the faces round it": a rail of the band runs off its face in a way the band code (`closed_strip`, `:11566`) does not have a case for.
- A rail that is a point (a cylinder's end rounded with its own radius) makes the band a sphere cap, its face going whole. A rail off its face all round (a round on a wide hole's rim) has that face go whole and the band cut by the faces round it. Both are built.

### Failures that are not `Unsupported`

| Error | Meaning |
|---|---|
| `BlendFailed { stage: "rolling ball" }` | The ball is lost along the edge, does not reach the edge's end, rolls over too many faces, or keeps rolling onto a face and back |
| `BlendFailed { stage: "end" }` | An end cannot be traced; the ball is lost at an open end; a rail's crossing is not on its face's boundary |
| `BlendFailed { stage: "corner" }` | See above |
| `BlendFailed { stage: "surface" }` | Strip empty, cannot be built, needs too many sections, sections kink |
| `BlendFailed { stage: "trimming" }` | A rail does not split its face; trimming leaks into faces it does not touch; a strip was not prepared |
| `BudgetExhausted { stage: "fillet" }` | More than 1,000,000 ball solves |
| `InvalidResult` | The result failed the check (`local_problem` or `check_structure`); the tool's volume or solid checks |

### Blend tool failures

| Message | Cause |
|---|---|
| `OpenResult` "the boolean left an open shell" | Section 7. The tool or the body had a defect the boolean could not close, even at the retried tolerances |
| `TooLarge` "the blend is too large for the faces at the edge" | `check_fits`: the contacts leave the faces at all five samples on one side |
| `InvalidResult` "the blend's tool isn't a solid", "... runs far outside the body", "... changed the volume by ...", "... left an open body", "... left edge N as it was" | The checks above |
| `TooLarge` "The fillet runs onto another face; turn on Allow edge overflow to let it" | `check_overflow` with `allow_overflow` off |
| `InvalidParameter` "Conic, curvature and asymmetric fillets work on straight edges between flat faces" | Profile limitation |
| `Unsupported` "the blend tool (CADRS_LOCAL_FILLET_ONLY is set)" | The switch is set |

### Not traced to a message

The following are failure modes reported in use, with no message of their own in the kernel
that I found. They are listed with the nearest code and marked as guesses.

- **A blend whose contact runs past the end of its face onto a tangent round, leaving folded
  sliver edges.** Traced (MM10, `blend_regressions::rounds_ending_past_a_wall_onto_its_rounds`).
  Two causes, both fixed:
  - `end_chain_traced`'s `meet` stopped the cut on face `cur` where the next face's surface
    changes sign. A face tangent to `cur` along their edge (a wall running into a round) only
    touches it, so the trace ran on to the other rail's exit and the end was built on the
    wall's surface extended past the wall. It now stops at the edge itself (`edge_side`), as
    the closed-fillet path already did, for a neighbour on the same surface or tangent to it.
  - `free_end`'s `on_extension` took a rail point a hair past an edge's far end as "on the
    edge's extension, inside the face" where the face's boundary runs on tangent to that edge
    (a wall's edge turning into a round's arc): the rail really leaves over the arc.
    `boundary_runs_on` now skips such an extension, so the rail leaves into the round.

  When the local fillet fails, the blend tool builds the strip instead. It follows a contact
  across tangent neighbours (`Chain::walk`), but its booleans can still leave folds. A
  fallback that "succeeds" is worth checking for tiny faces. `Kernel::fillet` (not
  `fillet_with`) removes slivers narrower than a point under Parasolid rules
  (`without_slivers`, `kernel.rs:892`); `fillet_with` does not.
- **Rolls just before a tangent junction of a chain.** Where a strip's ball crosses the smooth
  edge between two of its faces a little before the vertex (a wall tilted to that edge), the
  strip rolls onto the next edge's faces for that stretch. Fitted apart, that piece was a
  sliver (0.03 to 0.2 mm² for a 1 mm round) on the next strip's surface. `hand_over_rolls`
  (`fillet.rs`) leaves the piece out and starts the next edge's strip at the roll (its spine run
  straight on past the vertex); the roll ends then pair the ball's contacts with the strip's
  faces by position, as the two strips may list the faces in either order. `merge_strips`
  (`blend.rs`) then merges any new faces still on one surface after a local fillet, the
  merged face naming both strips.
- **Slight turns round a concave edge's end.** Convex strips meeting at an angle round the end
  of a concave edge get the rolling ball's three-sided corner (`TriCorner`), the ball swinging
  round the edge's end. Below `SLIGHT_TURN` (0.1 rad) that corner would be a sliver r × the turn
  wide, so the strips mitre there instead, off the swing by r (1 − cos(turn / 2)). (Onshape
  folds the swing into its B-spline strip; ours are exact tori and cylinders, so it can't.)
- **Open chains ending at kinks.** *(guess)* A chain stops where tangents differ by more than
  `TANGENT_ANGLE` (0.1 degrees), so a chain through a 7 degree kink ends there
  (`blend_regressions.rs:272`). In the tool path an open chain's end is extended past by two
  sizes and cut by the end face, unless the chain "runs on smoothly" into an unpicked edge
  (`continues_smoothly`), where it stops square. The chamfer path in our layer takes the chain
  as given. A fillet ending at a kink on a chain therefore gets a free or square end there.
  A fold left by an earlier blend also stops a chain: its short edge doubles back, so
  `edge_convex` finds it concave and the convexity rule refuses it (MM10's rims stopped so
  before the fix above). An open chain whose ends land on such folds can't be capped either
  ("a fillet end that doesn't cross an edge round its vertex", then "the boolean left an open
  shell" from the blend tool).

### Known refusals in tests

`#[ignore]` tests that mark a case the kernel refuses or builds differently:

- `springrep_blends.rs:378`: a strip that should die into a hub's wall where it enters
  another wall while its rail stays on its face: "no end trims a strip where it enters another
  wall while its rail stays on its face".
- `springrep_blends.rs:429`: a fillet wider than its ledge: cadrs grows the ledge out to the
  rail under it (a convention difference, a lip past the disc).
- `springrep_blends.rs:460`: "cadrs has no cliff for an open strip whose rail is off its face
  along the whole edge (the ledge 2 wide under a fillet of 3)"; refused.
- `springrep_fillets_over_rounds.rs:502`: a convention (cadrs rolls the ball round the sharp
  edge in a horn torus where springrep crosses the coves in a crease).
- `springrep_rolling_blends.rs` (four tests): the rolling-ball blend is fitted to 1e-6 of the
  part's size, springrep's holds 1e-8.
- `issue_reports.rs:1853`: a seam leaves a piece shorter than the fillet's end runs back over,
  and the pieces (B-splines) are not joined.
- `tests/blend_refusals.rs`: tangent faces are refused as `TangentFaces`; a chamfer angle as
  wide as its faces is `AngleTooWide`; a chamfer of a knife edge cuts its tip off.

## 9. Debugging a failing fillet

Switches are read once per process (`env_flag!`, `native/mod.rs:21`), so set them before the
process starts.

| Variable | Effect |
|---|---|
| `CADRS_FILLET_DEBUG=1` | The local fillet's progress on stderr, with milliseconds since start: strips per edge, vertex decisions, ends, which `trim` try failed (`debug`, `fillet.rs:90`), ball solves used |
| `CADRS_BLEND_DEBUG=1` | The blend tool: per edge convexity and faces, chain stations (`chain stations (...)`), face changes, volume check ("blend: volume a -> b; tools cut x, fill y"), and "local fillet: <error>; falling back to the blend tool" |
| `CADRS_DUMP_DIR=<dir>` | `fillet`, `fillet_with`, `chamfer`, `chamfer_with`, `chamfer_distances`, `fillet_variable*`, `chamfer_variable` write `<op>-NNN.body` (exact bytes) and `<op>-NNN.txt` (parameters) there before running, and print the outcome and time. A failed `Tracked::apply` writes `tracked-target` and `tracked-tool` |
| `CADRS_BOOL_DEBUG=1`, `CADRS_DEBUG_NO_RETRY=1`, `CADRS_DUMP_BOOLEANS=1` | The tool path's boolean: intersections, the first run's failure without retries, every boolean's input |
| `CADRS_PROFILE=1` | Phases of each boolean; the local blend also reports `plan`, `strips`, `trim` timings through `Prof` |
| `CADRS_NO_LOCAL_FILLET=1` | Skip the local fillet and chamfer; go to the tool (a switch that **changes results**) |
| `CADRS_LOCAL_FILLET_ONLY=1` | Never use the tool; a local failure is the result |
| `CADRS_NO_RIM_BLEND=1` | Skip the rim closed forms |

To find which stage failed:

1. Run with `CADRS_FILLET_DEBUG=1 CADRS_BLEND_DEBUG=1`. Read the first "falling back" line: it
   carries the local error, which is the stage that gave up first. A tool failure afterwards
   names it as "(after the local fillet: ...)".
2. `CADRS_LOCAL_FILLET_ONLY=1` returns the local error alone. `CADRS_NO_LOCAL_FILLET=1` the
   tool's alone.
3. For a corner or end failure, `vertex {v}: {n} picked ends` and the `End` decisions are in the
   debug lines.

Replay from a dump:

```sh
CADRS_DUMP_DIR=/tmp/dumps <your run>        # writes fillet-000.body, fillet-000.txt, ...
CADRS_REPRO_FILLET=/tmp/dumps/fillet-000.body CADRS_REPRO_EDGES=9,12 CADRS_REPRO_RADIUS=1 \
  cargo test -r -p cadrs_kernel --test kernel native_debug::debug_repro_fillet -- --nocapture
CADRS_REPRO_CHAMFER=/tmp/dumps/chamfer-000.body CADRS_REPRO_EDGES=9,12 CADRS_REPRO_D=1 \
  cargo test -r -p cadrs_kernel --test kernel native_debug::debug_repro_chamfer -- --ignored --nocapture
CADRS_REPLAY=/tmp/dumps/fillet-000 \
  cargo test -r -p cadrs_kernel --test kernel scratch_dump_replay::replay_dump -- --ignored --nocapture
```

- `debug_repro_fillet` (`tests/native_debug.rs:2018`) takes the edge numbers (the ids in the
  dump's `.txt`), `CADRS_REPRO_RADIUS` or `CADRS_REPRO_WIDTH`, runs `fillet_with`, and prints the
  volume removed (exact and from a mesh) and each face's volume term. It returns at once when
  `CADRS_REPRO_FILLET` is unset, so it passes in a normal run.
- `debug_repro_chamfer` (ignored) takes `CADRS_REPRO_D`, and `CADRS_REPRO_D2` for two distances.
  `list_chamfer_faces` lists the faces (kind, area, normal, centre) from the same variables.
- `replay_dump` (`tests/scratch_dump_replay.rs`, ignored, marked scratch) reads `<stem>.body`
  and `<stem>.txt` and parses `EdgeId(n)` and a `radius ` word, so it fits dumps written by
  `Kernel::fillet`; a `fillet_with` dump's text has `Radius(r)` in the `FilletSpec` Debug
  form instead *(guess from the code: the `"radius "` split would find no match)*.
- To read a dumped body: `bodyio::read`.
- Our layer (`RustKernel/src/cad.rs`) calls `fillet_with` and `chamfer_with`, so the dumps are
  `fillet-NNN` and `chamfer-NNN` with the `edges [EdgeId(..), ..]` list in kernel numbering
  (not the caller-visible numbering `ops::picked` maps back to).

Do not run kernel tests with the dump variable set in CI: `tools/kernel_gate.sh` and CI run with
no switch set (README).

## 10. Tests that pin behaviour

| File | Pins |
|---|---|
| `tests/blend_refusals.rs` | Tangent faces refused as `TangentFaces`; a chamfer angle too wide; a knife edge |
| `tests/blend_regressions.rs` (115 tests) | Real documents' fillets and chamfers: tangent chains stop at kinks and skip smooth edges, end handling, shell openings, lofted wall rims |
| `tests/fillet_corners.rs` | Three radii at a corner, a narrow face the ball bridges, a top loop past its corner rounds, convex fillets round a concave one, closed forms |
| `tests/fillet_full_round.rs` | Faces consumed whole by two fillets, full rounds meeting at a corner |
| `tests/blends_past_ball.rs` | Conic, G2, face-to-face, set-back corners; `faces_meeting_within_the_tangent_angle_are_too_flat_to_round` |
| `tests/variable_fillet.rs` | Variable-radius laws, closed edges, smooth transitions along a tangent chain |
| `tests/springrep_blends.rs`, `springrep_rolling_blends.rs`, `springrep_creased_rounds.rs`, `springrep_fillets_over_rounds.rs`, `springrep_narrow_strip.rs` | Ports of springrep's tests, some ignored (section 8) |
| `tests/chamfer_generated.rs`, `chamfer_past_fillet.rs` | Chamfer sets and chamfers across fillets |

## 11. Summary of the main constants

| Name | Value | Where |
|---|---|---|
| `TANGENT_ANGLE` | 0.1 degrees | `lib.rs:2012` |
| `BALL_SOLVES` | 1,000,000 | `fillet.rs:107` |
| `TRACE_STEP`, `TRACE_STEPS` | 0.25 radius; 8 to 64 steps | `fillet.rs:76-78` |
| `SMOOTH_DEPTH` | 32 faces | `fillet.rs:87` |
| `ACROSS` | 16 points across a strip for a cut fit | `fillet.rs:82` |
| `HAIR` | 1e-4 of the radius (plus one) | `fillet.rs:69` |
| `TOOL_MARGIN` | 1e-3 mm | `blend.rs:32` |
| closed-form fit | `0.1 * REL_CONFUSION * (1 + size)` | `local_blend_as_is` |
| `SMALL_MODEL`, `WORKING_SIZE` | 0.25 mm, 64 | `boolean.rs:1470-1472` |
