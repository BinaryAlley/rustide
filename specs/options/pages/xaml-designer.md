# Options: XAML Designer

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/visualstudio/xaml-tools/creating-a-ui-by-using-xaml-designer-in-visual-studio.

## Summary

The section XAML Designer has one page, about the visual designer for user interfaces written in XAML. This file is a
catalog: it records what the captured pages contain and what Rustide should do with each. It decides no behavior beyond
that. Each page is built in a round of its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** keep, as a user interface technology of .NET. The designer does not exist in Rustide yet.

## Requirements

### XAML Designer > General

**Proposal:** keep.

- **OPTXAMLDESIGN-001** (stage: its own round) — The page holds these settings; all others stand indented below the
  first:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Enable XAML Designer (requires restart) | check box | on | the others depend on it (inferred) | — | not decided |
  | none | ↳ Default document view: | list | Split View | the list was not captured open | whether a file opens as a picture, as text or as both | not decided |
  | none | ↳ Split Orientation: | list | Default | the list was not captured open | — | not decided |
  | none | ↳ Zoom by using: | list | Ctrl + mouse wheel | the list was not captured open | — | not decided |
  | none | ↳ Default Zoom Setting: | list | Fit All | the list was not captured open | — | not decided |
  | none | ↳ Automatically name interactive elements on creation | check box | off | — | — | not decided |
  | none | ↳ Automatically insert layout properties on element creation | check box | on | — | — | not decided |
  | none | ↳ Use quadrant based layout | check box | off | — | — | not decided |
  | none | ↳ Automatically populate toolbox items | check box | on | — | — | not decided |
  | none | ↳ Automatically add sample data on element creation | check box | on | — | — | not decided |
  | none | ↳ Enable designer quick actions | check box | on | — | — | not decided |

  The note after the first label names the product in the capture; Rustide uses the wording of OPTIONS-042.

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
