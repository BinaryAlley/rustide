# Options: Database Tools

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/ssms/menu-help/options-designers-table-and-database-designers-page, about the
same page in another product. No documentation of the other pages was found.

## Summary

The section Database Tools holds how connections to databases are used and how the designers for queries, views, tables
and diagrams behave. This file is a catalog: it records what the captured pages contain and what Rustide should do with
each. It decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into
requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** make general: "Database Tools" for the databases of any vendor, joined with the useful parts of
[database-server-tools.md](database-server-tools.md) into one section, which is in the tree in red until Rustide has
database tools; they come late (operator, 2026-12-18).

## Requirements

### Database Tools > General

**Proposal:** make general; leave out the statements that one database server needs.

- **OPTDATA-001** (stage: its own round) — In general form the page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | View and Table Designers | Warn when changing schema | check box | on | — | — | not decided |
  | Script/Query Execution | Warn when executing a script or query when dropping it on a reference | check box | on | — | — | not decided |

  Two more check boxes, both on, are left out of the proposal: one sends statements of one server before saving, the
  other shows markers in scripts of that server.

### Database Tools > Data Connections

**Proposal:** make general; leave out the name of the local instance of one database server.

- **OPTDATA-002** (stage: its own round) — In general form the page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Connection options | Limit SQL results sent to Output window to: | check box | off | — | — | not decided |
  | Connection options | ↳ (no label), unit "rows" after the box | number | 500, disabled | depends on the one above | — | not decided |

### Database Tools > Query and View Designers

**Proposal:** keep; it works with any database.

- **OPTDATA-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Query and View Designer Options | Cancel long running query: | check box | on | — | — | not decided |
  | same frame | ↳ Cancel after:, unit "seconds" | number | 30 | depends on the one above (inferred) | — | not decided |
  | same frame | Panes shown by default: Diagram; Criteria; SQL; Results | check boxes in two columns | all on | — | — | not decided |
  | same frame | Show system objects | check box | off | — | — | not decided |
  | same frame | Default Query type: | list | Select query | the list was not captured open | — | not decided |
  | same frame | Parameter prefix: | text box | empty | under the line "Parameter Identification for Generic Databases:" | — | not decided |
  | same frame | Parameter suffix: | text box | empty, disabled | why it is disabled is not known; perhaps because the prefix is empty | — | not decided |
  | same frame | Parameter escape character: | text box | \\ | — | — | not decided |

### Database Tools > Table and Database Designers > Table and Diagram Options

**Proposal:** keep; it works with any database.

- **OPTDATA-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Table Options | Override connection string time-out value for table designer updates: | check box | on | — | changing a large table can need more time | not decided |
  | Table Options | ↳ Transaction time-out after:, unit "seconds" | number | 30 | depends on the one above (inferred) | — | not decided |
  | Table Options | Auto generate change scripts | check box | off | — | writes a script with the changes made in the designer | not decided |
  | Table Options | Warn on null primary keys | check box | off | — | — | not decided |
  | Table Options | Warn about difference detection | check box | on | — | lists what others changed in the meantime before saving | not decided |
  | Table Options | Warn about tables affected | check box | on | — | lists the tables a change touches and asks | not decided |
  | Table Options | Prevent saving changes that require table re-creation | check box | on | — | refuses changes for which the table must be built anew, such as a new column in the middle | not decided |
  | Diagram Options | Default table view: | list | Column Names | documentation: Standard, Column Names, Key, Name Only, Custom | what a table shows in a diagram | not decided |
  | Diagram Options | Launch add table dialog on new diagram | check box | on | — | — | not decided |

  The warnings and the last check box of the first group protect data, so they are for the user only (OPTIONS-081,
  proposal).

### Database Tools > Table and Database Designers > Column Options

**Proposal:** make general; the types have to come from the database that is connected.

- **OPTDATA-005** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Column Options | Default column type: | list | nchar | the list was not captured open | — | not decided |
  | Column Options | Default allow null | check box | on | — | — | not decided |
  | Column Attributes (a frame inside) | varchar, char, nchar, nvarchar, varbinary, binary | numbers in a small table (new) | 50, 10, 10, 50, 50, 50 | headings Column Type and Default Length | — | not decided |

  The six types are those of one database server, others have most of them too.

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Numbers in a small table | Column Options (0192) | two columns with headings but without lines: a label and a number box in each row, rows 28 px apart. Rustide can draw it as a group of numbers (proposal) |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
