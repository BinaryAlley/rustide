# Options: Text Editor > F#

Observed in: Visual Studio 2022 (version not recorded), Windows; the product draws this dialog light in every theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the options dialog (not kept in the repository). Public documentation, as of
December 2026:
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages,
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-track-your-code-by-customizing-the-scrollbar,
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages-tabs,
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-csharp-intellisense (completion, described there for C#) and
https://devblogs.microsoft.com/dotnet/f-and-f-tools-update-for-visual-studio-16-9/ (stale results)

## Summary

The settings of the editor for F#: the three pages every language has, and six of its own for hints, fixes, formatting,
completion, speed and the description shown on hovering.

Proposal: **keep**: a language of .NET. One option is to be left out (OPTFSHARP-004).

This is a catalog: it records what the pages hold, so that the round that builds them needs no new captures. "Seen" is
the value in the operator's installation, which may differ from the product's default. The window, its tree and the
kinds of controls are in [options-window.md](../options-window.md). An empty field means that nothing is known, or that
the label says it all. "None" under "Rustide today" means that no spec covers it.

The pages General, Scroll Bars and Tabs are the same for every language and differ only in their values, so Rustide
registers them by one mechanism from a language's values (AGENTS.md rule 59; decision). A setting that a language does
not offer stays visible and disabled (capture).

Most of these settings control the F# tools behind the editor. They only make sense once Rustide serves F#.

## Requirements

### Text Editor > F# > General

- **OPTFSHARP-001** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Statement completion | Auto list members | check box | on |  | Opens the completion list while typing. | none for this language; for C# the COMPLETION specs |
| Statement completion | Hide advanced members | check box | off, disabled | Auto list members; disabled although that is on: the language does not offer it (inferred) | Leaves the less used members out of the list. | none |
| Statement completion | Parameter information | check box | on |  | Shows the parameters of the call being written, the next one in bold. | none |
| Settings | Enable virtual space | check box | off | not while Word wrap is on | The caret can be placed, and text typed, past the end of a line. | only for column carets (EDITOR-116) |
| Settings | Word wrap | check box | off |  | Long lines go on in the next row. | no wrapping yet (text-editor.md, Out of scope) |
| Settings | Show visual glyphs for word wrap | check box | on, disabled | Word wrap | A small arrow marks where a line wraps. | none |
| Settings | Line numbers | check box | on |  |  | always shown (EDITOR-004) |
| Settings | Enable single-click URL navigation | check box | off |  | A click on a web address opens it in the browser. | addresses are only colored (SYNTAX-069) |
| Settings | Show Quick Info on hover | check box | on |  |  | none |
| Settings | Navigation bar | check box | off |  | Shows the boxes above the text for going to a type or a member. | DOCWELL-020, for code documents |
| Settings | Automatic brace completion | check box | on |  | Typing an opening character of a pair also inserts the closing one. | EDITOR-124; which characters pair is so far specified for C# only |
| Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on |  | On, Cut and Copy take the blank line of the caret. Off, Cut removes it but leaves the clipboard as it was. | a line without a selection is always taken (EDITOR-071) |

### Text Editor > F# > Scroll Bars

- **OPTFSHARP-002** (stage: its own round) — The page has these settings, from top to bottom (capture).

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

### Text Editor > F# > Tabs

- **OPTFSHARP-003** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Indenting | None | radio button | – | one of three | A new line starts at the left edge. | none |
| Indenting | Block | radio button | chosen | one of three | A new line is indented like the one before. | what Rustide does in a file no language serves (EDITOR-129) |
| Indenting | Smart | radio button | – | one of three | A new line is indented as the code needs it. | C# only (EDITOR-129) |
| Tab | Tab size: | number | 4 | range not seen | Columns from one tab stop to the next. | 4 (EDITOR-030) |
| Tab | Indent size: | number | 4 | range not seen | Columns of one level of indentation. | 4 (EDITOR-030) |
| Tab | Insert spaces | radio button | chosen | one of two | Indentation is written with spaces only. | set for each document (EDITOR-067, EDITOR-118) |
| Tab | Keep tabs | radio button | – | one of two | Indentation is written with tabs, and spaces for the rest. | set for each document (EDITOR-067, EDITOR-118) |
| Tab | a note (our own words): the indentation found in the open file can take precedence; this can be switched off in Text Editor > Advanced | text |  |  |  |  |

### Text Editor > F# > Advanced

- **OPTFSHARP-004** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Block Structure Guides | Show structure guidelines for F# code | check box | on |  |  | EDITOR-020, for C# |
| Outlining | Show outlining and collapsible nodes for F# code | check box | on |  |  | EDITOR-010, for C# |
| Inline Hints | Display inline type hints (preview) | check box | off |  |  | none |
| Inline Hints | Display return type hints (preview) | check box | off |  |  | none |
| Inline Hints | Display inline parameter name hints (preview) | check box | off |  |  | none |
| Live Buffers | Use live (unsaved) buffers for analysis (restart required) | check box | on |  |  | none |
| Transparent Compiler (experimental) | a warning of three lines (our own words): this way of compiling is unfinished and can crash or give wrong results; the user takes the risk; switching it on also sends performance data | text |  |  |  |  |
| Transparent Compiler (experimental) | Use Transparent Compiler (restart required) | check box | off |  |  | none |
| Transparent Compiler (experimental) | Create new project snapshots from existing ones | check box | off | enabled while the one above is off |  | none |
| Additional performance telemetry (experimental) | Send additional performance telemetry | check box | on |  |  | Proposal: **leave out**, with the last line of the warning above: it reports to the vendor |
| Background analysis | Keep analyzing the entire solution for diagnostics as a low priority background task (requires restart) | check box | off |  |  | none |

### Text Editor > F# > Code Fixes

- **OPTFSHARP-005** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Code Fixes | Simplify names (remove unnecessary qualifiers) | check box | off |  |  | none |
| Code Fixes | Always place open statements at the top level | check box | on |  |  | none |
| Code Fixes | Remove unused open statements | check box | on |  |  | none |
| Code Fixes | Analyze and suggest fixes for unused values | check box | on |  |  | none |
| Code Fixes | Suggest names for unresolved identifiers | check box | on |  |  | none |
| Code Fixes | Remove unnecessary parentheses (experimental, might affect typing performance) | check box | off |  |  | none |

### Text Editor > F# > Formatting

- **OPTFSHARP-006** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| – | Re-format indentation on paste (Experimental) | check box | off |  |  | none |

### Text Editor > F# > Completion List

- **OPTFSHARP-007** (stage: its own round) — The product's name for this page is a trademark; Rustide calls it
  "Completion List", as in docs/feature-names.md (AGENTS.md rule 19; decision). The page has these settings, from top to
  bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Completion Lists | Show completion list after a character is typed | check box | on |  | Off, the list opens only when asked for. | COMPLETION-001, for C#: the same |
| Completion Lists | Show completion list after a character is deleted | check box | off | Show completion list after a character is typed |  | COMPLETION-012, for C#: the same |
| Completion Lists | Show symbols in unopened namespaces | check box | off |  |  | COMPLETION-162, for C#: on; **differs** |
| Completion Lists | Generate default implementation body for overridden method | check box | on |  |  | none |
| Enter key behavior | Never add new line on enter | radio button | chosen | one of three | Enter only takes the selected entry. | COMPLETION-067, for C#: the same |
| Enter key behavior | Only add new line on enter after end of fully typed word | radio button | – | one of three | Enter also starts a new line if the entry was typed in full. | none |
| Enter key behavior | Always add new line on enter | radio button | – | one of three | Enter takes the entry and starts a new line. | none |

### Text Editor > F# > Performance

- **OPTFSHARP-008** (stage: its own round) — The page has these settings, from top to bottom (capture). The heading and
  the label marked as ours hold a trademark in the product.

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| F# Project and Caching Performance Options | Enable in-memory cross project references | check box | on |  |  | none |
| F# Project and Caching Performance Options | Transparent Compiler Cache Factor | number | 100 | indented below the one above; unit and range not seen |  | none |
| F# Project and Caching Performance Options | Enable partial type checking | check box | on |  |  | none |
| Language Feature Performance Options (our name) | Enable stale data for language features (our label) | check box | on |  | Uses the results of an earlier check when the new ones take too long. | none |
| Language Feature Performance Options (our name) | Time until stale results are used (in milliseconds) | number | 2000 | indented below the one above; milliseconds; range not seen |  | none |
| Parallelization (requires restart) | Enable parallel reference resolution | check box | off |  |  | none |
| Find References Performance Options | Enable fast find references & rename (experimental) | check box | on |  |  | none |
| Language service settings (advanced) | Keep all background intermediate resolutions (increases memory usage) | check box | off |  |  | none |
| Language service settings (advanced) | Keep all background symbol uses (increases memory usage) | check box | off |  |  | none |
| Language service settings (advanced) | Keep background symbol keys | check box | on |  |  | none |

### Text Editor > F# > Quick Info

- **OPTFSHARP-009** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Navigation links | Show navigation links as | check box | on |  | Names in the description can be clicked to go to their definition (inferred). | none |
| Navigation links | Solid underline | radio button | chosen | one of three; Show navigation links as |  | none |
| Navigation links | Dot underline | radio button | – | one of three; Show navigation links as |  | none |
| Navigation links | Dash underline | radio button | – | one of three; Show navigation links as |  | none |
| Formatting | Preferred description width in characters | number | empty | characters; range not seen; empty probably means no preference (inferred) |  | none |
| – | Show remarks in Quick Info | check box | on |  |  | none |

## Edge cases

- The same setting in All Languages sets it for every language at once (public documentation).
- Several settings need a restart (OPTIONS-042). For Parallelization the frame's heading says so instead of the label
  (capture).
- The number box for the description width can be empty (capture), which OPTIONS-041 does not provide for.

## Out of scope

- How each setting works in detail; that belongs to the spec of the feature it changes.
