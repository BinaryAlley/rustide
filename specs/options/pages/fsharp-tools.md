# Options: F# Tools

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/dotnet/fsharp/tools/fsharp-interactive/.

## Summary

The section F# Tools has one page, about the interactive window in which F# code is run line by line. This file is a
catalog: it records what the captured pages contain and what Rustide should do with each. It decides no behavior beyond
that. Each page is built in a round of its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide would use for the
value ("grid" in brackets says so), the group is the grid's category, and an asterisk after a value means that it is
bold, which such grids use for values that differ from the default (inferred).

**Proposal:** keep, because F# is a language of .NET; it comes when Rustide supports F#.

## Requirements

### F# Tools > F# Interactive

**Proposal:** keep; leave out the choice that only the old .NET Framework needs.

- **OPTFSHARPTOOLS-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Debugging | Enable script debugging | check box (grid) | off * | — | — | not decided |
  | FSI Preview | Enable preview language features | check box (grid) | off * | — | language features still in development | not decided |
  | Misc | F# Interactive options | text box (grid) | --optimize * | — | arguments for the program that runs the code | not decided |
  | Misc | Shadow copy assemblies | check box (grid) | on * | — | — | not decided |
  | Misc | Use .NET Core Scripting | check box (grid) | on * | — | runs on .NET instead of the old .NET Framework | not decided; in Rustide always on (proposal) |
  | Misc | Use fsiAnyCpu.exe | check box (grid) | on * | — | 32 or 64 bits, for the old .NET Framework | left out of the proposal |

  All values are bold here, so this page probably names no defaults, and the asterisk says nothing.

  The arguments can make the program run other code, so this text is for the user only (OPTIONS-081, proposal).

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
