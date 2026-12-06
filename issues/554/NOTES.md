# #554 Feature improvement: Thread

**Asked:** a Thread feature knows its size and length; a drawing tool should insert that, so the
annotation needn't be built by hand with the Note tool.

1. **The problem.** A thread's designation is retyped into a note, and goes stale when the
   thread changes.
2. **Does it fit.** Yes: drawings made to manufacture from, values read from the model.
3. **The way.** No new tool. The drawing's Hole callout tool already writes a callout from a
   Hole feature's spec (a tapped hole's thread included); it now also takes a circular edge of a
   cylinder a Thread feature is on, modelled or cosmetic:
   - in a hole: `M10x1.50 ↧12.00`;
   - on a shaft: `M10x1.50 x 12.00`, the designation alone when the whole shaft is threaded;
   - left-hand: `M10x1.50-LH` (ISO 965-1);
   - on a Hole feature's hole: the thread joins that hole's callout (its counterbore or
     countersink lines stay).
   Like every hole callout it follows the model: the text changes with the Thread feature.

**How.** `cadrs_core::views::thread_callouts` maps each Thread feature's cylindrical face
(`thread::threaded_face`, found by name so it survives the modelled groove's cut) to a
`HoleInfo`; `ViewModel::threaded` hands it to `annotation::hole_of`, which the tool's pick
filter, the callout's graphics and Update all share.

**Tests.** `cadrs_drawing`: `thread_callouts_name_the_thread_and_its_length`. `cadrs_core`
(`tests/thread.rs`): `a_thread_on_a_shaft_has_a_callout` (no callout before the thread; the same
one from either end of the shaft after), `a_modelled_thread_in_a_hole_has_a_callout`.

**Left out.** A thread class (6g/6H): the Thread feature has none to read.
