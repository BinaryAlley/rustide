# Options: Text Editor > Visual Basic > Code Style and the completion list

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026: https://learn.microsoft.com/en-us/visualstudio/ide/code-styles-and-code-cleanup,
https://learn.microsoft.com/en-us/dotnet/fundamentals/code-analysis/style-rules/naming-rules and, for the completion
list of C#,
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-text-editor-csharp-intellisense.

## Summary

The group Visual Basic in Text Editor holds the settings for that language. This file covers its last two entries: the
group Code Style, with how code should be written and how names should look, and the page for the completion list. The
pages before them belong to the part of the catalog about Text Editor as a whole. This file is a catalog: it records
what the captured pages contain and what Rustide should do with each. It decides no behavior beyond that. Each page is
built in a round of its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** keep, because Visual Basic is a language of .NET that the compiler platform Rustide uses also serves. C#
comes first, and both languages share the controls.

## Requirements

### Text Editor > Visual Basic > Code Style > General

**Proposal:** keep.

- **OPTVBSTYLE-001** (stage: its own round) — The page is a table with the columns Description, Preference and Severity,
  in groups with a heading row, above an example. In the table below, "Value seen" gives the preference, then the
  severity:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | a note that a file with the code style of the repository can win over these settings, which count for this computer only, with the link "Learn more" | text and link | — | — | — | — |
  | none | Generate .editorconfig file from settings | button | — | opens something to save the file (inferred) | — | not decided |
  | 'Me.' preferences | Qualify field access with 'Me' | list in a table row (new) | Do not prefer 'Me.'; Refactoring Only | — | — | not decided |
  | 'Me.' preferences | Qualify property access with 'Me' | list in a table row (new) | Do not prefer 'Me.'; Refactoring Only | — | — | not decided |
  | 'Me.' preferences | Qualify method access with 'Me' | list in a table row (new) | Do not prefer 'Me.'; Refactoring Only | — | — | not decided |
  | 'Me.' preferences | Qualify event access with 'Me' | list in a table row (new) | Do not prefer 'Me.'; Refactoring Only | — | — | not decided |
  | Predefined type preferences | For locals, parameters and members | list in a table row (new) | Prefer predefined type; Refactoring Only | — | — | not decided |
  | Predefined type preferences | For member access expressions | list in a table row (new) | Prefer predefined type; Refactoring Only | — | — | not decided |
  | Parentheses preferences | In arithmetic operators | list in a table row (new) | Always for clarity; Refactoring Only | — | — | not decided |
  | Parentheses preferences | In other binary operators | list in a table row (new) | Always for clarity; Refactoring Only | — | — | not decided |
  | Parentheses preferences | In relational operators | list in a table row (new) | Always for clarity; Refactoring Only | — | — | not decided |
  | Parentheses preferences | In other operators | list in a table row (new) | Never if unnecessary; Refactoring Only | — | — | not decided |
  | Code block preferences | Prefer auto properties | list in a table row (new) | Yes; Refactoring Only | — | — | not decided |
  | Code block preferences | Prefer 'System.HashCode' in 'GetHashCode' | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Prefer object initializer | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Prefer collection initializer | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Prefer simplified boolean expressions | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Prefer explicit tuple name | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Prefer inferred tuple element names | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Prefer inferred anonymous type member names | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Prefer conditional expression over 'if' with assignments | list in a table row (new) | Yes; Refactoring Only | — | — | not decided |
  | Expression preferences | Prefer conditional expression over 'if' with returns | list in a table row (new) | Yes; Refactoring Only | — | — | not decided |
  | Expression preferences | Prefer compound assignments | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Prefer 'IsNot' expression | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Prefer simplified object creation | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Expression preferences | Avoid unused value assignments | list in a table row (new) | Unused local; Suggestion | — | — | not decided |
  | Expression preferences | Avoid expression statements that implicitly ignore value | list in a table row (new) | Unused local; Refactoring Only | — | — | not decided |
  | 'nothing' checking | Prefer coalesce expression | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | 'nothing' checking | Prefer null propagation | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | 'nothing' checking | Prefer 'Is Nothing' for reference equality checks | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Modifier preferences | Prefer readonly fields | list in a table row (new) | Yes; Suggestion | — | — | not decided |
  | Parameter preferences | Avoid unused parameters | list in a table row (new) | All methods; Suggestion | — | — | not decided |
  | New line preferences (experimental) | Allow multiple blank lines | list in a table row (new) | Yes; Refactoring Only | — | — | not decided |
  | New line preferences (experimental) | Allow statement immediately after block | list in a table row (new) | Yes; Refactoring Only | — | — | not decided |
  | none | an example of the selected row in code | preview in an editor (new) | — | — | — | — |

  Severities, in order: Refactoring Only, Suggestion, Warning, Error (documentation). "Refactoring Only" offers the
  change but reports nothing; the others also show in the Error List. No capture shows a list of preferences open, so
  their other choices are not known.

  The rows about parentheses name the operators they are about. All rows of the table were captured, in three pieces
  that overlap or join.

### Text Editor > Visual Basic > Code Style > Naming

**Proposal:** keep.

- **OPTVBSTYLE-002** (stage: its own round) — The page is a table of rules in an order that counts, with the columns
  Reorder, Specification, Required Style and Severity:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | a note that for a name only the first matching rule counts, and the note about the repository's code style with the link "Learn more" | text and link | — | — | — | — |
  | the table | Interface | rule in an ordered table (new) | Begins with I; Suggestion | arrows to move it; the first row cannot go up | — | not decided |
  | the table | Types | rule in an ordered table (new) | Pascal Case; Suggestion | — | — | not decided |
  | the table | Non-Field Members | rule in an ordered table (new) | Pascal Case; Suggestion | the last row cannot go down | — | not decided |
  | below the table | (a green plus) | button | — | adds a rule (inferred) | — | not decided |
  | below the table | Manage specifications | button | — | opens a window to define which names a rule is about (inferred; not captured) | — | not decided |
  | below the table | Manage naming styles | button | — | opens a window to define how names are written (inferred; not captured) | — | not decided |

  Each row has a button at its right end that removes it (inferred from its glyph, a small red cross over a row).

### Text Editor > Visual Basic > Completion List

**Proposal:** keep; the name is ours, for the page about completing code (docs/feature-names.md).

- **OPTVBSTYLE-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Completion Lists | Show completion list after a character is typed | check box | on | — | off leaves Ctrl+Space as the way to open it | for C# as on (COMPLETION-001) |
  | Completion Lists | ↳ Show completion list after a character is deleted | check box | on | depends on the one above (inferred) | — | for C#, deleting keeps an open list open (COMPLETION-044); that it opens one is not decided |
  | Completion Lists | Highlight matching portions of completion list items | check box | on | — | — | for C# as on (COMPLETION-041) |
  | Completion Lists | Show completion item filters | check box | on | — | — | for C# as on (COMPLETION-160) |
  | Completion Lists | Snippets behavior: Never include snippets; Always include snippets; Include snippets when ?-Tab is typed after an identifier | radio buttons (new) | the third | — | the third lists snippets only after a question mark and Tab | for C# always included (COMPLETION-024) |
  | Completion Lists | Enter key behavior: Never add new line on enter; Only add new line on enter after end of fully typed word; Always add new line on enter | radio buttons (new) | Always | — | whether Enter also breaks the line after it has completed a word | for C# never (COMPLETION-067) |
  | Completion Lists | Show items from unimported namespaces | check box | on | — | — | for C# as on (COMPLETION-023, COMPLETION-162) |
  | Completion Lists | Tab twice to insert arguments (experimental) | check box | off | — | — | not decided |

  The snippet and Enter settings have other values here than Rustide has for C#. That is no contradiction: each language
  has its own.

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Table of preferences | Code Style > General (0154 to 0157) | a framed table, 775 × 414 px; a heading row of 24 px; heading rows of groups filled gray over the whole width, 25 px tall; rows 31 px apart with the description at the left and two drop-down boxes, 22 px tall, for the preference and the severity; the severity has a small glyph before its name, a gray ring or a blue circle with an i; a scroll bar of its own |
| Preview in an editor | Code Style > General (0154) | below the table, 5 px away, a read-only editor in the editor's theme, with the example for the selected row and scroll bars at the right and bottom |
| Ordered table of rules | Code Style > Naming (0158) | a framed table with a heading row; in each row two arrow buttons of 30 × 30 px, 4 px apart, to move it up and down, three drop-down boxes and, at the right end, a remove button of 20 px; rows 31 px apart |
| Radio buttons | Completion List (0159) | round buttons, 13 px wide, the label 3 px after them, one below the other, 22 to 25 px apart on the pages Tabs (0162); on other pages two of them side by side; always one is chosen |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
- The windows behind "Manage specifications" and "Manage naming styles", which were not captured.
