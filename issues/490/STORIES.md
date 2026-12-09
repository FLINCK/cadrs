# #490 Assembly configurations: user stories

The issue asks for three things. Two were built with the one-studio model (PR #543): an input
suppresses an instance or a mate, drives a mate's offset, and picks an instance's configuration.
The third, properties for a correct BOM, is what these stories cover.

1. **A part number per variant.** Thandi's Gearbox studio has a Ratio list (5:1, 10:1, 20:1).
   Each ratio is sold under its own part number and description. In the Configuration panel she
   picks Properties ▸ Part number and types a number in each configuration's cell.
   *Done when* the Gearbox's Properties and its BOM's top-level row show the number of the
   configuration shown.
2. **The parent's BOM tells variants apart.** A conveyor places a 5:1 and a 20:1 Gearbox.
   *Done when* its BOM has two Gearbox rows, each with its own part number and its
   configuration's name in the Configuration column, and a Description of `Gearbox {Ratio}`
   reads "Gearbox 20:1" on the second.
3. **Editing where it is listed.** Sipho, buying parts from the conveyor's BOM, corrects the
   20:1 Gearbox's part number in its row.
   *Done when* the edit lands in the 20:1 cell of the Gearbox's table (before: an error, the
   row's assembly was not found), the 5:1 row keeps its number, and undo takes it back. A
   property with no column (Vendor) is the Gearbox's in every configuration.

Tests: `crates/cadrs_core/tests/assembly_configuration.rs` (one per story), and the scenario
`studio_configure_properties` for the panel.
