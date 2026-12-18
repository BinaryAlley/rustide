# Options: Linux Debugging

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/visualstudio/debugger/debug-dotnet-core-in-wsl-2 and
https://learn.microsoft.com/en-us/visualstudio/containers/container-tools-configure.

## Summary

This section, whose captured name is that of a product, holds how .NET programs are debugged in a Linux system that runs
inside Windows. This file is a catalog: it records what the captured pages contain and what Rustide should do with each.
It decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into requirements of
its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide would use for the
value ("grid" in brackets says so), the group is the grid's category, and an asterisk after a value means that it is
bold, which such grids use for values that differ from the default (inferred).

**Proposal:** make general: "Linux Debugging", for running and debugging .NET programs on a Linux system, whether it
runs inside Windows, in a virtual machine or on another computer reached through [cross-platform.md](cross-platform.md).
On Linux itself the section is not needed. It is in the tree in red until Rustide can do it
(operator, 2026-12-18).

## Requirements

### Linux Debugging > General

**Proposal:** make general, as the section.

- **OPTLINUX-001** (stage: its own round) — The page is a grid; all three settings make sense for any Linux system:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Debugging | Run a service in the Linux system to enable Hot Reload | check box (grid) | on | — | — | not decided |
  | General | Shell Type | list (grid) | <Disabled> | the list was not captured open | — | not decided |
  | General | Trust ASP.NET Core SSL certificate | list (grid) | Prompt me | for containers also Never (documentation) | whether the certificate for local web programs is trusted there | not decided |

  Values "True" are given as "on". The question about the certificate protects the user, so the setting is for the user
  only (OPTIONS-081, proposal).

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
