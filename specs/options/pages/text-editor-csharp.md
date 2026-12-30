# Options: Text Editor > C#

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026, under https://learn.microsoft.com/en-us/visualstudio/ide/: options-text-editor-csharp-advanced,
options-text-editor-csharp-intellisense, options-text-editor-all-languages-tabs and code-styles-and-code-cleanup

## Summary

The group C# in Text Editor holds how C# is shown, analyzed, completed and formatted, and how code should be written.
The pages General, Scroll Bars and Tabs are those of every language ([text-editor.md](text-editor.md)). This file is a
catalog: it records what the captured pages contain and what Rustide should do with each. It decides no behavior beyond
that. Each page is built in a round of its own. How to read the tables is explained in
[environment.md](environment.md).

**Proposal:** keep, because C# is the language Rustide is for first of all.

## Requirements

### Text Editor > C# > General

**Proposal:** keep.

- **OPTCSHARP-001** (stage: its own round) — The page has the settings of OPTEDITOR-007, whose table also says what they
  do and what Rustide does today. The values seen:

  | Group | Label | Kind | Value seen | Choices, limits, dependence |
  |---|---|---|---|---|
  | Statement completion | Auto list members | check box | on | — |
  | Statement completion | ↳ Hide advanced members | check box | off | depends on the one above |
  | Statement completion | Parameter information | check box | on | — |
  | Settings | Enable virtual space | check box | off | — |
  | Settings | Word wrap | check box | off | — |
  | Settings | ↳ Show visual glyphs for word wrap | check box | off, disabled | disabled while the one above is off |
  | Settings | Line numbers | check box | on | — |
  | Settings | Enable single-click URL navigation | check box | on | — |
  | Settings | Show Quick Info on hover | check box | on | — |
  | Settings | Navigation bar | check box | on | — |
  | Settings | Automatic brace completion | check box | on | — |
  | Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on | — |

### Text Editor > C# > Scroll Bars

**Proposal:** keep.

- **OPTCSHARP-002** (stage: its own round) — The page has the settings of OPTEDITOR-008. The values seen:

  | Group | Label | Kind | Value seen | Choices, limits, dependence |
  |---|---|---|---|---|
  | none | Show horizontal scroll bar | check box | on | — |
  | none | Show vertical scroll bar | check box | on | — |
  | Display | Show annotations over vertical scroll bar | check box | on | — |
  | Display | ↳ Show changes, Show marks, Show errors, Show caret position | four check boxes | on | depend on the one above |
  | Behavior | Use bar mode for vertical scroll bar | radio button (new) | chosen | — |
  | Behavior | Use map mode for vertical scroll bar | radio button (new) | not chosen | — |
  | Behavior | ↳ Show Preview Tooltip | check box | on, disabled | disabled while map mode is not chosen |
  | Behavior | ↳ Source overview: | list | Medium, disabled | as above |

### Text Editor > C# > Tabs

**Proposal:** keep.

- **OPTCSHARP-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Indenting | (no label) | radio buttons (new) | Smart | None, Block, Smart | None: a new line starts at the first column; Block: like the line above; Smart: as the language needs it | as seen (EDITOR-129) |
  | Tab | Tab size: | number | 4 | — | columns from one tab stop to the next | as seen (EDITOR-030) |
  | Tab | Indent size: | number | 4 | — | columns of one level of indentation | as seen (EDITOR-030) |
  | Tab | (no label) | radio buttons (new) | Insert spaces | Insert spaces, Keep tabs | Keep tabs fills an indentation with tabs as far as possible | the file's own kind decides (EDITOR-067) |
  | Tab | a note: adaptive formatting can go before these settings | text | — | OPTEDITOR-002 | — | — |

### Text Editor > C# > Advanced

**Proposal:** keep; without the choice of a color scheme, which names an older version of the product.

- **OPTCSHARP-004** (stage: its own round) — The page is the longest of the section and holds these settings. It is
  likely too much for one round; its groups can be built one by one:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Analysis | Run background code analysis for: | list, label above | Current document | None, Current document, Open documents, Entire solution (documentation) | which files the analyzers look at by themselves | not decided (ERRORLIST-050) |
  | Analysis | Show compiler errors and warnings for: | list, label above | Open documents | — | — | not decided (ERRORLIST-050) |
  | Analysis | Display diagnostics inline (experimental) | check box | off | — | — | not decided |
  | Analysis | ↳ (no label) | radio buttons (new) | at the end of the line of code | at the end of the line of code; on the right edge of the editor window | — | not decided |
  | Analysis | Run code analysis in separate process (requires restart) | check box | on | — | — | always so: the language host is a process of its own (AGENTS.md rule 26) |
  | Analysis | ↳ Automatically reload updated analyzers and generators (requires restart) | check box | on | depends on the one above (inferred) | — | not decided |
  | Analysis | Show "Remove Unused References" command in Solution Explorer | check box | on | — | — | as on: the row is in the menu ([../../solution-explorer/context-menus.md](../../solution-explorer/context-menus.md)) |
  | Analysis | Enable file logging for diagnostics (in a folder for temporary files) | check box | off | — | — | not decided |
  | Analysis | Skip analyzers for implicitly triggered builds | check box | on | — | — | not decided |
  | Source Generators | Source generator execution (requires restart): | radio buttons (new) | Balanced | Automatic: after any change; Balanced: after saving or building | — | not decided |
  | Source Generators | Analyze source generated files | check box | off | — | — | not decided |
  | Go To Definition | Enable navigation to Source Link and Embedded sources | check box | on | — | — | not decided |
  | Go To Definition | Enable navigation to decompiled sources | check box | on | — | — | not decided |
  | Go To Definition | Always use default symbol servers for navigation | check box | on | — | — | not decided; it contacts servers, so it needs the user's choice |
  | Rename | Rename asynchronously (experimental) | check box | off | — | — | leave out: the UI thread never waits (AGENTS.md rule 24) |
  | Rename | Where should the rename UI be shown? | list, label above | Show UI Inline | — | — | not decided |
  | Using Directives | Place 'System' directives first when sorting usings | check box | off | — | — | `csharp.sort-system-usings-first` (USINGS-022); **differs**: on, as the documentation has it |
  | Using Directives | Separate using directive groups | check box | off | — | an empty line between groups with the same first name | `csharp.separate-using-groups` (USINGS-022) |
  | Using Directives | Suggest usings for types in .NET Framework assemblies | check box | on | — | offers to add the directive for an unknown type | not decided |
  | Using Directives | Suggest usings for types in NuGet packages | check box | on | — | offers to install the package and add the directive | not decided |
  | Using Directives | Add missing using directives on paste | check box | off | — | — | not decided |
  | Highlighting | Highlight references to symbol under cursor | check box | on | — | marks the other uses of the name at the caret | `editor.highlight-symbol-references` (SYMHIGH-021) |
  | Highlighting | Highlight related keywords under cursor | check box | on | — | — | **differs**: not there yet |
  | Outlining | Enter outlining mode when files open | check box | on | — | code can be collapsed from the start | as on (EDITOR-013) |
  | Outlining | ↳ Collapse #regions on file open | check box | on | depends on the one above (inferred) | — | `editor.collapse-regions-on-file-open` (EDITOR-150) |
  | Outlining | ↳ Collapse usings on file open | check box | off | as above | — | not decided |
  | Outlining | ↳ Collapse Source Link, Embedded, and Decompiled source to definitions on file open | check box | off | as above | — | not decided |
  | Outlining | ↳ Collapse metadata signature files to definitions on file open | check box | on | as above | — | not decided |
  | Outlining | Show procedure line separators | check box | off | — | a line between members | as off |
  | Outlining | Show outlining for declaration level constructs | check box | on | — | — | as on (EDITOR-013) |
  | Outlining | Show outlining for code level constructs | check box | on | — | — | as on (EDITOR-088) |
  | Outlining | Show outlining for comments and preprocessor regions | check box | on | — | — | as on (EDITOR-013, EDITOR-089, EDITOR-090) |
  | Outlining | Collapse #regions when collapsing to definitions | check box | off | — | — | in the not-implemented red until Collapse to Definitions exists (EDITOR-075) |
  | Outlining | Collapse local functions when collapsing to definitions | check box | off | — | — | not decided by EDITOR-075 |
  | Fading | Fade out unused usings | check box | on | — | — | `csharp.fade-out-unused-usings` (SYNTAX-089) |
  | Fading | Fade out unused members | check box | on | — | — | not decided: not observed; in the not-implemented red (SYNTAX-089) |
  | Fading | Fade out unreachable code | check box | on | — | — | `csharp.fade-out-unreachable-code` (SYNTAX-089) |
  | Block Structure Guides | Show guides for declaration level constructs | check box | on | — | dotted vertical lines between braces | as on (EDITOR-020) |
  | Block Structure Guides | Show guides for code level constructs | check box | on | — | — | as on (EDITOR-020) |
  | Block Structure Guides | Show guides for comments and preprocessor regions | check box | off | — | — | as off (EDITOR-020) |
  | Comments | Generate XML documentation comments for /// | check box | on | — | writes the tags after the third slash | not decided |
  | Comments | Insert // at the start of new lines when writing // comments | check box | on | — | — | not decided |
  | Comments | Insert * at the start of new lines when writing /* */ comments | check box | on | — | — | not decided |
  | Editor Help | Split string literals on enter | check box | on | — | — | not decided |
  | Editor Help | Fix text pasted into string literals (experimental) | check box | on | — | — | not decided |
  | Editor Help | Show remarks in Quick Info | check box | on | — | the remarks of the documentation in the box about a name | `editor.show-remarks-in-symbol-information` (SYMINFO-031) |
  | Editor Help | Show preview for rename tracking | check box | on | — | — | not decided |
  | Editor Help | Report invalid placeholders in 'string.Format' calls | check box | on | — | — | not decided |
  | Editor Help | Underline reassigned variables | check box | off | — | — | as off |
  | Editor Help | Strike out obsolete symbols | check box | on | — | — | as on (SYNTAX-073) |
  | Regular Expressions | Colorize regular expressions | check box | on | — | — | `csharp.colorize-regular-expressions` (SYNTAX-070, SYNTAX-091) |
  | Regular Expressions | Report invalid regular expressions | check box | on | — | — | not decided |
  | Regular Expressions | Highlight related components under cursor | check box | on | — | — | not decided |
  | Regular Expressions | Show completion list | check box | on | — | — | in the not-implemented red until the language host offers the items (COMPLETION-182) |
  | JSON strings | Colorize JSON strings | check box | on | — | — | `csharp.colorize-json-strings` (SYNTAX-071, SYNTAX-091) |
  | JSON strings | Report invalid JSON strings | check box | on | — | — | not decided |
  | JSON strings | Highlight related components under cursor | check box | on | — | — | not decided |
  | Editor Color Scheme | (no label) | list | a scheme named after an older version of the product | — | — | leave out: the colors belong to the theme |
  | Implement Interface or Abstract Class | When inserting properties, events and methods, place them: | radio buttons (new) | with other members of the same kind | with other members of the same kind; at the end | — | not decided |
  | Implement Interface or Abstract Class | When generating properties: | radio buttons (new) | prefer throwing properties | prefer throwing properties; prefer auto properties | — | not decided |
  | Inline Hints | Display all hints while pressing Alt+F1 | check box | on | — | — | not decided |
  | Inline Hints | Color hints | check box | on | — | — | not decided |
  | Inline Hints | Display inline parameter name hints | check box | off | — | the parameter's name before an argument | as off |
  | Inline Hints | ↳ Show hints for literals | check box | on, disabled | depends on the one above, as do the next six | — | not decided |
  | Inline Hints | ↳ Show hints for 'new' expressions | check box | on, disabled | as above | — | not decided |
  | Inline Hints | ↳ Show hints for everything else | check box | off, disabled | as above | — | not decided |
  | Inline Hints | ↳ Show hints for indexers | check box | on, disabled | as above | — | not decided |
  | Inline Hints | ↳ Suppress hints when parameter name matches the method's intent | check box | on, disabled | as above | — | not decided |
  | Inline Hints | ↳ Suppress hints when parameter names differ only by suffix | check box | on, disabled | as above | — | not decided |
  | Inline Hints | ↳ Suppress hints when argument matches parameter name | check box | on, disabled | as above | — | not decided |
  | Inline Hints | Display inline type hints | check box | off | — | the type where the code does not write it | as off |
  | Inline Hints | ↳ Show hints for variables with inferred types | check box | on, disabled | depends on the one above, as do the next three | — | not decided |
  | Inline Hints | ↳ Show hints for lambda parameter types | check box | on, disabled | as above | — | not decided |
  | Inline Hints | ↳ Show hints for implicit object creation | check box | on, disabled | as above | — | not decided |
  | Inline Hints | ↳ Show hints for collection expressions | check box | on, disabled | as above | — | not decided |
  | Inheritance Margin | Show inheritance margin | check box | on | — | icons in the margin for members that implement or override others, with a list to go there | `editor.show-inheritance-margin` (INHERIT-040) |
  | Inheritance Margin | Combine inheritance margin with indicator margin | check box | off | — | — | `editor.combine-inheritance-margin-with-indicator-margin` (INHERIT-008, INHERIT-040) |
  | Inheritance Margin | Include global imports | check box | on | — | — | `editor.include-global-imports-in-inheritance-margin` (INHERIT-022, INHERIT-040) |
  | Stack Trace Explorer | Automatically open Stack Trace Explorer on focus | check box | off | — | — | not decided |
  | Document Outline | Enable document outline (experimental, requires restart) | check box | on | — | — | not decided |

### Text Editor > C# > Code Style > General

**Proposal:** keep.

- **OPTCSHARP-005** (stage: its own round) — At the top stand a text, which says that the solution's `.editorconfig`
  goes before this page, with a link "Learn more", and the button "Generate .editorconfig file from settings". Below is
  a table with the columns Description, Preference and Severity, in groups with a heading row, and under it an example
  (both new kinds of controls). Preference and Severity are lists. The severities are Refactoring Only, Suggestion,
  Warning and Error (documentation); with the first, the rule is only offered as a change and not reported. Choices of
  the preferences were not captured open. "Only" below stands for Refactoring Only:

  | Group | Label | Preference seen | Severity seen | Rustide today |
  |---|---|---|---|---|
  | 'this.' preferences | Qualify field access with 'this' | Do not prefer 'this.' | Only | not decided |
  | 'this.' preferences | Qualify property access with 'this' | Do not prefer 'this.' | Only | not decided |
  | 'this.' preferences | Qualify method access with 'this' | Do not prefer 'this.' | Only | not decided |
  | 'this.' preferences | Qualify event access with 'this' | Do not prefer 'this.' | Only | not decided |
  | predefined type preferences | For locals, parameters and members | Prefer predefined type | Only | not decided |
  | predefined type preferences | For member access expressions | Prefer predefined type | Only | not decided |
  | 'var' preferences | For built-in types | Prefer explicit type | Only | not decided |
  | 'var' preferences | When variable type is apparent | Prefer explicit type | Only | not decided |
  | 'var' preferences | Elsewhere | Prefer explicit type | Only | not decided |
  | Code block preferences | Prefer braces | Yes | Only | not decided |
  | Code block preferences | Namespace declarations | Block scoped | Only | **differs**: new files have a file-scoped namespace (FILEOP-029) |
  | Code block preferences | Prefer auto properties | Yes | Only | not decided |
  | Code block preferences | Prefer simple 'using' statement | Yes | Suggestion | not decided |
  | Code block preferences | Prefer 'System.HashCode' in 'GetHashCode' | Yes | Suggestion | not decided |
  | Code block preferences | Prefer method group conversion | Yes | Only | not decided |
  | Code block preferences | Prefer top-level statements | Yes | Only | not decided |
  | Parentheses preferences | In arithmetic operators (the label lists them) | Always for clarity | Only | not decided |
  | Parentheses preferences | In other binary operators (the label lists them) | Always for clarity | Only | not decided |
  | Parentheses preferences | In relational operators (the label lists them) | Always for clarity | Only | not decided |
  | Parentheses preferences | In other operators | Never if unnecessary | Only | not decided |
  | Expression preferences | Prefer object initializer | Yes | Suggestion | not decided |
  | Expression preferences | Prefer collection initializer | Yes | Suggestion | not decided |
  | Expression preferences | Prefer simplified boolean expressions | Yes | Suggestion | not decided |
  | Expression preferences | Prefer switch expression | Yes | Suggestion | not decided |
  | Expression preferences | Prefer conditional expression over 'if' with assignments | Yes | Only | not decided |
  | Expression preferences | Prefer conditional expression over 'if' with returns | Yes | Only | not decided |
  | Expression preferences | Prefer explicit tuple name | Yes | Suggestion | not decided |
  | Expression preferences | Prefer simple 'default' expression | Yes | Suggestion | not decided |
  | Expression preferences | Prefer inferred tuple element names | Yes | Suggestion | not decided |
  | Expression preferences | Prefer inferred anonymous type member names | Yes | Suggestion | not decided |
  | Expression preferences | Prefer local function over anonymous function | Yes | Suggestion | not decided |
  | Expression preferences | Prefer compound assignments | Yes | Suggestion | not decided |
  | Expression preferences | Prefer implicit object creation when type is apparent | Yes | Suggestion | not decided |
  | Expression preferences | Prefer index operator | Yes | Suggestion | not decided |
  | Expression preferences | Prefer range operator | Yes | Suggestion | not decided |
  | Expression preferences | Prefer tuple swap | Yes | Suggestion | not decided |
  | Expression preferences | Use expression body for methods | Never | Only | not decided |
  | Expression preferences | Use expression body for constructors | Never | Only | not decided |
  | Expression preferences | Use expression body for operators | Never | Only | not decided |
  | Expression preferences | Use expression body for properties | When possible | Only | not decided |
  | Expression preferences | Use expression body for indexers | When possible | Only | not decided |
  | Expression preferences | Use expression body for accessors | When possible | Only | not decided |
  | Expression preferences | Use expression body for lambdas | When possible | Only | not decided |
  | Expression preferences | Use expression body for local functions | Never | Only | not decided |
  | Expression preferences | Avoid unused value assignments | Discard | Suggestion | not decided |
  | Expression preferences | Avoid expression statements that implicitly ignore value | Discard | Only | not decided |
  | Pattern matching preferences | Prefer pattern matching | Yes | Only | not decided |
  | Pattern matching preferences | Prefer pattern matching over 'is' with 'cast' check | Yes | Suggestion | not decided |
  | Pattern matching preferences | Prefer pattern matching over 'as' with 'null' check | Yes | Suggestion | not decided |
  | Pattern matching preferences | Prefer pattern matching over mixed type check | Yes | Suggestion | not decided |
  | Variable preferences | Prefer inlined variable declaration | Yes | Suggestion | not decided |
  | Variable preferences | Prefer deconstructed variable declaration | Yes | Suggestion | not decided |
  | 'null' checking | Prefer throw-expression | Yes | Suggestion | not decided |
  | 'null' checking | Prefer conditional delegate call | Yes | Suggestion | not decided |
  | 'null' checking | Prefer coalesce expression | Yes | Suggestion | not decided |
  | 'null' checking | Prefer null propagation | Yes | Suggestion | not decided |
  | 'null' checking | Prefer 'is null' for reference equality checks | Yes | Suggestion | not decided |
  | 'null' checking | Prefer 'null' check over type check | Yes | Suggestion | not decided |
  | 'using' preferences | Preferred 'using' directive placement | Outside namespace | Only | not decided |
  | Modifier preferences | Prefer readonly fields | Yes | Suggestion | not decided |
  | Modifier preferences | Prefer read-only struct | Yes | Suggestion | not decided |
  | Modifier preferences | Prefer static local functions | Yes | Suggestion | not decided |
  | Modifier preferences | Prefer static anonymous functions | Yes | Suggestion | not decided |
  | Parameter preferences | Avoid unused parameters | All methods | Suggestion | not decided |
  | New line preferences (experimental) | Allow multiple blank lines | Yes | Only | not decided |
  | New line preferences (experimental) | Allow embedded statements on same line | Yes | Only | not decided |
  | New line preferences (experimental) | Allow blank lines between consecutive braces | Yes | Only | not decided |
  | New line preferences (experimental) | Allow statement immediately after block | Yes | Only | not decided |
  | New line preferences (experimental) | Allow blank line after colon in constructor initializer | Yes | Only | not decided |
  | New line preferences (experimental) | Allow blank line after token in conditional expression | Yes | Only | not decided |
  | New line preferences (experimental) | Allow blank line after token in arrow expression clause | Yes | Only | not decided |

### Text Editor > C# > Code Style > Formatting > General

**Proposal:** keep.

- **OPTCSHARP-006** — Below the text and link of OPTCSHARP-005, the page holds these settings. What they do is FORMAT-010:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | Rustide today |
  |---|---|---|---|---|---|
  | General | Automatically format when typing | check box | on | — | `csharp.format-when-typing` |
  | General | ↳ Automatically format statement on ; | check box | on | depends on the one above (inferred) | `csharp.format-statement-on-semicolon` |
  | General | ↳ Automatically format block on } | check box | on | as above | `csharp.format-block-on-closing-brace` |
  | General | Automatically format on return | check box | on | — | `csharp.format-on-return` |
  | General | Automatically format on paste | check box | on | — | `csharp.format-on-paste` |

### Text Editor > C# > Code Style > Formatting > Indentation

**Proposal:** keep.

- **OPTCSHARP-007** (stage: its own round) — Below the text and link of OPTCSHARP-005, the page has a list of settings
  over an example that shows the selected one (a new kind of control). Until the page exists, code is formatted with the
  values below (FORMAT-009):

  | Group | Label | Kind | Value seen |
  |---|---|---|---|
  | none | Indent block contents | check box | on |
  | none | Indent open and close braces | check box | off |
  | none | Indent case contents | check box | on |
  | none | Indent case contents (when block) | check box | on |
  | none | Indent case labels | check box | on |
  | Label Indentation | Place goto labels in leftmost column; Indent labels normally; Place goto labels one indent less than current | radio buttons (new) | the third |

### Text Editor > C# > Code Style > Formatting > New Lines

**Proposal:** keep.

- **OPTCSHARP-008** (stage: its own round) — The page is built like OPTCSHARP-007. All its settings are check boxes, and
  all were on:

  | Group | Label |
  |---|---|
  | New line options for braces | Place open brace on new line for types |
  | New line options for braces | Place open brace on new line for methods and local functions |
  | New line options for braces | Place open brace on new line for properties, indexers, and events |
  | New line options for braces | Place open brace on new line for property, indexer, and event accessors |
  | New line options for braces | Place open brace on new line for anonymous methods |
  | New line options for braces | Place open brace on new line for control blocks |
  | New line options for braces | Place open brace on new line for anonymous types |
  | New line options for braces | Place open brace on new line for object, collection, array, and with initializers |
  | New line options for braces | Place open brace on new line for lambda expression |
  | New line options for keywords | Place "else" on new line |
  | New line options for keywords | Place "catch" on new line |
  | New line options for keywords | Place "finally" on new line |
  | New line options for expressions | Place members in object initializers on new line |
  | New line options for expressions | Place members in anonymous types on new line |
  | New line options for expressions | Place query expression clauses on new line |

### Text Editor > C# > Code Style > Formatting > Spacing

**Proposal:** keep.

- **OPTCSHARP-009** (stage: its own round) — The page is built like OPTCSHARP-007:

  | Group | Label | Kind | Value seen |
  |---|---|---|---|
  | Set spacing for method declarations | Insert space between method name and its opening parenthesis | check box | off |
  | Set spacing for method declarations | Insert space within parameter list parentheses | check box | off |
  | Set spacing for method declarations | Insert space within empty parameter list parentheses | check box | off |
  | Set spacing for method calls | Insert space between called method name and its opening parenthesis | check box | off |
  | Set spacing for method calls | Insert space within argument list parentheses | check box | off |
  | Set spacing for method calls | Insert space within empty argument list parentheses | check box | off |
  | Set other spacing options | Insert space after keywords in control flow statements | check box | on |
  | Set other spacing options | Insert space within parentheses of expressions | check box | off |
  | Set other spacing options | Insert space within parentheses of type casts | check box | off |
  | Set other spacing options | Insert spaces within parentheses of control flow statements | check box | off |
  | Set other spacing options | Insert space after cast | check box | off |
  | Set other spacing options | Ignore spaces in declaration statements | check box | off |
  | Set spacing for brackets | Insert space before open square bracket | check box | off |
  | Set spacing for brackets | Insert space within empty square brackets | check box | off |
  | Set spacing for brackets | Insert spaces within square brackets | check box | off |
  | Set spacing for delimiters | Insert space after colon for base or interface in type declaration | check box | on |
  | Set spacing for delimiters | Insert space after comma | check box | on |
  | Set spacing for delimiters | Insert space after dot | check box | off |
  | Set spacing for delimiters | Insert space after semicolon in "for" statement | check box | on |
  | Set spacing for delimiters | Insert space before colon for base or interface in type declaration | check box | on |
  | Set spacing for delimiters | Insert space before comma | check box | off |
  | Set spacing for delimiters | Insert space before dot | check box | off |
  | Set spacing for delimiters | Insert space before semicolon in "for" statement | check box | off |
  | Set spacing for operators | Ignore spaces around binary operators; Remove spaces before and after binary operators; Insert space before and after binary operators | radio buttons (new) | the third |

### Text Editor > C# > Code Style > Formatting > Wrapping

**Proposal:** keep.

- **OPTCSHARP-010** (stage: its own round) — The page is built like OPTCSHARP-007:

  | Group | Label | Kind | Value seen |
  |---|---|---|---|
  | none | Leave block on single line | check box | on |
  | none | Leave statements and member declarations on the same line | check box | on |

### Text Editor > C# > Code Style > Naming

**Proposal:** keep.

- **OPTCSHARP-011** (stage: its own round) — At the top stand a text, which says that only the first rule that fits a
  name counts, and the text and link of OPTCSHARP-005. Below is a table of rules in an order that counts (a new kind of
  control), with the columns Reorder, Specification, Required Style and Severity. The rules seen:

  | Specification | Required Style | Severity |
  |---|---|---|
  | Interface | Begins with I | Suggestion |
  | Types | Pascal Case | Suggestion |
  | Non-Field Members | Pascal Case | Suggestion |

  Each rule has an arrow up and an arrow down, disabled where there is nowhere to go, three lists, and at its right end
  a button that removes it. Below the table are a button with a plus, which adds a rule (inferred), and the buttons
  "Manage specifications" and "Manage naming styles"; the dialogs they open were not captured. Rustide checks no names
  yet.

### Text Editor > C# > Completion List

**Proposal:** keep; the product names the page with a trademark, "Completion List" is our name for the feature
(docs/feature-names.md).

- **OPTCSHARP-012** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Completion | Show completion list after a character is typed | check box | on | — | off leaves Ctrl+Space as the way to open it | as on (COMPLETION-001) |
  | Completion | ↳ Show completion list after a character is deleted | check box | off | depends on the one above (inferred) | — | `completion-list.show-after-deleting` (COMPLETION-012) |
  | Completion | Automatically show completion list in argument lists | check box | on | — | — | as on (COMPLETION-005) |
  | Completion | Highlight matching portions of completion list items | check box | on | — | — | as on (COMPLETION-041) |
  | Completion | Show completion item filters | check box | on | — | — | `completion-list.show-item-filters` (COMPLETION-165) |
  | Completion | Automatically complete statement on semicolon | check box | on | — | — | not decided by COMPLETION-066 |
  | Completion | Snippets behavior | radio buttons (new) | Always include snippets | Never include snippets; Always include snippets; Include snippets when ?-Tab is typed after an identifier | — | as seen (COMPLETION-024) |
  | Completion | Enter key behavior: | radio buttons (new) | Never add new line on enter | Never add new line on enter; Only add new line on enter after end of fully typed word; Always add new line on enter | whether Enter also breaks the line after it has completed a word | as seen (COMPLETION-067) |
  | Completion | Show name suggestions | check box | on | — | suggests names for new variables | as on (COMPLETION-009) |
  | Completion | Show items from unimported namespaces | check box | on | — | — | `completion-list.show-unimported-items` (COMPLETION-162) |
  | Completion | Tab twice to insert arguments (experimental) | check box | off | — | writes a call with its arguments | as off |
  | Completion | Show new snippet experience (experimental) | check box | on | — | — | leave out: about the product's change from an old to a new way |

  The page exists with the settings that Rustide has; the others come with what they change.

  The choice between completion mode and suggestion mode is on Text Editor > Advanced (OPTEDITOR-002, OPTIONS-079).

## The order in the tree

C# has: General, Scroll Bars, Tabs, Advanced, Code Style ▸ (General, Formatting ▸ (General, Indentation, New Lines,
Spacing, Wrapping), Naming), Completion List.

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from the captures by eye, so to
within 2 px. The table of preferences, the ordered table of rules and the example in an editor are measured in
[text-editor-visual-basic-code-style.md](text-editor-visual-basic-code-style.md); they look the same here.

| Kind | Pages | Look |
|---|---|---|
| Settings over an example | Formatting > Indentation, New Lines, Spacing, Wrapping | the upper half is a framed list that scrolls, with headings at the left edge and settings 22 px further in, rows 19 px apart; the lower half is a read-only editor in the editor's theme with code for the selected setting |
| Radio buttons | Tabs, Advanced, Completion List | round buttons, 13 px wide, one below the other, 21 or 22 px apart, below a label and indented, or directly in a group |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
- How the settings and an `.editorconfig` file work together: a spec for code style.
