# Options: Coding Suggestions

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/visualstudio/ide/intellicode-visual-studio.

## Summary

This section, whose captured name is a product's, holds suggestions made by a trained model and by watching what the
user repeats. This file is a catalog: it records what the captured pages contain and what Rustide should do with each.
It decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into requirements of
its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** make general: only what watches repeated edits, as "Repeated Edit Suggestions" (docs/feature-names.md). It
needs no model and no service. The rest is left out (operator, 2026-12-18). It is no section, but a group on Text
Editor > C# > Advanced (OPTIONS-034).

## Requirements

### Coding Suggestions > General

**Proposal:** make general: the group "Repeated Edit Suggestions" on Text Editor > C# > Advanced.

- **OPTSUGGEST-001** (stage: its own round) — In general form the page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | General | C# suggestions | check box | off | — | notices an edit the user repeats and offers it at similar places | not decided |
  | General | Use inline tip style | check box | off | — | — | not decided |
  | General | Inline diff views | check box | on | — | — | not decided |
  | General | Show indicator margin | check box | on | — | — | not decided |
  | none | Use defaults | button | — | puts the page back to its defaults (inferred) | — | not decided |

  What the second to fourth mean in detail was not found in the documentation; that they belong to the repeated edits is
  inferred.

  Three further check boxes are left out of the proposal: generating completions, off; moving likely items to the top of
  the completion list, off; and showing examples of how others use a function, on. For the second, COMPLETION-180 and
  its open question are the place to decide.

### Coding Suggestions > Advanced

**Proposal:** leave out, because it is about completing whole lines with a vendor's trained model.

- **OPTSUGGEST-002** (stage: none) — The page holds when such completions show, which keys accept them, and two switches
  for logging.

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
