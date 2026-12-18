# Options: Text Editor > XML

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026:
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-text-editor-all-languages,
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-all-languages-tabs,
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-track-your-code-by-customizing-the-scrollbar, and
https://learn.microsoft.com/en-us/visualstudio/xml-tools/options-text-editor-xml-formatting.

## Summary

The group XML in Text Editor holds how XML files are shown, indented, formatted and completed, and where their schemas
come from. The pages General, Scroll Bars and Tabs have the same settings for every language, with values of their own,
and are to be built once, for All Languages, and used for each. This file is a catalog: it records what the captured
pages contain and what Rustide should do with each. It decides no behavior beyond that. Each page is built in a round of
its own, which turns its entry into requirements of its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** keep, because project files, configuration files and documentation are XML.

## Requirements

### Text Editor > XML > General

**Proposal:** keep.

- **OPTXML-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Statement completion | Auto list members | check box | on | — | opens the completion list while typing | for C# as on (COMPLETION-001) |
  | Statement completion | ↳ Hide advanced members | check box | off, disabled | depends on the one above (documentation) | leaves rarely used members out of the list | not decided |
  | Statement completion | Parameter information | check box | on | — | shows the parameters of the call being typed | not decided |
  | Settings | Enable virtual space | check box | off | no effect while word wrap is on (documentation) | the caret can stand beyond the end of a line | as off |
  | Settings | Word wrap | check box | off | — | continues long lines on the next row | as off; word wrap does not exist yet |
  | Settings | ↳ Show visual glyphs for word wrap | check box | off, disabled | depends on the one above | an arrow marks where a line continues | not decided |
  | Settings | Line numbers | check box | off | — | — | always on (EDITOR-004), so different from the value seen |
  | Settings | Enable single-click URL navigation | check box | on | — | a click on a web address opens it | addresses are drawn as links in C# (SYNTAX-069); what a click does is not decided |
  | Settings | Show Quick Info on hover | check box | on | — | — | not decided |
  | Settings | Navigation bar | check box | off, disabled | — | the bar above the text with boxes for types and members | not for XML; planned for code (DOCWELL-020) |
  | Settings | Automatic brace completion | check box | off, disabled | — | — | for C# always on (EDITOR-124) |
  | Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on | — | off keeps the clipboard as it is when the caret's line is empty | as on (EDITOR-071) |

  "Hide advanced members" is disabled although the setting above it is on, and so are the navigation bar and the brace
  completion: this language does not have them.

### Text Editor > XML > Scroll Bars

**Proposal:** keep.

- **OPTXML-002** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Show horizontal scroll bar | check box | on | — | — | always shown (EDITOR-039) |
  | none | Show vertical scroll bar | check box | on | — | — | always shown (EDITOR-036) |
  | Display | Show annotations over vertical scroll bar | check box | on | — | — | always shown, as far as they exist (EDITOR-037, EDITOR-038) |
  | Display | ↳ Show changes | check box | on | depends on "Show annotations" (inferred) | — | as on (EDITOR-038) |
  | Display | ↳ Show marks | check box | on | as above | breakpoints and bookmarks | do not exist yet |
  | Display | ↳ Show errors | check box | on | as above | errors, warnings and suggestions | do not exist in the bar yet |
  | Display | ↳ Show caret position | check box | on | as above | — | as on (EDITOR-037) |
  | Behavior | Use bar mode for vertical scroll bar; Use map mode for vertical scroll bar | radio buttons (new) | map mode | — | map mode shows the whole file in small instead of a plain bar | bar mode only (EDITOR-036) |
  | Behavior | ↳ Show Preview Tooltip | check box | on | depends on map mode | shows the code at the pointer's place in the bar | not decided |
  | Behavior | ↳ Source overview: | list | Medium | depends on map mode; the list was not captured open | how wide the small picture of the file is | not decided |

  The operator uses the map mode here, so this capture shows the settings that depend on it enabled.

### Text Editor > XML > Tabs

**Proposal:** keep.

- **OPTXML-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Indenting | None; Block; Smart | radio buttons (new) | Smart | — | None: a new line starts at the first column; Block: like the line above; Smart: as the language needs | Smart for C#, Block for languages without rules of their own (EDITOR-066, EDITOR-129) |
  | Tab | Tab size: | number | 4 | — | columns of a tab character | as seen (EDITOR-030) |
  | Tab | Indent size: | number | 4 | — | columns of one level | as seen (EDITOR-030) |
  | Tab | Insert spaces; Keep tabs | radio buttons (new) | Keep tabs | — | — | follows the file; a choice for each open document in the bottom bar (EDITOR-067, EDITOR-118) |
  | Tab | a note that indentation found in a file can win over these settings, and where to switch that off (Text Editor > Advanced) | text | — | — | — | — |

### Text Editor > XML > Formatting

**Proposal:** keep.

- **OPTXML-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Attributes | Preserve manual attribute formatting; Align attributes each on a separate line | radio buttons (new) | Preserve | — | the second puts each further attribute below the first one | not decided |
  | Auto Reformat | On paste from clipboard | check box | on | — | — | not decided |
  | Auto Reformat | On completion of end tag | check box | on | — | — | not decided |
  | Mixed Content | Format mixed content by default | check box | on | — | also formats elements that hold both text and markup, unless the file says that its spaces count | not decided |

### Text Editor > XML > Miscellaneous

**Proposal:** keep.

- **OPTXML-005** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Auto insert | Close tags | check box | on | — | — | not decided |
  | Auto insert | Attribute quotes | check box | on | — | inserts the equals sign and both quotes and puts the caret between them | not decided |
  | Auto insert | Namespace declarations | check box | on | — | adds them where they are needed | not decided |
  | Auto insert | Other markup (Comments, CDATA) | check box | on | — | completes the ends of comments, CDATA and the like | not decided |
  | Network | Automatically download DTDs and schemas | check box | off | on by default (documentation) | fetches them from the web addresses a file names | not decided |
  | Outlining | Enter outlining mode when files open | check box | on | — | — | for C# as on (EDITOR-010) |
  | Caching | Schemas | text box with "Browse..." | a folder of the product's installation | — | the folder of the schema files | not decided |

  Opening a file that names a schema must not lead to network access without the user wanting it. Off, the value seen,
  is the better default for Rustide (proposal).

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from pixel rows and columns of
the captures.

| Kind | Pages (capture) | Look |
|---|---|---|
| Radio buttons | Scroll Bars, Tabs, Formatting (0167 to 0169) | round buttons, 13 px wide, the label 3 px after them, one below the other, 22 to 25 px apart on the pages Tabs (0162); on other pages two of them side by side; always one is chosen |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
