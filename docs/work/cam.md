# CAM work list

Checked against `8b5a9793` (2026-12-09). "Journey N" is `docs/user-journeys.md`'s. A CAM program's
link to an organization's machine and job is in [social.md](social.md).

### ◐ Tool library, setup sheets and remaining stock, held against what a programmer expects
They exist (`cadrs_cam::tool::ToolLibrary`, `cadrs_cam::feeds`, `cadrs_core::cam::sheet`,
`cadrs_cam::dexel::TriDexel::compare`); no check of them against journey 5 is recorded, so what
is missing is unknown (not verified).

- **Wanted:** cutters, holders, stick-out, feeds and speeds by material; a setup sheet with
  tools, offsets and a picture of the fixture; remaining stock compared with the model (journey 5
  steps 2, 5 and 6).

### ☐ Verify's stock is redrawn ten times a second while the tool moves every frame
Play a facing toolpath in Verify with a still pointer: the tool glides, the cut stock under it
steps (`preview::sync_stock_mesh` rebuilds the height map's mesh at most every 0.1 s).

- **Wanted:** the stock follows the tool at the frame rate, or near enough that it isn't seen.
- **Done when:** a windowed run of issue #655's file plays smoothly, by eye and by
  `CADRS_SLOW_FRAMES`.
- **Known:** issue #655's stutter was the app sleeping between inputs (a preview asked for no
  frames, so it played at 4 a second with a still pointer); that is fixed, and this is what is
  left of it. Not watched in a window: the fix was made with no GPU. The mesh is up to 600 × 600
  vertices, rebuilt whole.
