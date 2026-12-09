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

## The configurable CNC router

`fixtures/cnc_router.cadrs` (`cadrs_core::samples::cnc_router`) is the worked example: one
assembly, "CNC router", whose Configuration panel has four inputs.

| Input | Choices | What it sets |
|---|---|---|
| Table | 600 × 900, 1200 × 1200, 1200 × 2400 | the rails' and planks' length and the beam's width (their studios' Value inputs read `#Table_Y`, `#Table_X + 120 mm`), the right rail's offset, planks 5–8, the part number (CR-0609, CR-1212, CR-1224) |
| Spindle | 1.5 kW, 2.2 kW, 4.5 kW | the Spindle studio's own configuration (diameter, length, SP-15/22/45) |
| Axes | 3-axis, 4-axis, 5-axis | the rotary axis or the trunnion, suppressed otherwise |
| Toolchanger | checkbox | the tool rack |

4. **One machine, every option.** Naledi quotes routers: she picks the table, the spindle,
   the axes and the tool changer.
   *Done when* the model, the part number, the Description ("CNC router 1200 × 2400, 4.5 kW
   spindle, 5-axis") and the bill of materials are that machine's.
5. **An agent sets it up.** An assistant builds such an assembly over MCP.
   *Done when* `set_configuration` takes an assembly's columns, `set_instance_configuration`'s
   `expressions` wires an instance's input to the assembly's variable, `set_properties` writes
   the active configuration's cell, and `get_bom` lists the result.

Tests: `crates/cadrs_core/tests/cnc_router.rs`, the scenario `studio_configure_cnc_router`,
`cadrs_app::mcp_config::tests`. `shots/` are from a live run driven over MCP (software
rendering under Xvfb): the three machines, the panel, its Properties menu, the BOM, and a
shelf kit built from an empty document with the MCP tools alone.
