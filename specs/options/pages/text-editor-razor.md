# Options: Text Editor > Razor (ASP.NET Core)

Observed in: Visual Studio 2022 (version not recorded), Windows; the product draws this dialog light in every theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the options dialog (not kept in the repository). Public documentation, as of
December 2026:
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages,
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-track-your-code-by-customizing-the-scrollbar and
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages-tabs

## Summary

The settings of the editor for Razor files, which mix HTML and C#: the three pages every language has, and completion,
formatting and the log.

Proposal: **keep**: a web technology of .NET.

This is a catalog: it records what the pages hold, so that the round that builds them needs no new captures. "Seen" is
the value in the operator's installation, which may differ from the product's default. The window, its tree and the
kinds of controls are in [options-window.md](../options-window.md). An empty field means that nothing is known, or that
the label says it all. "None" under "Rustide today" means that no spec covers it.

The pages General, Scroll Bars and Tabs are the same for every language and differ only in their values, so Rustide
registers them by one mechanism from a language's values (AGENTS.md rule 59; decision). A setting that a language does
not offer stays visible and disabled (capture).

The page Advanced is a list with two columns, name and value, under headings that can be collapsed, with a short
description of the selected row in an area below (capture). Each row is one of the kinds the window already has
(OPTIONS-041): True/False or On/Off is a check box, a choice a drop-down list, the rest a number or a text box, with the
text of the area below as its description. So Rustide draws it as an ordinary page with one frame for each heading
(OPTIONS-040; decision). The table says what stands in the list.

All values of this list are drawn in bold, so whether they are the defaults is not known.

## Requirements

### Text Editor > Razor (ASP.NET Core) > General

- **OPTRAZOR-001** (stage: its own round) — The page has these settings, from top to bottom (capture).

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
| Settings | Automatic brace completion | check box | on |  | Typing an opening character of a pair also inserts the closing one. | EDITOR-124; which characters pair is so far specified for C# only |
| Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on |  | On, Cut and Copy take the blank line of the caret. Off, Cut removes it but leaves the clipboard as it was. | a line without a selection is always taken (EDITOR-071) |

### Text Editor > Razor (ASP.NET Core) > Scroll Bars

- **OPTRAZOR-002** (stage: its own round) — The page has these settings, from top to bottom (capture).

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

### Text Editor > Razor (ASP.NET Core) > Tabs

- **OPTRAZOR-003** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Indenting | None | radio button | – | one of three | A new line starts at the left edge. | none |
| Indenting | Block | radio button | – | one of three | A new line is indented like the one before. | what Rustide does in a file no language serves (EDITOR-129) |
| Indenting | Smart | radio button | chosen | one of three | A new line is indented as the code needs it. | C# only (EDITOR-129); **differs** |
| Tab | Tab size: | number | 4 | range not seen | Columns from one tab stop to the next. | 4 (EDITOR-030) |
| Tab | Indent size: | number | 4 | range not seen | Columns of one level of indentation. | 4 (EDITOR-030) |
| Tab | Insert spaces | radio button | chosen | one of two | Indentation is written with spaces only. | set for each document (EDITOR-067, EDITOR-118) |
| Tab | Keep tabs | radio button | – | one of two | Indentation is written with tabs, and spaces for the rest. | set for each document (EDITOR-067, EDITOR-118) |
| Tab | a note (our own words): the indentation found in the open file can take precedence; this can be switched off in Text Editor > Advanced | text |  |  |  |  |

### Text Editor > Razor (ASP.NET Core) > Advanced

- **OPTRAZOR-004** (stage: its own round) — The list has these rows, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Completion | Auto insert attribute quotes | list row, True/False | True |  | Completing an attribute adds its quotation marks. | none |
| Completion | Commit elements with space | list row, True/False | True |  |  | none |
| Completion | Included Snippets | list row, choice | All | list not seen open |  | none |
| Formatting | Background for C# code | list row, True/False | False |  |  | none |
| Formatting | Code/functions block open brace on next line | list row, True/False | False |  |  | none |
| Formatting | Format on paste | list row, True/False | True |  |  | none |
| Formatting | Format on type | list row, True/False | True |  |  | none |
| Other | Output Window Log Level | list row, choice | Warning | list not seen open |  | none; an output of its own is registered as OUTPUT-010 says |
| Typing | Auto insert closing tag | list row, True/False | True |  |  | none |

## Edge cases

- The same setting in All Languages sets it for every language at once (public documentation).

## Out of scope

- How each setting works in detail; that belongs to the spec of the feature it changes.
