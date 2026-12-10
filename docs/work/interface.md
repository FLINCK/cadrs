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
