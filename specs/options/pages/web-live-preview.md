# Options: Web Live Preview

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/aspnet/core/client-side/using-browserlink.

## Summary

The section Web Live Preview has one page, about a view of a web page that is updated while one edits, and about the
connection with browsers that show the running project. This file is a catalog: it records what the captured pages
contain and what Rustide should do with each. It decides no behavior beyond that. Each page is built in a round of its
own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide would use for the
value ("grid" in brackets says so), the group is the grid's category, and an asterisk after a value means that it is
bold, which such grids use for values that differ from the default (inferred).

**Proposal:** keep, because it serves web projects of .NET and belongs to no service.

## Requirements

### Web Live Preview > General

**Proposal:** keep.

- **OPTLIVE-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Accessibility | Selection color | color (grid, new) | Black | — | — | not decided |
  | Accessibility | Selection tag text color | color (grid, new) | White | — | — | not decided |
  | Accessibility | Text highlight color | color (grid, new) | Red | — | — | not decided |
  | Accessibility | Use theme colors for selection | check box (grid) | on | the first two probably count only while it is off (inferred) | — | not decided |
  | Linked Browsers | CSS Hot Reload enabled | check box (grid) | on * | counts only while linked browsers are enabled (inferred) | connected browsers are refreshed when a style sheet changes | the same choice as row 4 of STARTBAR-031 |
  | Linked Browsers | Enabled | check box (grid) | off * | — | connects the running project with the browsers that show it | the same choice as row 3 of STARTBAR-031 |
  | Web Live Preview | Allowed external domains during design | list to edit (grid, new) | none | the value reads "0 external domains allowed"; how it is edited was not captured | — | not decided |
  | Web Live Preview | Show notification when external resources are blocked | check box (grid) | on | — | — | not decided |

  "Linked Browsers" is our name (docs/feature-names.md). The values seen are those of the captured toolbar list.

  The allowed domains decide what the preview may load from the web, so they are for the user only (OPTIONS-081,
  proposal).

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Color | General (0225) | a field of 20 × 16 px in the color, with a black line around it, and the color's name after it |
| List to edit, inside a grid | General (0225) | the row only shows how many entries there are |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
