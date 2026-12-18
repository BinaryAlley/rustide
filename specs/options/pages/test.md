# Options: Test

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/visualstudio/test/test-explorer-faq,
https://learn.microsoft.com/en-us/visualstudio/test/configure-unit-tests-by-using-a-dot-runsettings-file,
https://learn.microsoft.com/en-us/visualstudio/test/remote-testing.

## Summary

The section Test holds how tests are found and run. This file is a catalog: it records what the captured pages contain
and what Rustide should do with each. It decides no behavior beyond that. Each page is built in a round of its own,
which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** keep, because running tests is part of every IDE.

## Requirements

### Test > General

**Proposal:** keep.

- **OPTTEST-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Test Discovery | Discover tests in real time from C# and Visual Basic .NET source files | check box | on | — | — | not decided |
  | Test Run | (Experimental) Enable Hot Reloaded test runs for C# and VB test projects targeting .NET 6 and higher | check box | off | — | — | not decided |
  | Test Run | Show test in Test Explorer when test run is started | check box | off | — | — | not decided |
  | Test Run | Stop Run Until Failure after, unit "iterations" | number | 1000 | — | running a test again and again until it fails ends after this many times | not decided |
  | Configure Run Settings | Auto Detect runsettings Files | check box | on | — | uses a .runsettings file it finds with the solution | not decided |
  | Configure Run Settings | a link to the manual | link | — | — | — | — |
  | Sound Notification | Play a sound when tests finish running | check box | off | — | — | not decided |
  | Sound Notification | Configure Sounds | button, at the right end of the row | — | opens the system's sound settings (inferred; not captured) | — | not decided |
  | Sound Notification | a link to the manual | link | — | — | — | — |
  | Logging | Logging level | list | Informational (Default) | the list was not captured open | how much is written to the tests' output | not decided |
  | Remote Testing | Automatically install test runtime prerequisites on remote environments | check box | off | — | — | not decided |
  | Remote Testing | a link to the manual | link | — | — | — | — |

  The capture ends directly below the frame Remote Testing; that nothing follows is inferred.

  Finding tests as one types must not run their code (proposal). Installing programs on another computer is for the user
  only (OPTIONS-081, proposal).

  Three options of [web-performance-test-tools.md](web-performance-test-tools.md) belong on this page (OPTWEBPERF-001).

### Test > (a second page)

Left out: extension.

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
