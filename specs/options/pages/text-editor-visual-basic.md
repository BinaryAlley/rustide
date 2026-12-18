# Options: Text Editor > Visual Basic

Observed in: Visual Studio 2022 (version not recorded), Windows; the product draws this dialog light in every theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the options dialog (not kept in the repository). Public documentation, as of
December 2026:
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages,
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-track-your-code-by-customizing-the-scrollbar,
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages-tabs,
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-basic-visual-basic and
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-csharp-advanced (some options are described there for C#)

## Summary

The settings of the editor for Visual Basic: the three pages every language has, and a long page about analysis,
imports, outlining and hints.

Proposal: **keep**: a language of .NET, which Roslyn covers like C#. Two options are to be left out (OPTVB-004). Whether
Rustide serves Visual Basic at all is question 1.

This is a catalog: it records what the pages hold, so that the round that builds them needs no new captures. "Seen" is
the value in the operator's installation, which may differ from the product's default. The window, its tree and the
kinds of controls are in [options-window.md](../options-window.md). An empty field means that nothing is known, or that
the label says it all. "None" under "Rustide today" means that no spec covers it.

The pages General, Scroll Bars and Tabs are the same for every language and differ only in their values, so Rustide
registers them by one mechanism from a language's values (AGENTS.md rule 59; decision). A setting that a language does
not offer stays visible and disabled (capture).

The other entries of the group, Code Style with General and Naming, and Completion List, are in
[text-editor-visual-basic-code-style.md](text-editor-visual-basic-code-style.md).

Most settings of Advanced are the same as those of C#, so both languages get the page from the same parts (AGENTS.md
rule 59; decision).

## Requirements

### Text Editor > Visual Basic > General

- **OPTVB-001** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Statement completion | Auto list members | check box | on |  | Opens the completion list while typing. | none for this language; for C# the COMPLETION specs |
| Statement completion | Hide advanced members | check box | on | Auto list members | Leaves the less used members out of the list. | none |
| Statement completion | Parameter information | check box | on |  | Shows the parameters of the call being written, the next one in bold. | none |
| Settings | Enable virtual space | check box | off | not while Word wrap is on | The caret can be placed, and text typed, past the end of a line. | only for column carets (EDITOR-116) |
| Settings | Word wrap | check box | off |  | Long lines go on in the next row. | no wrapping yet (text-editor.md, Out of scope) |
| Settings | Show visual glyphs for word wrap | check box | on, disabled | Word wrap | A small arrow marks where a line wraps. | none |
| Settings | Line numbers | check box | on |  |  | always shown (EDITOR-004) |
| Settings | Enable single-click URL navigation | check box | on |  | A click on a web address opens it in the browser. | addresses are only colored (SYNTAX-069); **differs** |
| Settings | Show Quick Info on hover | check box | on |  |  | none |
| Settings | Navigation bar | check box | on |  | Shows the boxes above the text for going to a type or a member. | DOCWELL-020, for code documents |
| Settings | Automatic brace completion | check box | on |  | Typing an opening character of a pair also inserts the closing one. | EDITOR-124; which characters pair is so far specified for C# only |
| Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on |  | On, Cut and Copy take the blank line of the caret. Off, Cut removes it but leaves the clipboard as it was. | a line without a selection is always taken (EDITOR-071) |

### Text Editor > Visual Basic > Scroll Bars

- **OPTVB-002** (stage: its own round) — The page has these settings, from top to bottom (capture).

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

### Text Editor > Visual Basic > Tabs

- **OPTVB-003** (stage: its own round) — The page has these settings, from top to bottom (capture).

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

### Text Editor > Visual Basic > Advanced

- **OPTVB-004** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Analysis | Run background code analysis for: | choice from a list, label above | Current document | public documentation: None, Current document (default), Open documents, Entire solution | Which files the analyzers check all the time. | none |
| Analysis | Show compiler errors and warnings for: | choice from a list, label above | Open documents | list not seen open |  | none |
| Analysis | Display diagnostics inline (experimental) | check box | off |  |  | none |
| Analysis | at the end of the line of code | radio button | chosen | one of two; indented below the one above, but enabled while that is off |  | none |
| Analysis | on the right edge of the editor window | radio button | – | one of two; as above |  | none |
| Analysis | Run code analysis in separate process (requires restart) | check box | on |  |  | always so: the language host is a process of its own (AGENTS.md rule 4). Proposal: **leave out** |
| Analysis | Automatically reload updated analyzers and generators (requires restart) | check box | on | Run code analysis in separate process |  | none |
| Analysis | Show "Remove Unused References" command in Solution Explorer | check box | on |  |  | the row is always in the menus (SECTX-015 and the project's menu) |
| Analysis | Enable file logging for diagnostics (the label also names the folder, one for temporary files) | check box | off |  |  | none |
| Analysis | Skip analyzers for implicitly triggered builds | check box | on |  |  | none |
| Source Generators | Source generator execution (requires restart): | heading of the choice below |  |  |  |  |
| Source Generators | Automatic. Run generators after any change | radio button | – | one of two |  | none |
| Source Generators | Balanced. Run generators after saving or building | radio button | chosen | one of two |  | none |
| Source Generators | Analyze source generated files | check box | off |  |  | none |
| Rename | Rename asynchronously (experimental) | check box | off |  |  | none |
| Rename | Where should the rename UI be shown? | choice from a list, label above | Show UI Inline | list not seen open |  | none |
| Import Directives | Place 'System' directives first when sorting imports | check box | on |  |  | none |
| Import Directives | Separate import directive groups | check box | off |  | Sorting puts an empty line between imports whose names begin differently. | none |
| Import Directives | Suggest imports for types in reference assemblies | check box | on |  |  | none |
| Import Directives | Suggest imports for types in NuGet packages | check box | on |  | Offers to install the package and to add the import. | none |
| Import Directives | Add missing imports on paste | check box | on |  |  | none |
| Highlighting | Highlight references to symbol under cursor | check box | on |  |  | none (text-editor.md, Out of scope) |
| Highlighting | Highlight related keywords under cursor | check box | on |  | For example all keywords of one If block. | none (text-editor.md, Out of scope) |
| Outlining | Enter outlining mode when files open | check box | on |  | Files open with blocks that can be collapsed. | EDITOR-010, for C# |
| Outlining | Collapse #regions on file open | check box | on | Enter outlining mode when files open |  | none; the regions themselves are EDITOR-089 |
| Outlining | Collapse Imports on file open | check box | off | Enter outlining mode when files open |  | none |
| Outlining | Collapse Source Link, Embedded, and Decompiled source to definitions on file open | check box | off | Enter outlining mode when files open |  | none |
| Outlining | Collapse metadata signature files to definitions on file open | check box | on | Enter outlining mode when files open |  | none |
| Outlining | Show procedure line separators | check box | on |  | Draws a line after each type and procedure, after the imports, and after groups of declarations. | none |
| Outlining | Show outlining for declaration level constructs | check box | on |  |  | EDITOR-013, for C# |
| Outlining | Show outlining for code level constructs | check box | on |  |  | none |
| Outlining | Show outlining for comments and preprocessor regions | check box | on |  |  | EDITOR-013, EDITOR-089 and EDITOR-090, for C# |
| Outlining | Collapse #regions when collapsing to definitions | check box | off |  |  | none |
| Fading | Fade out unused imports | check box | on |  |  | none |
| Fading | Fade out unused members | check box | on |  |  | none |
| Block Structure Guides | Show guides for declaration level constructs | check box | on |  |  | EDITOR-020, for C# |
| Block Structure Guides | Show guides for code level constructs | check box | on |  |  | EDITOR-020, for C# |
| Block Structure Guides | Show guides for comments and preprocessor regions | check box | off |  |  | none |
| Comments | Generate XML documentation comments for ''' | check box | on |  | Typing ''' inserts the tags of a documentation comment. | none |
| Comments | Insert ' at the start of new lines when writing ' comments | check box | on |  |  | none |
| Editor Help | Pretty listing (reformatting) of code | check box | on |  | Aligns the code, corrects upper and lower case, and adds what is missing, such as Then. | none |
| Editor Help | Automatic insertion of end constructs | check box | on |  | Enter after the first line of a block adds its end, such as End Sub. | none |
| Editor Help | Automatic insertion of Interface and MustOverride members | check box | on |  | Finishing an Implements or Inherits line adds the members that have to be written. | none |
| Editor Help | Show remarks in Quick Info | check box | on |  |  | none |
| Editor Help | Show preview for rename tracking | check box | on |  |  | none |
| Editor Help | Report invalid placeholders in 'String.Format' calls | check box | on |  |  | none |
| Editor Help | Underline reassigned variables | check box | off |  |  | none |
| Editor Help | Strike out obsolete symbols | check box | on |  |  | none |
| Go to Definition | Navigate to Object Browser for symbols defined in metadata | check box | off |  |  | none |
| Regular Expressions | Colorize regular expressions | check box | on |  |  | SYNTAX-070, for C# |
| Regular Expressions | Report invalid regular expressions | check box | on |  |  | none |
| Regular Expressions | Highlight related components under cursor | check box | on |  |  | none |
| Regular Expressions | Show completion list | check box | on |  |  | none |
| JSON strings | Colorize JSON strings | check box | on |  |  | SYNTAX-071, for C# |
| JSON strings | Report invalid JSON strings | check box | on |  |  | none |
| JSON strings | Highlight related components under cursor | check box | on |  |  | none |
| Editor Color Scheme | no label; only the list | choice from a list | a set of colors named after an older version of the product | list not seen open |  | the theme decides the colors (specs/theme/dark.md). Proposal: **leave out** |
| Implement Interface or Abstract Class | When inserting properties, events and methods, place them: | heading of the choice below |  |  |  |  |
| Implement Interface or Abstract Class | with other members of the same kind | radio button | chosen | one of two |  | none |
| Implement Interface or Abstract Class | at the end | radio button | – | one of two |  | none |
| Implement Interface or Abstract Class | When generating properties: | heading of the choice below |  |  |  |  |
| Implement Interface or Abstract Class | prefer throwing properties | radio button | chosen | one of two |  | none |
| Implement Interface or Abstract Class | prefer auto properties | radio button | – | one of two |  | none |
| Inline Hints | Display all hints while pressing Alt+F1 | check box | on |  |  | none |
| Inline Hints | Color hints | check box | on |  |  | none |
| Inline Hints | Display inline parameter name hints | check box | off |  | Writes the parameter's name before an argument. | none |
| Inline Hints | Show hints for literals | check box | on, disabled | Display inline parameter name hints |  | none |
| Inline Hints | Show hints for 'New' expressions | check box | on, disabled | Display inline parameter name hints |  | none |
| Inline Hints | Show hints for everything else | check box | off, disabled | Display inline parameter name hints |  | none |
| Inline Hints | Show hints for indexers | check box | on, disabled | Display inline parameter name hints |  | none |
| Inline Hints | Suppress hints when parameter name matches the method's intent | check box | on, disabled | Display inline parameter name hints |  | none |
| Inline Hints | Suppress hints when parameter names differ only by suffix | check box | on, disabled | Display inline parameter name hints |  | none |
| Inline Hints | Suppress hints when argument matches parameter name | check box | on, disabled | Display inline parameter name hints |  | none |
| Inheritance Margin | Show inheritance margin | check box | on |  | Icons beside the text lead to implementations and overrides. | none |
| Inheritance Margin | Combine inheritance margin with indicator margin | check box | off |  |  | none |
| Inheritance Margin | Include global imports | check box | on |  |  | none |
| Document Outline | Enable document outline (experimental, requires restart) | check box | on |  |  | none |

## Measurements

From the captures, in image pixels at what is likely 100% display scaling (pixel rows and columns).

| Item | Value |
|---|---|
| Radio button | 13 × 13 px, label about 3 px after it; rows 21 to 22 px apart |

## Edge cases

- The same setting in All Languages sets it for every language at once (public documentation).

## Out of scope

- How each setting works in detail; that belongs to the spec of the feature it changes.

## Open questions

1. Does Rustide serve Visual Basic? It is a language of .NET and Roslyn covers it, but the fixed decisions speak of C#
   only. *Answered (operator, 2026-12-18):* the group stays in the tree in the not-implemented red, and its rounds come
   after those of C#.
