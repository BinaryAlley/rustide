# Options: Text Editor > XAML

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026:
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-text-editor-all-languages,
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages-tabs,
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-track-your-code-by-customizing-the-scrollbar, and
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-text-editor-xaml-formatting.

## Summary

The group XAML in Text Editor holds how XAML files are shown, indented, formatted and completed. The pages General,
Scroll Bars and Tabs have the same settings for every language, with values of their own, and are to be built once, for
All Languages, and used for each. This file is a catalog: it records what the captured pages contain and what Rustide
should do with each. It decides no behavior beyond that. Each page is built in a round of its own, which turns its entry
into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** keep, because XAML is the language of the user interfaces of .NET.

## Requirements

### Text Editor > XAML > General

**Proposal:** keep.

- **OPTXAML-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Statement completion | Auto list members | check box | off, disabled | — | opens the completion list while typing | for C# as on (COMPLETION-001) |
  | Statement completion | ↳ Hide advanced members | check box | off, disabled | depends on the one above (documentation) | leaves rarely used members out of the list | not decided |
  | Statement completion | Parameter information | check box | off, disabled | — | shows the parameters of the call being typed | not decided |
  | Settings | Enable virtual space | check box | off | no effect while word wrap is on (documentation) | the caret can stand beyond the end of a line | as off |
  | Settings | Word wrap | check box | off | — | continues long lines on the next row | as off; word wrap does not exist yet |
  | Settings | ↳ Show visual glyphs for word wrap | check box | on, disabled | depends on the one above | an arrow marks where a line continues | not decided |
  | Settings | Line numbers | check box | on | — | — | always on (EDITOR-004) |
  | Settings | Enable single-click URL navigation | check box | off | — | a click on a web address opens it | addresses are drawn as links in C# (SYNTAX-069); what a click does is not decided |
  | Settings | Show Quick Info on hover | check box | on | — | — | not decided |
  | Settings | Navigation bar | check box | on | — | the bar above the text with boxes for types and members | as on in the plan (DOCWELL-020) |
  | Settings | Automatic brace completion | check box | off, disabled | — | — | for C# always on (EDITOR-124) |
  | Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on | — | off keeps the clipboard as it is when the caret's line is empty | as on (EDITOR-071) |

  The group Statement completion and the brace completion are disabled as a whole: this language does not let the
  general settings decide them.

### Text Editor > XAML > Scroll Bars

**Proposal:** keep.

- **OPTXAML-002** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Show horizontal scroll bar | check box | on | — | — | always shown (EDITOR-039) |
  | none | Show vertical scroll bar | check box | on | — | — | always shown (EDITOR-036) |
  | Display | Show annotations over vertical scroll bar | check box | on | — | — | always shown, as far as they exist (EDITOR-037, EDITOR-038) |
  | Display | ↳ Show changes | check box | on | depends on "Show annotations" (inferred) | — | as on (EDITOR-038) |
  | Display | ↳ Show marks | check box | on | as above | breakpoints and bookmarks | do not exist yet |
  | Display | ↳ Show errors | check box | on | as above | errors, warnings and suggestions | do not exist in the bar yet |
  | Display | ↳ Show caret position | check box | on | as above | — | as on (EDITOR-037) |
  | Behavior | Use bar mode for vertical scroll bar; Use map mode for vertical scroll bar | radio buttons (new) | bar mode | — | map mode shows the whole file in small instead of a plain bar | bar mode only (EDITOR-036) |
  | Behavior | ↳ Show Preview Tooltip | check box | on, disabled | depends on map mode | shows the code at the pointer's place in the bar | not decided |
  | Behavior | ↳ Source overview: | list | Medium, disabled | depends on map mode; the list was not captured open | how wide the small picture of the file is | not decided |

### Text Editor > XAML > Tabs

**Proposal:** keep.

- **OPTXAML-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Indenting | None; Block; Smart | radio buttons (new) | Smart | — | None: a new line starts at the first column; Block: like the line above; Smart: as the language needs | Smart for C#, Block for languages without rules of their own (EDITOR-066, EDITOR-129) |
  | Tab | Tab size: | number | 4 | — | columns of a tab character | as seen (EDITOR-030) |
  | Tab | Indent size: | number | 4 | — | columns of one level | as seen (EDITOR-030) |
  | Tab | Insert spaces; Keep tabs | radio buttons (new) | Insert spaces | — | — | follows the file; a choice for each open document in the bottom bar (EDITOR-067, EDITOR-118) |
  | Tab | a note that indentation found in a file can win over these settings, and where to switch that off (Text Editor > Advanced) | text | — | — | — | — |

### Text Editor > XAML > Formatting > General

**Proposal:** keep.

- **OPTXAML-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Auto-Formatting Events | On completion of end tag or simple tag | check box | on | — | formats when such a tag has been typed | not decided |
  | Auto-Formatting Events | On completion of start tag | check box | on | — | as above | not decided |
  | Auto-Formatting Events | On paste from clipboard | check box | on | — | — | not decided |
  | Quotation Mark Style | Double quotes ("); Single quotes (') | radio buttons (new) | Double quotes | — | the quotes around attribute values that are added from then on | not decided |
  | Tag Wrapping | Wrap tags that exceed specified length | check box | off | — | — | not decided |
  | Tag Wrapping | ↳ Length: | number with arrows (new) | 120, disabled | depends on the one above | characters in a line; a line can still get longer | not decided |

### Text Editor > XAML > Formatting > Spacing

**Proposal:** keep.

- **OPTXAML-005** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Attribute Spacing | Preserve new lines and spaces between attributes; Insert a single space between attributes; Position each attribute on a separate line | radio buttons (new) | Preserve | — | — | not decided |
  | Attribute Spacing | ↳ Position first attribute on same line as start tag | check box | on, disabled | depends on the third choice | — | not decided |
  | Element Spacing | Preserve new lines in content; Collapse multiple empty lines in content to a single line; Remove empty lines in content | radio buttons (new) | Preserve | — | — | not decided |

### Text Editor > XAML > Miscellaneous

**Proposal:** keep.

- **OPTXAML-006** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Auto Insert | Closing tags | check box | on | — | — | not decided |
  | Auto Insert | Attribute quotes | check box | on | — | — | not decided |
  | Auto Insert | Closing braces for MarkupExtensions | check box | on | — | — | not decided |
  | Auto Insert | Commas to separate MarkupExtension parameters | check box | on | — | — | not decided |
  | Errors and Warnings | Warn about types and properties that the project's lowest target platform version does not have | check box | on | — | — | not decided |
  | Errors and Warnings | Show errors detected by the XAML designer | check box | on | — | — | not decided; needs the designer ([xaml-designer.md](xaml-designer.md)) |
  | Code Generation | Capitalize event handler method name | check box | off | — | — | not decided |
  | Preview | Show inline color previews | check box | on | — | — | not decided |

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Radio buttons | Scroll Bars, Tabs, Formatting (0161 to 0164) | round buttons, 13 px wide, the label 3 px after them, one below the other, 22 to 25 px apart on the pages Tabs (0162); on other pages two of them side by side; always one is chosen |
| Number with arrows | Formatting > General (0163) | a number box, here 41 × 23 px, the digits left-aligned, with two small arrow buttons above each other at its right end, 14 to 17 px wide |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
