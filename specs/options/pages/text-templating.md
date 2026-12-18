# Options: Text Templating

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/visualstudio/modeling/code-generation-and-t4-text-templates and
https://learn.microsoft.com/en-us/visualstudio/modeling/security-of-text-templates.

## Summary

The section Text Templating has one page with one setting, about templates (.tt files) that produce code or other text
when they are run. This file is a catalog: it records what the captured pages contain and what Rustide should do with
each. It decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into
requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide would use for the
value ("grid" in brackets says so), the group is the grid's category, and an asterisk after a value means that it is
bold, which such grids use for values that differ from the default (inferred).

**Proposal:** keep, because such templates are common in .NET solutions; it comes when Rustide can run them.

## Requirements

### Text Templating > General

**Proposal:** keep.

- **OPTTEMPLATE-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Security | Show Security Message | check box (grid) | on | — | asks whether a template comes from a source one trusts before it runs | not decided |

  A template can hold any code (documentation). So the question stays on by default, the setting is for the user only
  (OPTIONS-081, proposal), and running a template needs Run Programs when an agent does it (MCPOPTIONS-022, proposal).

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
