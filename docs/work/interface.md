# The interface

### ☐ Scenarios run a toolbar nobody else has
Every scenario but `toolbar_labels` runs with `cadrs_ui::ToolbarFlat`: every tool at once, as
icons in two rows, with no tabs or groups. People only have the toolbar with tabs.

- **Wanted:** scenarios click tools as a person reaches them (the tool's tab, then the tool or
  its group's menu), and `ToolbarFlat`, `ToolbarRows` and the flat branch of
  `cadrs_ui::toolbar::layout_toolbars` are gone.
- **Done when:** `grep -r ToolbarFlat crates` finds nothing and CI's "Scenarios" job passes.
- **Known:** a scenario asks for the tabs with `toolbar_tabs: true`. A step that clicks a tool
  outside its group's first few, or on another tab, fails there: the tool isn't displayed. The
  group's menu names its items `toolbar-group-menu-<place in the group>`, not by tool.
- **Open:** whether a `Click(ui("draft"))` step should find the tool's tab and menu itself
  (default: yes, in the harness, so the scenarios stay as they are).

### ☐ A studio's toolbar tab is forgotten when the document closes
A studio left on Surface opens on Model after the document is closed and opened again (#627
keeps the tab only while the document is open).

- **Wanted:** each studio opens on the toolbar tab it was last left on, also in a later run.
- **Done when:** a scenario leaves a studio on Surface, reopens the document and reads
  `ExpectValue("toolbar-tab", 1)`.
- **Known:** the tabs are in `cadrs_app::document::ToolbarTab` (`left`, by element), in memory
  alone, like the feature list's split (`FeatureSplit`).
- **Open:** whether it is saved in the document (it then syncs to collaborators) or beside the
  preferences, as the tabs' arrangement is (default: beside the preferences).
