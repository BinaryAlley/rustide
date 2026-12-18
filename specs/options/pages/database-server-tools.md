# Options: Database Server Tools

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). No public documentation of these pages
was found.

## Summary

This section, whose captured name is that of a database server product, holds the settings of an editor for SQL that can
run what is written, of the comparison of data, and of database projects. This file is a catalog: it records what the
captured pages contain and what Rustide should do with each. It decides no behavior beyond that. Each page is built in a
round of its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it. On pages captured as a grid of names and values, the kind is the one Rustide would use for the
value ("grid" in brackets says so), the group is the grid's category, and an asterisk after a value means that it is
bold, which such grids use for values that differ from the default (inferred).

**Proposal:** make general: the SQL editor and the comparison of data, for the databases of any vendor, as groups of one
section, Database Tools ([database-tools.md](database-tools.md)), which is in the tree in red until Rustide has database
tools; they come late (operator, 2026-12-18).

## Requirements

### Database Server Tools > General

**Proposal:** leave out, because it is about the projects of one database server.

- **OPTDBSERVER-001** (stage: none) — The page limits how many errors a database project reports and how large a
  database model may get, and shows a window with that product's running operations.

### Database Server Tools > SQL Editor > General

**Proposal:** make general.

- **OPTDBSERVER-002** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Prompt to save unsaved SQL query windows on close. | check box | on | — | — | not decided; documents ask when they are closed, see [../../shell/question-dialog.md](../../shell/question-dialog.md) |
  | none | Reset to Default | button | — | puts the page back to its defaults (inferred) | — | not decided |

  All pages of this group down to Results To Text have the button "Reset to Default" in the lower right corner; it is
  not repeated below. Its name is ours; the captured group is named after one vendor's dialect.

### Database Server Tools > SQL Editor > Query Execution > General

**Proposal:** make general; leave out the mode of one command line tool.

- **OPTDBSERVER-003** (stage: its own round) — In general form the page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Most rows a query returns (captured with the server's statement as its label) | number with arrows (new) | 0 | 0 stands for all rows (inferred) | — | not decided |
  | none | Largest size of a text value, unit "bytes" (as above) | number with arrows (new) | 2147483647 | — | — | not decided |
  | none | Execution time-out:, unit "seconds" | number with arrows (new) | 0 | 0 waits without limit (capture) | — | not decided |

### Database Server Tools > SQL Editor > Query Execution > Advanced

**Proposal:** make general: what most databases have; the rest are switches of one server.

- **OPTDBSERVER-004** (stage: its own round) — In general form the page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Transaction isolation level: | list | READ COMMITTED | the list was not captured open | — | not decided |
  | none | Lock time-out:, unit "milliseconds" | number with arrows (new) | -1 | — | — | not decided |
  | none | Disconnect after the query executes | check box | off | — | — | not decided |

  Left out of the proposal: eight check boxes that send a statement of the server each, a priority for deadlocks, a
  limit for costly queries and the headers of the provider's messages.

### Database Server Tools > SQL Editor > Query Execution > ANSI

**Proposal:** leave out, because its eight switches are statements of one database server.

- **OPTDBSERVER-005** (stage: none) — The page chooses which parts of an old SQL standard that server follows.

### Database Server Tools > SQL Editor > Query Results > General

**Proposal:** make general.

- **OPTDBSERVER-006** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Default destination for results: | list | Results to grids | a line above names the choices: grid, text or file | — | not decided |
  | none | Default location for saving query results: | text box with a "..." button | the user's documents folder | — | — | not decided |
  | none | Play the system's default beep when a query batch completes | check box | off | — | — | not decided |

### Database Server Tools > SQL Editor > Query Results > Results To Grid

**Proposal:** make general.

- **OPTDBSERVER-007** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Include the query in the result set | check box | off | — | — | not decided |
  | none | Include column headers when copying or saving the results | check box | off | — | — | not decided |
  | none | Quote strings containing list separators when saving .csv results | check box | off | — | — | not decided |
  | none | Discard results after execution | check box | off | — | — | not decided |
  | none | Collapse results pane after query executes | check box | off | — | — | not decided |
  | none | ↳ Switch focus to results pane | check box | off, disabled | depends on the one above | — | not decided |
  | Maximum Characters Retrieved | Non XML data: | number with arrows (new) | 65535 | — | — | not decided |
  | Maximum Characters Retrieved | XML data: | list | 2 MB | the list was not captured open | — | not decided |

### Database Server Tools > SQL Editor > Query Results > Results To Text

**Proposal:** make general.

- **OPTDBSERVER-008** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Output format: | list | Column aligned | the list was not captured open | — | not decided |
  | none | ↳ Custom delimiter: | text box | empty, disabled | depends on another output format (inferred) | — | not decided |
  | none | Include column headers in the result set | check box | on | — | — | not decided |
  | none | Include the query in the result set | check box | off | — | — | not decided |
  | none | Scroll as results are received | check box | on | — | — | not decided |
  | none | Right align numeric values | check box | off | — | — | not decided |
  | none | Discard results after query executes | check box | off | — | — | not decided |
  | none | Collapse results pane after query executes | check box | off | — | — | not decided |
  | none | ↳ Switch focus to results pane | check box | off, disabled | depends on the one above | — | not decided |
  | none | Maximum number of characters displayed in each column: | number with arrows (new) | 256 | — | — | not decided |

### Database Server Tools > SQL Editor > Editor Tab and Status Bar

**Proposal:** make general; the background color comes from the theme.

- **OPTDBSERVER-009** (stage: its own round) — The page is a grid:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Status Bar Color | Background color | color (grid, new) | the system's control color * | — | color of the bar below the query | left out of the proposal: colors are theme tokens (AGENTS.md rule 23) |
  | Status Bar Content | Display Execution Time | list (grid) | Elapsed * | the list was not captured open | — | not decided |
  | Status Bar Content | Include database name | check box (grid) | on * | — | — | not decided |
  | Status Bar Content | Include login name | check box (grid) | on * | — | — | not decided |
  | Status Bar Content | Include row count | check box (grid) | on * | — | — | not decided |
  | Status Bar Content | Include server name | check box (grid) | on * | — | — | not decided |
  | Tab Text | Include database name | check box (grid) | off * | — | — | not decided |
  | Tab Text | Include file name | check box (grid) | on * | — | — | not decided |
  | Tab Text | Include login name | check box (grid) | off * | — | — | not decided |
  | Tab Text | Include server name | check box (grid) | off * | — | — | not decided |

  All values are bold here, so the asterisk says nothing.

### Database Server Tools > Data Compare

**Proposal:** make general: comparing and matching the data of two databases.

- **OPTDBSERVER-010** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Disable foreign keys | check box | on | — | — | not decided |
  | none | Disable triggers | check box | off | — | — | not decided |
  | none | Drop primary keys, indexes, and unique constraints | check box | off | — | — | not decided |
  | none | Include timestamp columns | check box | on | — | — | not decided |
  | none | Do not use transactions | check box | off | — | — | not decided |
  | none | Trim trailing spaces | check box | off | — | — | not decided |
  | none | Maximum number of characters to display for binary data: | number with arrows (new) | 65535 | — | — | not decided |
  | none | Use Defaults | button | — | puts the page back to its defaults (inferred) | — | not decided |

  The first three and the fifth decide how much can go wrong when a database is changed, so they are for the user only
  (OPTIONS-081, proposal).

### Database Server Tools > Online Editing

**Proposal:** leave out, because it is about the system database and the scripts of one server.

- **OPTDBSERVER-011** (stage: none) — The page holds whether names of that server's system objects are resolved, and
  whether scripts with transactions are included.

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Number with arrows | Query Execution, Query Results, Data Compare (0207, 0208, 0211, 0212, 0214) | as in [text-editor-xaml.md](text-editor-xaml.md); 53 to 472 px wide, with a unit after it on some pages |
| Color | Editor Tab and Status Bar (0213) | a 20 × 16 px field in the color, with a black line around it, and the color's name after it |
| Button for the whole page | (0206 to 0212, 0214) | an ordinary button in the lower right corner of the page area, "Reset to Default" or "Use Defaults" |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
