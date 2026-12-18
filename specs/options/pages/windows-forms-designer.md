# Options: Windows Forms Designer

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/visualstudio/ide/configure-windows-forms-designer-options and
https://learn.microsoft.com/en-us/visualstudio/data-tools/add-custom-controls-to-the-data-sources-window.

## Summary

The section Windows Forms Designer holds how the visual designer for windows made with Windows Forms behaves, and which
controls it offers for data. This file is a catalog: it records what the captured pages contain and what Rustide should
do with each. It decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into
requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide would use for the
value ("grid" in brackets says so), the group is the grid's category, and an asterisk after a value means that it is
bold, which such grids use for values that differ from the default (inferred).

**Proposal:** keep, as a user interface technology of .NET. It runs only on Windows, and the designer does not exist in
Rustide yet.

## Requirements

### Windows Forms Designer > General

**Proposal:** keep.

- **OPTWINFORMS-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | .NET Core | Connection timeout (sec) | number (grid) | 120 * | at least 120 (documentation) | how long to wait for the designer's process | not decided |
  | .NET Core | Logging Level | list (grid) | Warnings | documentation: None, Informational, Warnings, Errors, Verbose | — | not decided |
  | Code Generation Settings | Capitalize Event Handler Method Names | check box (grid) | off | — | — | not decided |
  | Code Generation Settings | Optimized Code Generation | check box (grid) | on | takes effect after a restart (documentation) | not all controls support it | not decided |
  | High-DPI Support | DPI Scaling Notifications | check box (grid) | on | — | offers a restart at 100% scaling when the designer would look wrong | not decided; Rustide should not need it (proposal) |
  | Layout Settings | Default Grid Cell Size | two numbers (grid, new) | 8, 8 | at most 200, 200 (documentation) | horizontal and vertical distance of the grid | not decided |
  | Layout Settings | Layout Mode | list (grid) | SnapLines | documentation: SnapToGrid, SnapLines | whether controls snap to the grid or to lines of other controls | not decided |
  | Layout Settings | Show Grid | check box (grid) | on | — | — | not decided |
  | Layout Settings | Snap to Grid | check box (grid) | on | — | — | not decided |
  | Object Bound Smart Tag Settings | Automatically Open Smart Tags | check box (grid) | on * | — | opens the small window with a control's tasks when it is placed | not decided |
  | Refactoring | Enable Refactoring on Rename | check box (grid) | on * | — | renaming a control also changes the code that uses it | not decided |
  | Toolbox | Automatically Populate Toolbox | check box (grid) | on | — | adds the controls the solution builds | not decided |

### Windows Forms Designer > Data UI Customization

**Proposal:** keep.

- **OPTWINFORMS-002** (stage: its own round) — The page chooses which controls are offered for a kind of data when it is
  dragged from the Data Sources window into a form:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Data type: | list | String | the types of data, also "[List]" for whole tables and "[Other]" (documentation); the list was not captured open | the rest of the page belongs to it | not decided |
  | none | Associated controls: | checklist (new) | TextBox (default), ComboBox, Label, LinkLabel, ListBox, all on | follows the data type | the controls offered for it | not decided |
  | none | Set Default | button | disabled | disabled for the control that already is the default (inferred) | — | not decided |
  | none | Clear Default | button | — | — | — | not decided |
  | none | a link to the manual about adding one's own controls | link | — | — | — | — |

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Checklist | Data UI Customization (0228) | a framed white list with a check box per entry, rows 18 px apart; the default has "(default)" after its name; buttons of 124 × 25 px at its right |
| Two numbers | General (0227) | one row of the grid with both numbers and a comma; a chevron unfolds it into one row for each |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
