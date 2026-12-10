# #643: a sketch pattern's numbers as variables

## What was wrong

A sketch pattern kept only numbers. Its dialog and the labels on the sketch read what was typed
with no variables at all, so `#n` was refused, and nothing was kept that a changed variable
could be evaluated from again.

## What changed

- `cadrs_sketch`: a pattern keeps the formulas its numbers were typed as
  (`SketchPattern::expressions`, by `PatternField`), set through `SketchOp::SetPatternExpr` (and
  `AddPattern::expressions` for a new one), so each is an undo step like a dimension's. Both are
  left out of a file when empty: documents without them read and write as before.
  `pattern::eval_field` reads a typed number with variables.
- `cadrs_core::variables`: `refresh` evaluates the formulas that name a variable again and
  edits the pattern, `check` reports one that can't be used (an undefined name, a count below
  1), and a variable's uses count them. Renaming or removing a configuration's variable rewrites
  or drops them as it does a dimension's.
- `cadrs_app`: the dialog's count, distance and angle fields and the numbers' editors on the
  sketch read the variables above the sketch, keep a formula that names one, and open on it.

## Decisions

- A count is rounded to a whole number (`#span / #pitch` = 4.8 makes 5), as a typed `4.8`
  already was. Below 1 is refused, as before; a variable that takes it there later is reported
  on the sketch in the feature list and the pattern keeps its count.
- Only a formula that names a variable is kept. `2+1` is still just 3.
- A number dragged, or typed over with a plain number, drops its formula.
- A bare number in a pattern's field is millimetres whatever the workspace's unit, as these
  fields already read it; the formulas are evaluated the same way, so `#pitch + 2` adds 2 mm.

## Not done

- The editor on the sketch does not list the variables when `#` is typed, as a dimension's does.
- The label on the sketch shows the value (`4×`), not the formula.
- No screenshots: this cloud session has no GPU.

## Tests

- `crates/cadrs_core/tests/variables.rs`: `a_sketch_pattern_follows_its_variables` (the failing
  test, committed first).
- `cadrs_sketch::pattern`: `a_pattern_keeps_the_formulas_of_its_numbers`.
- `cadrs_app`: `the_draft_keeps_typed_formulas`, `a_typed_variable_is_kept_with_the_pattern`.
- Scenario `sketch_pattern_variable`.
