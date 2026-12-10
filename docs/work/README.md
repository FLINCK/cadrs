# Work lists

What is outstanding, one file per area, kept true by the commits that change it
(`.claude/rules/work-list.md`).

| Area | File |
|---|---|
| Kernel (`cadrs_kernel`) | [kernel.md](kernel.md) |
| The social side (accounts, organizations, shops, quotes, orders, credits, the phone page) | [social.md](social.md) |
| The public network (search, downloads, the seed) | [network.md](network.md) |
| Sketches | [sketch.md](sketch.md) |
| Import (other CAD programs' files) | [import.md](import.md) |
| CAM | [cam.md](cam.md) |
| Drawings | [drawing.md](drawing.md) |
| The one studio (parts, instances and mates in one tab; its node view) | [studio.md](studio.md) |
| The interface (toolbars, preferences, dialogs) | [interface.md](interface.md) |

## Shape of an entry

An entry is a line to scan and, under it, as much of a spec as the work needs.

```markdown
### ☐ Short title
One line: what is wrong or missing, and how to see it.

- **Wanted:** the behaviour when it is done.
- **Done when:** the check: a test's name, a scenario, a measurement.
- **Known:** what is there already, causes traced, constraints, decisions made, each number with
  the commit it was measured at.
- **Open:** questions for the person, with the default in use.
```

- Only the title and the first line are required; a small entry may stay a list item of one line.
- ☐ to do, ◐ partly there. A finished entry is deleted; git keeps the history.
- A spec says what is wanted and what is known, not what was tried.
- A spec longer than about a screen goes in its own file, `docs/work/<area>/<slug>.md`, linked
  from its entry.
- A number without its commit or date is not a measurement.
