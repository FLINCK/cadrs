# 619: an MCP read right after a change returned a half-rebuilt model

## Cause

The app leaves a command's sketches on parts to regenerate in the background
(`cadrs_core::parts::defer_regeneration`, `ActiveDocument::regenerate_left`), waits 4 ms for
them, and takes them in a later frame (`parts::take_regenerated_sketches`). An MCP call ran on
the document as it was: `set_variable` answered, and the next `get_document`, `list_edges`…
built the features with Sketch 4 still at the old height, hence the phantom Chamfer error, the
wrong volumes and the third part. With the window hidden no frame took the regeneration, so the
state stayed. `rebuild` was right because it regenerates every sketch itself.

## Fix

- `mcp::call` (what `run_calls` now makes): before a call, the sketches still regenerating are
  waited for and put in; during it, the document's commands wait for the sketches they leave
  (`ActiveDocument::wait_for_regeneration`). So `set_variable`/`edit_feature` answer with the
  settled model and every read is of it, window shown or not.
- `awake::keep_awake` counts a regeneration in the background as a reason for frames, so the
  app's own view takes it without waiting for input.

## Left

- Frames while the window is hidden are the Bevy fork's winit runner's; not touched. A client no
  longer depends on them.
- No "rebuild pending" field: nothing is pending when a call answers.
- The top bar's document name after `create_document`/`open_document` over MCP: not reproduced
  here (no window), not changed.
- An MCP call now holds the main thread while a slow regeneration finishes, as an undo or a save
  already does.
