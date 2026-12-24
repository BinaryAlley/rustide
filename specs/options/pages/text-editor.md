# Options: Text Editor

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository). Public documentation, as of December
2026, under https://learn.microsoft.com/en-us/visualstudio/ide/: options-text-editor-general,
options-text-editor-advanced, code-styles-and-code-cleanup, find-code-changes-and-other-history-with-codelens,
options-text-editor-all-languages-tabs and how-to-track-your-code-by-customizing-the-scrollbar; and two pages about an
older version, options-text-editor-all-languages and options-text-editor-file-extension, under
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/

## Summary

The section Text Editor holds how text is shown and edited. This file covers the pages for every file and the group All
Languages; each language has a file of its own, beginning with "text-editor-". The pages General, Scroll Bars and Tabs
have the same settings for every language: they are built once, as All Languages, and used for each. This file is a
catalog: it records what the captured pages contain and what Rustide should do with each. It decides no behavior beyond
that. Each page is built in a round of its own. How to read the tables is explained in
[environment.md](environment.md).

**Proposal:** keep, with the changes named at the pages.

## Requirements

### Text Editor > General

**Proposal:** keep.

- **OPTEDITOR-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Settings | Drag and drop text editing | check box | on | — | selected text can be dragged to another place | `editor.drag-and-drop-text-editing` (TEXTDRAG-043) |
  | Settings | Select subword on double click | check box | off | — | takes a part of a name with capitals inside it, not all of it | `editor.select-subword-on-double-click` (EDITOR-060) |
  | Settings | Cut or Copy the current line without selection | check box | on | — | — | `editor.cut-or-copy-line-without-selection` (EDITOR-071) |
  | Settings | Automatic delimiter highlighting | check box | on | — | marks the brackets that belong together | `editor.automatic-delimiter-highlighting` (BRACKET-030) |
  | Settings | Track changes | check box as a heading | on | — | marks changed lines in the margin | `editor.track-changes` (EDITOR-007) |
  | Settings > Track changes | Tracking mode | list | Git changes | Git changes, File changes (documentation) | — | `editor.change-tracking-mode` (EDITOR-007, EDITOR-133 to EDITOR-135) |
  | Settings | Auto-detect UTF-8 encoding without signature | check box | on | — | looks at the bytes when a file does not say its encoding | `editor.auto-detect-utf8-encoding` (ENCODING-002) |
  | Settings | Follow project coding conventions | check box | on | — | the project's `.editorconfig` goes before these options | `editor.follow-project-coding-conventions` (CONVENTION-001) |
  | Settings | Enable audio cues | check box | off | — | a sound when the caret comes to a line with an error, a warning or a breakpoint | not decided |
  | Settings | Enable mouse click to perform Go to Definition | check box as a heading | on | — | — | `editor.enable-go-to-definition-on-click` (GODEF-007) |
  | Settings > mouse click | Use modifier key: | list | Ctrl | Alt, Ctrl, Ctrl + Alt (documentation) | the key to hold for it | `editor.go-to-definition-click-modifier` (GODEF-007) |
  | Settings > mouse click | Open definition in peek view | check box | off | — | shows the definition inside the document, without going there | `editor.open-definition-in-peek-view` (PEEK-014) |
  | Settings | Enable image hover preview | check box | on | — | shows the image a piece of text names while the pointer is over it | not decided |
  | Settings > Sticky scroll | Group the current scopes within a scrollable region of the editor window | check box | off | — | the first lines of the surrounding blocks stay at the top while scrolling | `editor.sticky-scroll` (STICKY-030) |
  | Settings > Sticky scroll | Maximum sticky lines: | number | 5 | 1 to 100 (decision) | how many of them there are at most | `editor.maximum-sticky-lines` (STICKY-031) |
  | Settings > Sticky scroll | a sentence: they never take more than half of the view | text | — | — | — | in our own words (STICKY-031) |
  | Settings > Sticky scroll | When number of scopes exceeds the maximum: | list | Prefer inner scopes | Prefer outer scopes, Prefer inner scopes (documentation) | which lines are left out | `editor.sticky-lines-to-prefer` (STICKY-032) |
  | Display | View whitespace | check box | off | — | shows spaces and tabs | `editor.view-white-space` (INVISCHAR-004); also a menu row (MENUBAR-031) |
  | Display | Automatically indent when word wrap is enabled | check box | on | — | — | not decided |
  | Display | View bidirectional text control characters | check box | on | — | shows characters that turn the direction of the text, with which code can be made to look like something else | `editor.view-bidirectional-control-characters` (INVISCHAR-013) |
  | Display | View zero-width characters | check box | off | — | shows characters that take no room of their own | `editor.view-zero-width-characters` (INVISCHAR-021) |
  | Display | Enable brace pair colorization | check box | off | — | each level of braces in its own color | `editor.brace-pair-colorization` (BRACKET-030) |
  | Display | Automatically surround selections when typing quotes or brackets | check box | on | — | — | `editor.surround-selections` (EDITOR-124 and question 35 there) |
  | Display | Selection margin | check box | on | — | — | `editor.selection-margin` (EDITOR-009) |
  | Display | Indicator margin | check box | on | — | the strip for breakpoints and bookmarks | `editor.indicator-margin` (EDITOR-003) |
  | Display | Highlight current line | check box | on | — | — | `editor.highlight-current-line` (EDITOR-032) |
  | Display | Show structure guide lines | check box | on | — | — | `editor.show-structure-guide-lines` (EDITOR-020) |
  | Display | Show error squiggles | check box | on | — | — | `editor.show-error-squiggles` (DIAG-035) |
  | Display | Show selection matches | check box | on | — | marks the other places with the selected text | `editor.show-selection-matches` (SYMHIGH-021) |
  | Display | Show file health indicator | check box | on | — | — | planned: there is no indicator yet (EDITOR-045) |
  | Display | Line spacing | list | 1.0 | 1.0, 1.15, 1.5, 2.0, 2.5, 3.0 (documentation) | how high a row is, as a multiple | `editor.line-spacing` (LINESPACE-001) |
  | Display | Show editing context in the editor | check box as a heading | on | — | — | `editor.show-editing-context` (EDITOR-041) |
  | Display > editing context | Line/Col | check box | on | — | — | `editor.show-caret-position` (EDITOR-046) |
  | Display > editing context | Selections | check box | on | — | — | `editor.show-selection-count` (SELCOUNT-006) |
  | Display > editing context | Insert/Overwrite | check box | on | — | — | `editor.show-typing-mode` (OVERWRITE-031) |
  | Display > editing context | Tab/Space | check box | on | — | — | `editor.show-indentation` (EDITOR-047) |
  | Display > editing context | Line endings | check box | on | — | — | `editor.show-line-endings` (EDITOR-048) |

  The page has all these rows, in this order (decision). A row whose setting Rustide does not have yet is shown as
  not implemented (OPTIONS-033). "Sticky scroll" is a frame of its own inside "Settings"; the sentence in it is ours.

### Text Editor > Advanced

**Proposal:** keep; without what is about the product's own inner workings.

- **OPTEDITOR-002** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Difference display mode: | list | Whole line | Whole line, Code contour, Block outline, Mixed outline (documentation) | how changed lines are marked in a comparison | `comparison.display-mode` (COMPARE-091) |
  | none | Show the difference overview margin | check box | off | — | — | `comparison.show-overview-margin`, on by default (COMPARE-092) |
  | none | Responsive code completion | check box | on | — | — | left out: always so (AGENTS.md rule 24) |
  | none | Click to peek in margin: | list | Single click | Single click, Double click, off (documentation) | shows the old text of a change marked in the margin | `comparison.open-from-margin` (COMPARE-094) |
  | none | Word Based Suggestions in files handled by TextMate grammars | check box | on | — | suggests words of the file where there is no language support | planned; the row is called "Word based suggestions in files without language support" (decision) |
  | none | TextMate parser line limit (requires restart): | number | 10000 | — | — | left out: Rustide colors with another parser and has no such limit (SYNTAX-005) |
  | none | Default completion mode: | list | Automatic | Automatic, Tab-only, Last used (documentation) | whether a list opens ready to complete or only suggests | `completion-list.default-mode` (COMPLETION-080) |
  | none | Allow reference hints to displace the caret line | check box | on | — | — | planned |
  | none | Show file level reference hints | check box | off | — | hints about the whole file, at the editor's lower edge | planned |
  | none | Use box selection | check box | off | — | Shift+Alt with the arrows selects a rectangle instead of adding carets | `editor.box-selection` (EDITOR-144) |
  | none | Use adaptive formatting | check box | on | — | takes tabs or spaces from what the file uses already | `editor.adaptive-formatting` (EDITOR-143) |
  | none | Use indexing with Find in Files | check box | on | — | — | planned |
  | frame | Copy rich text on copy/cut | check box as a heading | on | — | the copied text keeps its colors for other programs | `editor.copy-rich-text` on Windows; not implemented on Linux and macOS (EDITOR-145) |
  | frame | Max length: | number | 10240 | 1 to 1000000 (decision) | longer texts are copied without colors | `editor.rich-text-maximum-length` on Windows; not implemented on Linux and macOS (EDITOR-145) |
  | frame | Auto cancel long running auxiliary operations on typing | check box as a heading | on | — | — | left out: always so (AGENTS.md rule 24) |
  | frame | Automatically adjust maximum allowed typing latency | radio button (new) | chosen | one of two | — | left out: not needed |
  | frame | Maximum allowed typing latency in milliseconds: | radio button with a number box behind it (new) | not chosen, box empty | the other of the two | — | left out: not needed |
  | Touchpad and mouse wheel scrolling sensitivity | Vertical scrolling sensitivity (lines per scroll): | number | 3 | 1 to 100 (decision) | — | `editor.vertical-scrolling-sensitivity` (EDITOR-040) |
  | Touchpad and mouse wheel scrolling sensitivity | Horizontal scrolling sensitivity (characters per scroll): | number | 10 | 1 to 100 (decision); the documentation gives 1 as the default | — | `editor.horizontal-scrolling-sensitivity` (EDITOR-040) |
  | none | Editor horizontal scrollbar location: | list | Adjust according to available space | also always in the bottom bar, always above it (documentation) | — | `editor.horizontal-scroll-bar-location` (EDITOR-039) |
  | none | Text formatting method | list | Automatic | Automatic, Ideal, Display (documentation) | — | left out: belongs to the product's way of drawing |
  | none | Text rendering method | list | Automatic | Automatic, ClearType, Greyscale, Aliased (documentation) | how the edges of letters are smoothed | planned |

  The page has all these rows but those that are left out, in this order (decision). A row whose setting Rustide does not
  have yet is shown as not implemented (OPTIONS-033).

### Text Editor > Code Cleanup

**Proposal:** keep.

- **OPTEDITOR-003** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Select Code Cleanup on Save profile: | list | Profile 1 | two profiles (documentation) | a profile is a set of rules to apply | not decided |
  | none | Run Code Cleanup profile on Save | check box | off | — | — | not decided |
  | none | Configure Code Cleanup | link | — | opens the dialog that says what each profile does; not captured | — | not decided |

### Text Editor > File Extension

**Proposal:** keep.

- **OPTEDITOR-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Extension: | text box, label above | empty | — | — | not decided |
  | none | Editor: | list, label above, right of Extension | an editor for Visual Basic | the editors and designers there are | what files with this ending are opened with | not decided |
  | none | Add | button | disabled | needs an extension (inferred) | puts the two above into the table | — |
  | none | Remove | button | disabled | needs a selected row (inferred) | — | — |
  | none | (no label) | table (new) with the columns Extension, Editing Experience | empty | — | — | — |
  | none | Map extensionless files to: | check box | off | — | — | not decided |
  | none | (the editor for them) | list, right of the one above | disabled | depends on the one above; the same choices as Editor | — | not decided |

### Text Editor > Inlay Hints

**Proposal:** keep.

- **OPTEDITOR-005** (stage: its own round) — The page holds one setting:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Show Inlay hints: | list | While Pressing Alt+F1 | — | — | not decided; which hints there are is a matter of each language (OPTCSHARP-004) |

### Text Editor > Reference Hints

**Proposal:** keep, without the hints that come from one vendor's monitoring service and those about the product's own
assistant.

- **OPTEDITOR-006** (stage: its own round) — The page, named with a trademark in the product (OPTIONS-037), holds these
  settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Enable reference hints | check box | on | — | the line of hints above types and members | `editor.show-reference-hints` (REFHINT-040) |
  | none | ↳ Show Test Status (C++, C# and Visual Basic) | check box | on | — | — | not decided |
  | none | ↳ Show Optimize Benchmark | check box | on | — | — | not decided; what it does is not known |
  | none | ↳ Show C# and Visual Basic References | check box | on, disabled | cannot be switched off alone (documentation) | — | not decided |
  | none | ↳ Show JavaScript/TypeScript References | check box | on | — | — | not decided |
  | none | ↳ Show Tested By (C# and Visual Basic) | check box | on | — | — | not decided |
  | none | ↳ left out: two hints from a vendor's monitoring service, requests and exceptions | check box | on | — | — | — |
  | none | ↳ left out: six hints in the files that list MCP servers for the product's assistant | check box | on | — | — | — |

  The features register their hints, so the list has no fixed contents (OPTIONS-070).

### Text Editor > All Languages > General

**Proposal:** keep.

- **OPTEDITOR-007** (stage: its own round) — The page holds these settings. Changing one changes it for every language
  (documentation); a filled square instead of a check mark (a new kind of control) says that the languages differ:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | Statement completion | Auto list members | check box | on | — | opens the completion list while typing | as on (COMPLETION-001) |
  | Statement completion | ↳ Hide advanced members | check box with three states (new) | the languages differ | depends on the one above | leaves rarely used members out of the list | not decided |
  | Statement completion | Parameter information | check box | on | — | shows the parameters while a call is typed | not decided; out of scope in [../../editor/completion-list.md](../../editor/completion-list.md) |
  | Settings | Enable virtual space | check box | off | not together with word wrap | the caret can stand anywhere behind the end of a line | as off (EDITOR-059) |
  | Settings | Word wrap | check box with three states (new) | the languages differ | — | — | as off; no word wrap yet |
  | Settings | ↳ Show visual glyphs for word wrap | check box with three states (new) | the languages differ | depends on the one above | an arrow where a line continues | not decided |
  | Settings | Line numbers | check box with three states (new) | the languages differ | — | — | as on (EDITOR-004) |
  | Settings | Enable single-click URL navigation | check box with three states (new) | the languages differ | — | a click on an address opens it in the browser | SYNTAX-069 colors links; opening them is not decided |
  | Settings | Show Quick Info on hover | check box | on | — | a box about the name under the pointer | `editor.show-symbol-information-on-hover`, one for all languages (SYMINFO-030) |
  | Settings | Navigation bar | check box with three states (new) | the languages differ | — | — | `editor.navigation-bar`, one for all languages, on by default (DOCWELL-047) |
  | Settings | Automatic brace completion | check box with three states (new) | the languages differ | — | — | as on (EDITOR-124) |
  | Settings | Apply Cut or Copy to blank lines when there is no selection | check box | on | — | off leaves the clipboard as it is on an empty line | as on (EDITOR-071) |
  | none | a note: the page sets the options of all languages, those of one language are in the tree | text | — | — | — | — |

### Text Editor > All Languages > Scroll Bars

**Proposal:** keep.

- **OPTEDITOR-008** (stage: its own round) — The page holds these settings, and the note of OPTEDITOR-007 at its end:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Show horizontal scroll bar | check box | on | — | — | as on (EDITOR-039) |
  | none | Show vertical scroll bar | check box | on | — | — | as on (EDITOR-036) |
  | Display | Show annotations over vertical scroll bar | check box | on | — | — | as on (EDITOR-037, EDITOR-038) |
  | Display | ↳ Show changes | check box | on | depends on the one above | — | as on (EDITOR-038) |
  | Display | ↳ Show marks | check box | on | as above | breakpoints and bookmarks | not decided |
  | Display | ↳ Show errors | check box | on | as above | — | not decided |
  | Display | ↳ Show caret position | check box | on | as above | — | as on (EDITOR-037) |
  | Behavior | Use bar mode for vertical scroll bar | radio button (new) | neither is chosen, since the languages differ | one of two | an ordinary scroll bar | as chosen (EDITOR-036) |
  | Behavior | Use map mode for vertical scroll bar | radio button (new) | as above | the other of the two | the scroll bar shows the text in small | not there yet |
  | Behavior | ↳ Show Preview Tooltip | check box | on | disabled while map mode is not chosen (capture of single languages) | — | not there yet |
  | Behavior | ↳ Source overview: | list | Medium | as above | how wide the small text is | not there yet |

### Text Editor > All Languages > Tabs

**Proposal:** keep.

- **OPTEDITOR-009** (stage: its own round) — **Not captured.** The tree lists the page, and the documentation describes
  it like the page of a single language; its settings are those of OPTCSHARP-003, with no radio button chosen where the
  languages differ (inferred from OPTEDITOR-008). The documentation names a line of text that appears when the languages
  differ.

## The order in the tree

Text Editor has: General, Advanced, Code Cleanup, File Extension, Inlay Hints, Reference Hints, All Languages ▸
(General, Scroll Bars, Tabs), then the languages by name (OPTIONS-034).

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from the captures by eye, so to
within 2 px.

| Kind | Pages | Look |
|---|---|---|
| Check box with three states | All Languages > General | a check box, 13 × 13 px, with a filled square, 7 px wide, instead of the check mark |
| Radio buttons in a group | Advanced, All Languages > Scroll Bars | one round button for each choice, 13 px wide, 19 to 22 px apart; none is chosen while the languages differ |
| Radio button with a number box behind it | Advanced | the number, 43 × 18 px, belongs to the choice before it |
| Table | File Extension | a framed table with two columns; here the boxes and buttons that fill it stand above it |

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
