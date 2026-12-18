# Options: Text Editor > JavaScript/TypeScript

Observed in: Visual Studio 2022 (version not recorded), Windows; the product draws this dialog light in every theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the options dialog (not kept in the repository). Public documentation, as of
December 2026:
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages,
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-track-your-code-by-customizing-the-scrollbar,
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages-tabs,
https://learn.microsoft.com/en-us/visualstudio/javascript/linting-javascript,
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-text-editor-javascript-formatting (this and the next three are about an older version),
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-text-editor-javascript-code-validation,
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-text-editor-javascript-intellisense and
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-text-editor-javascript-project

## Summary

The settings of the editor for JavaScript and TypeScript: the three pages every language has, and seven groups of pages
for hints, checking, formatting, completion, the language service, a linter and files without a project.

Proposal: **keep**: a web language of .NET projects, with open tools. One option is to be left out (OPTJS-010).

This is a catalog: it records what the pages hold, so that the round that builds them needs no new captures. "Seen" is
the value in the operator's installation, which may differ from the product's default. The window, its tree and the
kinds of controls are in [options-window.md](../options-window.md). An empty field means that nothing is known, or that
the label says it all. "None" under "Rustide today" means that no spec covers it.

The pages General, Scroll Bars and Tabs are the same for every language and differ only in their values, so Rustide
registers them by one mechanism from a language's values (AGENTS.md rule 59; decision). A setting that a language does
not offer stays visible and disabled (capture).

The pages in Advanced, Code Validation and Linting are each a list with two columns, name and value, under headings that
can be collapsed, with a short description of the selected row in an area below (capture). Each row is one of the kinds
the window already has (OPTIONS-041): True/False or On/Off is a check box, a choice a drop-down list, the rest a number
or a text box, with the text of the area below as its description. So Rustide draws them as ordinary pages with one
frame for each heading (OPTIONS-040; decision). The tables say what stands in the lists.

A value in bold in the list probably differs from the product's default (inferred). Here that is only Enable ESLint.

"(TS 3.7 or later)" and the like name the oldest version of TypeScript with which the option works (inferred).

## Requirements

### Text Editor > JavaScript/TypeScript > General

- **OPTJS-001** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Statement completion | Auto list members | check box | on |  | Opens the completion list while typing. | none for this language; for C# the COMPLETION specs |
| Statement completion | Hide advanced members | check box | off, disabled | Auto list members; disabled although that is on: the language does not offer it (inferred) | Leaves the less used members out of the list. | none |
| Statement completion | Parameter information | check box | on |  | Shows the parameters of the call being written, the next one in bold. | none |
| Settings | Enable virtual space | check box | off | not while Word wrap is on | The caret can be placed, and text typed, past the end of a line. | only for column carets (EDITOR-116) |
| Settings | Word wrap | check box | off |  | Long lines go on in the next row. | no wrapping yet (text-editor.md, Out of scope) |
| Settings | Show visual glyphs for word wrap | check box | off, disabled | Word wrap | A small arrow marks where a line wraps. | none |
| Settings | Line numbers | check box | on |  |  | always shown (EDITOR-004) |
| Settings | Enable single-click URL navigation | check box | on |  | A click on a web address opens it in the browser. | addresses are only colored (SYNTAX-069); **differs** |
| Settings | Show Quick Info on hover | check box | on |  |  | none |
| Settings | Navigation bar | check box | on |  | Shows the boxes above the text for going to a type or a member. | DOCWELL-020, for code documents |
| Settings | Automatic brace completion | check box | on |  | Typing an opening character of a pair also inserts the closing one. | EDITOR-124; which characters pair is so far specified for C# only |
| Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on |  | On, Cut and Copy take the blank line of the caret. Off, Cut removes it but leaves the clipboard as it was. | a line without a selection is always taken (EDITOR-071) |

### Text Editor > JavaScript/TypeScript > Scroll Bars

- **OPTJS-002** (stage: its own round) — The page has these settings, from top to bottom (capture).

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

### Text Editor > JavaScript/TypeScript > Tabs

- **OPTJS-003** (stage: its own round) — The page has these settings, from top to bottom (capture).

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

### Text Editor > JavaScript/TypeScript > Advanced > General

- **OPTJS-004** (stage: its own round) — The list has these rows, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Completion | Auto closing HTML tags | list row, True/False | True |  | Inserts the closing tag in .jsx and .tsx files. | none |
| Inlay hints | Enable enum member value hints | list row, True/False | False |  |  | none |
| Inlay hints | Enable function return type hints | list row, True/False | False |  |  | none |
| Inlay hints | Enable hints for parameter types | list row, True/False | False |  |  | none |
| Inlay hints | Enable parameter name hints | list row, choice | None | list not seen open |  | none |
| Inlay hints | Enable parameter name hints when argument matches name | list row, True/False | False | probably the one above (inferred) |  | none |
| Inlay hints | Enable property declaration types hints | list row, True/False | False |  |  | none |
| Inlay hints | Enable variable type hints | list row, True/False | False |  |  | none |
| Inlay hints | Enable variable type hints when type matches name | list row, True/False | False | probably the one above (inferred) |  | none |

### Text Editor > JavaScript/TypeScript > Code Validation > JavaScript Errors

- **OPTJS-005** (stage: its own round) — The list has these rows, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| JavaScript Errors | Enable JavaScript errors | list row, True/False | True |  | Shows errors in JavaScript and JSX files, also in the Error List. | none |
| JavaScript Errors | Show errors as warnings | list row, True/False | True | probably the one above (inferred) | They count as warnings in the Error List. | none |

### Text Editor > JavaScript/TypeScript > Formatting > General

- **OPTJS-006** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Automatic Formatting | Format completed line on Enter | check box | on |  |  | none |
| Automatic Formatting | Format completed statement on ; | check box | on |  |  | none |
| Automatic Formatting | Format opened block on { | check box | on |  |  | none |
| Automatic Formatting | Format completed block on } | check box | on |  |  | none |
| Automatic Formatting | Format on paste | check box | on |  | Off, pasted code keeps its formatting. | none |
| Completions | Include auto imports from other modules in completion list (TS 2.9 or later) | check box | on |  |  | none |
| Completions | Replace "." with "?." on completion (TS 3.7 or later) | check box | on | a description stands below it | With strict null checks on, the list also offers members of values that may be null or undefined, and writes "?." for them. | none |
| Search package.json dependencies for auto-imports (TS 4.0 or later) | Search all dependencies | radio button | – | one of three |  | none |
| Search package.json dependencies for auto-imports (TS 4.0 or later) | Limit searching dependencies based on performance | radio button | chosen | one of three |  | none |
| Search package.json dependencies for auto-imports (TS 4.0 or later) | Do not search dependencies | radio button | – | one of three |  | none |
| Module Quote Preference (TS 3.4.1 or later) | Infer from existing imports | radio button | chosen | one of three |  | none |
| Module Quote Preference (TS 3.4.1 or later) | Single ( ' ) | radio button | – | one of three |  | none |
| Module Quote Preference (TS 3.4.1 or later) | Double ( " ) | radio button | – | one of three |  | none |
| Module Specifier Preference (TS 2.9 or later) | (our own words) a non-relative import only if its path is shorter than the relative one | radio button | – | one of four |  | none |
| Module Specifier Preference (TS 2.9 or later) | Use unqualified module names if possible | radio button | – | one of four |  | none |
| Module Specifier Preference (TS 2.9 or later) | Always use relative paths | radio button | chosen | one of four |  | none |
| Module Specifier Preference (TS 2.9 or later) | (our own words) a non-relative import only if the relative path would leave the package or project folder (TS 4.1 or later) | radio button | – | one of four |  | none |
| Semicolon Preference (TS 3.7 or later) | Do not insert or remove any semicolons | radio button | chosen | one of three |  | none |
| Semicolon Preference (TS 3.7 or later) | Insert semicolons at statement ends | radio button | – | one of three |  | none |
| Semicolon Preference (TS 3.7 or later) | Remove unnecessary semicolons | radio button | – | one of three |  | none |

### Text Editor > JavaScript/TypeScript > Formatting > New Lines

- **OPTJS-007** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Braces | Place open brace on new line for functions | check box | off |  |  | none |
| Braces | Place open brace on new line for control blocks | check box | off |  |  | none |

### Text Editor > JavaScript/TypeScript > Formatting > Spacing

- **OPTJS-008** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Spacing | Insert space after comma delimiter | check box | on |  |  | none |
| Spacing | Insert space after constructor | check box | off |  |  | none |
| Spacing | Insert space after function keyword for anonymous functions | check box | on |  |  | none |
| Spacing | Insert space after keywords in control flow statements | check box | on |  |  | none |
| Spacing | Insert space after opening and before closing empty braces (TS 3.9 or later) | check box | on |  |  | none |
| Spacing | Insert space after opening and before closing jsx expression braces | check box | off |  |  | none |
| Spacing | Insert space after opening and before closing non-empty braces | check box | on |  |  | none |
| Spacing | Insert space after opening and before closing non-empty brackets | check box | off |  |  | none |
| Spacing | Insert space after opening and before closing non-empty parenthesis | check box | off |  |  | none |
| Spacing | Insert space after opening and before template string braces | check box | off |  |  | none |
| Spacing | Insert space after semicolon in 'for' statements | check box | on |  |  | none |
| Spacing | Insert space after type assertion | check box | off |  |  | none |
| Spacing | Insert space before and after binary operators | check box | on |  |  | none |
| Spacing | Insert space before function parenthesis | check box | off |  |  | none |
| Spacing | Insert space before type annotation | check box | off |  |  | none |

### Text Editor > JavaScript/TypeScript > Completion List > General

- **OPTJS-009** (stage: its own round) — The product's name for this group is a trademark; Rustide calls it "Completion
  List", as in docs/feature-names.md (AGENTS.md rule 19; decision). The page has these settings, from top to bottom
  (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Statement Completion | Only use Tab or Enter to commit | check box | on |  | Off, characters such as a period, a comma or an opening parenthesis also take the selected entry. | COMPLETION-066, for C#: such characters take it; **differs** |

### Text Editor > JavaScript/TypeScript > Language Service > General

- **OPTJS-010** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Language Service | Disable dedicated syntax process (restart required) | check box | off | a description stands below it | On, no second process is started for quick answers while typing, which can make the editor slower. | none |
| Language Service | an experimental option that lets an AI assistant change code | check box | off |  |  | Proposal: **leave out**: agents work through MCP |

### Text Editor > JavaScript/TypeScript > Linting > General

- **OPTJS-011** (stage: its own round) — The list has these rows, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| General | Enable ESLint | list row, True/False | False (bold) |  | Checks the code with ESLint, which each project brings along. Some projects can override it. | none |
| General | ESLint path | list row, text | empty | Enable ESLint (inferred) | A folder to load ESLint from, for example when it is installed for all projects. | none |
| Lintable languages | Lint HTML files | list row, True/False | True |  |  | none |
| Lintable languages | Lint JavaScript files | list row, True/False | True |  |  | none |
| Lintable languages | Lint JavaScript React files | list row, True/False | True |  |  | none |
| Lintable languages | Lint TypeScript files | list row, True/False | True |  |  | none |
| Lintable languages | Lint TypeScript React files | list row, True/False | True |  |  | none |
| Lintable languages | Lint Vue files | list row, True/False | True |  |  | none |

### Text Editor > JavaScript/TypeScript > Project > General

- **OPTJS-012** (stage: its own round) — The page has these settings, from top to bottom (capture).

| Frame | Label | Control | Seen | Depends on; choices | What it does | Rustide today |
|---|---|---|---|---|---|---|
| Project Analysis Options | Only analyze projects which contain files opened in the editor | check box | off |  |  | none |
| Project Analysis Options | Only report diagnostics for files opened in the editor (requires restart) | check box | off |  |  | none |
| Project Analysis Options | Suggest possible improvements that are not corrections | check box | on |  |  | none |
| Project Analysis Options | Ignore Source Files From Non-SDK Style Projects (requires solution reload); our label, the product's has its own name in it | check box | on |  |  | none |
| Virtual Projects in Solution Explorer | Display Virtual Projects when no Solution is loaded | check box | on |  |  | none |
| Virtual Projects in Solution Explorer | Display Virtual Projects when a Solution is loaded | check box | off |  |  | none |
| Compile on Save | Automatically compile TypeScript files which are not part of a project | check box | off |  |  | none |
| Compile on Save | Use AMD code generation for modules that are not part of a project | radio button | –, disabled | one of five; the check box above |  | none |
| Compile on Save | Use CommonJS code generation for modules that are not part of a project | radio button | –, disabled | one of five; the check box above |  | none |
| Compile on Save | Use UMD code generation for modules that are not part of a project | radio button | –, disabled | one of five; the check box above |  | none |
| Compile on Save | Use System code generation for modules that are not part of a project | radio button | –, disabled | one of five; the check box above |  | none |
| Compile on Save | Use ES2015 code generation for modules that are not part of a project | radio button | –, disabled | one of five; the check box above |  | none |
| ECMAScript version for files that are not part of a project | ECMAScript 3 | radio button | – | one of three |  | none |
| ECMAScript version for files that are not part of a project | ECMAScript 5 | radio button | – | one of three |  | none |
| ECMAScript version for files that are not part of a project | ECMAScript 6 | radio button | chosen | one of three |  | none |
| JSX Emit for TSX files that are not part of a project | React Framework | radio button | – | one of two | Writes a .js file. | none |
| JSX Emit for TSX files that are not part of a project | Preserve | radio button | – | one of two | Keeps the JSX and writes a .jsx file. | none |
| Type Acquisition for JavaScript Content Files projects | Enable automatic type acquisition (TS 4.1 or later) | check box | on |  |  | none |
| Type Acquisition for JavaScript Content Files projects | Disable filename-based type acquisition (TS 4.1 or later) | check box | off | Enable automatic type acquisition |  | none |

## Edge cases

- The same setting in All Languages sets it for every language at once (public documentation).
- A group with a single page shows that page when it is selected (capture), as OPTIONS-022 supposes.
- In two sets of radio buttons on Project > General nothing is chosen: the five for code generation and the two for JSX
  (capture). The round that builds the page decides whether Rustide has a default instead.
- "Requires solution reload" is a third way for a setting to take effect, beside at once and after a restart
  (OPTIONS-042).

## Out of scope

- How each setting works in detail; that belongs to the spec of the feature it changes.
