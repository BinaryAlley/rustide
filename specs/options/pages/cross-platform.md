# Options: Cross Platform

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/cpp/linux/connect-to-your-remote-linux-computer and
https://learn.microsoft.com/en-us/visualstudio/test/remote-testing.

## Summary

The section Cross Platform holds connections to other computers, for building, testing and debugging there. This file is
a catalog: it records what the captured pages contain and what Rustide should do with each. It decides no behavior
beyond that. Each page is built in a round of its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** keep, because SSH connections belong to no vendor.

## Requirements

### Cross Platform > Connection Manager

**Proposal:** keep.

- **OPTCROSS-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | a line that says what the page is for | text | — | — | — | — |
  | none | (the connections) | table of connections (new) | left out: private | columns Default (a radio button), Host Name, Port, Username, OS | — | not decided |
  | none | Add | button | — | opens a window for host name, port and how to sign in (documentation); not captured | — | not decided |
  | none | Edit | button | — | not captured | — | not decided |
  | none | Verify | button | — | checks the computer's host key (inferred); not captured | — | not decided |
  | none | Remove | button | — | — | — | not decided |
  | none | a line that says where the connections can be used: building, debugging and projects that build on another computer | text | — | — | — | — |

  Rustide stores no passwords (GITBASE-040) and does not accept unknown host keys by itself (GITBASE-042); both hold
  here too (proposal). The list is for the user only (OPTIONS-081, proposal), and what agents can read of it is a
  question for its round.

### Cross Platform > Logging and Diagnostics

**Proposal:** keep.

- **OPTCROSS-002** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Manage logging for remote connections | Enable logging | check box as a heading | off | the next four depend on it | — | not decided |
  | same frame | Log to a file | check box | on, disabled | — | — | — |
  | same frame | Log file directory | text box with "Browse..." | disabled; a folder in the user's documents | depends on "Log to a file" (inferred) | — | not decided |
  | same frame | Log to the "Cross Platform Logging" pane in the Output window | check box | off, disabled | — | — | not decided; it would be an output of OUTPUT-010 |
  | Manage tool checking for remote machines | Enable tool checking | check box | on | — | — | not decided |

  The log holds every command sent to the other computer and everything it answers (documentation), which can include
  secrets.

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Table of connections | Connection Manager (0186) | a framed list, 676 × 815 px, with a heading row of 21 px and rows of 19 px, the selected one filled; a radio button in the first column; at its right, 10 px away, buttons of 90 × 23 px, 33 px apart |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
- The windows for adding, editing and checking a connection, which were not captured.
