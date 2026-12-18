# Options: Text Editor > SQL

Observed in: Visual Studio 2022 (version not recorded), Windows; the product draws this dialog light in every theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the options dialog (not kept in the repository). Public documentation, as of
December 2026:
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages,
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-track-your-code-by-customizing-the-scrollbar and
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages-tabs

## Summary

The settings of the editor for SQL scripts. The product has two groups for this: one that belongs to its tools for one
vendor's database server, and one for an old version of that server's SQL dialect. Both have the three pages every
language has; the first adds a page for completion.

Proposal: **make general**: one group "SQL" for scripts of any database; which dialect a script has is decided
elsewhere, such as by its connection or project. The second group adds nothing and goes into it (OPTSQL-005).

This is a catalog: it records what the pages hold, so that the round that builds them needs no new captures. "Seen" is
the value in the operator's installation, which may differ from the product's default. The window, its tree and the
kinds of controls are in [options-window.md](../options-window.md). An empty field means that nothing is known, or that
the label says it all. "None" under "Rustide today" means that no spec covers it.

The pages General, Scroll Bars and Tabs are the same for every language and differ only in their values, so Rustide
registers them by one mechanism from a language's values (AGENTS.md rule 59; decision). A setting that a language does
not offer stays visible and disabled (capture).

The heading on the page Completion List stands beside a line instead of in a frame; OPTIONS-040 says how Rustide draws
it.

The group between the two in the captured tree: left out: extension.

## Requirements

### Text Editor > SQL > General

- **OPTSQL-001** (stage: its own round) — These settings make sense for any database. Settings and values are those of
  the first group (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Statement completion | Auto list members | check box | on |  | Opens the completion list while typing. | none for this language; for C# the COMPLETION specs |
| Statement completion | Hide advanced members | check box | off, disabled | Auto list members; disabled although that is on: the language does not offer it (inferred) | Leaves the less used members out of the list. | none |
| Statement completion | Parameter information | check box | on |  | Shows the parameters of the call being written, the next one in bold. | none |
| Settings | Enable virtual space | check box | off | not while Word wrap is on | The caret can be placed, and text typed, past the end of a line. | only for column carets (EDITOR-116) |
| Settings | Word wrap | check box | off |  | Long lines go on in the next row. | no wrapping yet (text-editor.md, Out of scope) |
| Settings | Show visual glyphs for word wrap | check box | on, disabled | Word wrap | A small arrow marks where a line wraps. | none |
| Settings | Line numbers | check box | on |  |  | always shown (EDITOR-004) |
| Settings | Enable single-click URL navigation | check box | on |  | A click on a web address opens it in the browser. | addresses are only colored (SYNTAX-069); **differs** |
| Settings | Show Quick Info on hover | check box | on |  |  | none |
| Settings | Navigation bar | check box | off, disabled | disabled: the language does not offer it (inferred) | Shows the boxes above the text for going to a type or a member. | DOCWELL-020, for code documents |
| Settings | Automatic brace completion | check box | off, disabled | disabled: the language does not offer it (inferred) | Typing an opening character of a pair also inserts the closing one. | EDITOR-124; which characters pair is so far specified for C# only |
| Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on |  | On, Cut and Copy take the blank line of the caret. Off, Cut removes it but leaves the clipboard as it was. | a line without a selection is always taken (EDITOR-071) |

### Text Editor > SQL > Scroll Bars

- **OPTSQL-002** (stage: its own round) — These settings make sense for any database. Settings and values are those of
  the first group (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| – | Show horizontal scroll bar | check box | on |  |  | EDITOR-039 |
| – | Show vertical scroll bar | check box | on |  |  | EDITOR-036 |
| Display | Show annotations over vertical scroll bar | check box | on |  | Marks on the bar for places in the file. | EDITOR-037 and EDITOR-038 |
| Display | Show changes | check box | on | Show annotations over vertical scroll bar |  | EDITOR-038 |
| Display | Show marks | check box | on | Show annotations over vertical scroll bar | Breakpoints and bookmarks, and found text. | none (EDITOR-038) |
| Display | Show errors | check box | on | Show annotations over vertical scroll bar | Errors, warnings and lesser findings. | none (EDITOR-038) |
| Display | Show caret position | check box | on | Show annotations over vertical scroll bar |  | EDITOR-037 |
| Behavior | Use bar mode for vertical scroll bar | radio button | chosen | one of two | A plain scroll bar with the marks. | always (EDITOR-036) |
| Behavior | Use map mode for vertical scroll bar | radio button | – | one of two | The bar shows the whole file in miniature. | none (text-editor.md, Out of scope) |
| Behavior | Show Preview Tooltip | check box | on, disabled | map mode; bar mode is chosen here | Resting the pointer on the map shows the code there at a larger size. | none |
| Behavior | Source overview: | choice from a list | Medium, disabled | map mode; bar mode is chosen here. List not seen open; public documentation also names Off | How wide the map is. Off hides the miniature. | none |

### Text Editor > SQL > Tabs

- **OPTSQL-003** (stage: its own round) — These settings make sense for any database. Settings and values are those of
  the first group (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Indenting | None | radio button | – | one of three | A new line starts at the left edge. | none |
| Indenting | Block | radio button | chosen | one of three | A new line is indented like the one before. | what Rustide does in a file no language serves (EDITOR-129) |
| Indenting | Smart | radio button | –, disabled | one of three; disabled: the language does not offer it (inferred) | A new line is indented as the code needs it. | C# only (EDITOR-129) |
| Tab | Tab size: | number | 4 | range not seen | Columns from one tab stop to the next. | 4 (EDITOR-030) |
| Tab | Indent size: | number | 4 | range not seen | Columns of one level of indentation. | 4 (EDITOR-030) |
| Tab | Insert spaces | radio button | – | one of two | Indentation is written with spaces only. | set for each document (EDITOR-067, EDITOR-118) |
| Tab | Keep tabs | radio button | chosen | one of two | Indentation is written with tabs, and spaces for the rest. | set for each document (EDITOR-067, EDITOR-118) |
| Tab | a note (our own words): the indentation found in the open file can take precedence; this can be switched off in Text Editor > Advanced | text |  |  |  |  |

### Text Editor > SQL > Completion List

- **OPTSQL-004** (stage: its own round) — The names of the page, of its heading and of the first setting are ours: the
  product's are trademarks or name the dialect (AGENTS.md rule 19; decision). All of it makes sense for any database.
  The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| SQL Completion Settings | Enable completion | check box | on |  | Switches the others on and off (inferred). | none |
| SQL Completion Settings | Underline errors | check box | on | Enable completion |  | none |
| SQL Completion Settings | Outline statements | check box | on | Enable completion |  | none |
| SQL Completion Settings | Maximum script size: | choice from a list | 1 MB | Enable completion (inferred); list not seen open | Larger scripts get no completion (inferred). | none |
| SQL Completion Settings | Casing for built-in function names: | choice from a list | Upper case | Enable completion (inferred); list not seen open. An example stands below the label: DATEADD | How completion writes the names of functions (inferred). | none |

### Text Editor > SQL, the second group

Proposal: **make general**: goes into "SQL"; one old version of one server's dialect needs no group of its own.

- **OPTSQL-005** (stage: its own round) — The product's group for the old dialect has the same pages General, Scroll
  Bars and Tabs with the same values, except that Auto list members and Parameter information are off and disabled there
  (capture). Rustide has no group for it (decision).

## Edge cases

- The same setting in All Languages sets it for every language at once (public documentation).

## Out of scope

- How each setting works in detail; that belongs to the spec of the feature it changes.

## Open questions

1. Is one group "SQL" for all databases right? *Answered (operator, 2026-12-18):* yes; it stays red until Rustide serves
   SQL files.
2. *Answered (2026-12-18):* [options-window.md](../options-window.md) lists one group "SQL" (OPTIONS-034).
