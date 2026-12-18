# Options: Web Performance Test Tools

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). No public documentation of the page was
found.

## Summary

The section Web Performance Test Tools has one page, for a kind of test project that records and replays requests to a
web site. This file is a catalog: it records what the captured pages contain and what Rustide should do with each. It
decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into requirements of
its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** make general: no section of its own, because that kind of project belongs to one product; three options
that concern all tests move to Test > General ([test.md](test.md), OPTIONS-036).

## Requirements

### Web Performance Test Tools > Test Execution

**Proposal:** make general: move to Test > General.

- **OPTWEBPERF-001** (stage: its own round) — These settings make sense for all tests:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Performance | Keep test execution engine running between test runs | check box | on | — | — | not decided |
  | Test Results Management | Limit number of old Test Results to: | number with arrows (new) | 25 | — | — | not decided |
  | Test Results Management | Double-clicking a Failed or Inconclusive unit test result displays the point of failure in the test | check box | off | — | — | not decided |

  Left out of the proposal: the root folder of the web application under test, a text box with "Browse...", empty in the
  capture.

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Number with arrows | Test Execution (0226) | as in [text-editor-xaml.md](text-editor-xaml.md); 82 px wide |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
