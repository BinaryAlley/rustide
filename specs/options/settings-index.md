# Settings by feature

Observed in: nothing of its own; the values seen are from the specs of the pages
Observer: agent session, 2026-12-18
Sources: the specs in [pages/](pages/) and the specs of the features; no captures beyond theirs.

## Summary

This table says which settings belong to a feature, so that whoever builds the feature builds them with it (AGENTS.md
rule 57). It lists the settings on the pages of the options window that change something Rustide does today or will do
by a spec that is being built. Look up the feature, then read the requirement and the page. The table decides nothing:
the requirement and the page's spec do. When a feature's spec or the state of a setting changes, its row changes too.

## How to read it

- **Setting**: the label on the page, or our own words where the label was a sentence or held a product name.
- **Page**: the place in the options window and the id of its spec. "For each language" means that every language has
  the setting on its own pages, and All Languages sets it for all (OPTEDITOR-007 to OPTEDITOR-009); the page named is
  the one whose spec describes the setting.
- **Requirement**: what describes the behavior the setting changes.
- **Default per spec**: what the feature does by its spec, and so the default of the setting. "Not given" means that the
  spec has the behavior but leaves this point open: ask, do not guess (AGENTS.md rule 5).
- **Seen**: the value in the captures. The operator's values are Rustide's defaults (operator,
  2026-12-18); a difference that remains is marked.
- **State**: "setting exists": registered with the settings registry. "Fixed in the spec": a spec describes the behavior
  in one way only; with the setting, the other ways come too. For some the spec asks for the setting itself, which the
  note says. "Behavior missing": no spec has the behavior; it needs one first.

A setting that depends on one whose behavior is missing has no row of its own; it is on the page.

## The settings

| Feature | Setting | Page | Requirement | Default per spec | Seen | State | Note |
|---|---|---|---|---|---|---|---|
| Editor | Font | [Environment > Fonts and Colors](pages/environment.md), OPTENV-007 | EDITOR-026 | Cascadia Mono | Cascadia Mono | fixed in the spec | — |
| Editor | Font size | [Environment > Fonts and Colors](pages/environment.md), OPTENV-007 | EDITOR-026 | 10 | 10 | fixed in the spec | — |
| Editor | Drag and drop text editing | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | TEXTDRAG-043 | on | on | setting exists | `editor.drag-and-drop-text-editing` |
| Editor | Select subword on double click | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-060 | off | off | setting exists | `editor.select-subword-on-double-click` |
| Editor | Cut or Copy the current line without selection | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-071 | on | on | setting exists | `editor.cut-or-copy-line-without-selection` |
| Editor | Apply Cut or Copy to blank lines when there is no selection | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | EDITOR-071 | on | on | fixed in the spec | for each language |
| Editor | Automatic delimiter highlighting | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | BRACKET-010 to BRACKET-015, BRACKET-030 | on | on | setting exists | `editor.automatic-delimiter-highlighting` |
| Editor | Track changes | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-007 | on | on | setting exists | `editor.track-changes` |
| Editor | Tracking mode | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-007, EDITOR-133 to EDITOR-135 | Git changes | Git changes | setting exists | `editor.change-tracking-mode` |
| Editor | Auto-detect UTF-8 encoding without signature | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | ENCODING-002 | on | on | setting exists | `editor.auto-detect-utf8-encoding` |
| Editor | Follow project coding conventions | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | CONVENTION-001 | on | on | setting exists | `editor.follow-project-coding-conventions` |
| Editor | Sticky scroll | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | STICKY-030 | off | off | setting exists | `editor.sticky-scroll` |
| Editor | Maximum sticky lines | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | STICKY-031 | 5 | 5 | setting exists | `editor.maximum-sticky-lines` |
| Editor | When number of scopes exceeds the maximum | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | STICKY-032 | Prefer inner scopes | Prefer inner scopes | setting exists | `editor.sticky-lines-to-prefer` |
| Editor | View whitespace | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | INVISCHAR-001 to INVISCHAR-004 | off | off | setting exists | `editor.view-white-space`; also the menu row of MENUBAR-031 |
| Editor | View bidirectional text control characters | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | INVISCHAR-010 to INVISCHAR-013 | on | on | setting exists | `editor.view-bidirectional-control-characters`; protects against code that looks like something else |
| Editor | View zero-width characters | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | INVISCHAR-020, INVISCHAR-021 | off | off | setting exists | `editor.view-zero-width-characters` |
| Editor | Automatically surround selections when typing quotes or brackets | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-124 | on | on | setting exists | `editor.surround-selections` |
| Editor | Selection margin | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-009 | on | on | setting exists | `editor.selection-margin` |
| Editor | Indicator margin | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-003 | on | on | setting exists | `editor.indicator-margin` |
| Editor | Highlight current line | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-032 | on | on | setting exists | `editor.highlight-current-line` |
| Editor | Show structure guide lines | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-020 | on | on | setting exists | `editor.show-structure-guide-lines` |
| Editor | Show guides for declaration level constructs | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-020 | on | on | fixed in the spec | — |
| Editor | Show guides for code level constructs | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-020 | on | on | fixed in the spec | — |
| Editor | Show guides for comments and preprocessor regions | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-020 | off | off | fixed in the spec | — |
| Editor | Show selection matches | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | SYMHIGH-021 | on | on | setting exists | `editor.show-selection-matches` |
| Editor | Enable mouse click to perform Go to Definition | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | GODEF-007 | on | on | setting exists | `editor.enable-go-to-definition-on-click` |
| Editor | Use modifier key for mouse-click navigation | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | GODEF-007 | Ctrl | Ctrl | setting exists | `editor.go-to-definition-click-modifier` |
| Editor | Open definition in peek view | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | PEEK-014 | off | off | setting exists | `editor.open-definition-in-peek-view` |
| Editor | Show file health indicator | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-045, DIAG-061 | on | on | setting exists | `editor.show-file-health-indicator` |
| Editor | Line spacing | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | LINESPACE-001 | 1.0 | 1.0 | setting exists | `editor.line-spacing` |
| Editor | Show editing context in the editor | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-041 | on | on | setting exists | `editor.show-editing-context` |
| Editor | Line/Col | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-046 | on | on | setting exists | `editor.show-caret-position` |
| Editor | Selections | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | SELCOUNT-006 | on | on | setting exists | `editor.show-selection-count` |
| Editor | Insert/Overwrite | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | OVERWRITE-031 | on | on | setting exists | `editor.show-typing-mode` |
| Editor | Tab/Space | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-047 | on | on | setting exists | `editor.show-indentation` |
| Editor | Line endings | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | EDITOR-048 | on | on | setting exists | `editor.show-line-endings` |
| Editor | Use box selection | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | EDITOR-144 | off | off | setting exists | `editor.box-selection` |
| Editor | Use adaptive formatting | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | EDITOR-143 | on | on | setting exists | `editor.adaptive-formatting` |
| Editor | Copy rich text on copy/cut | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | EDITOR-145 | on | on | setting exists | `editor.copy-rich-text`, and `editor.rich-text-maximum-length` for its Max length, 10240; on Windows only |
| Editor | Vertical scrolling sensitivity (lines per scroll) | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | EDITOR-040 | 3 | 3 | setting exists | `editor.vertical-scrolling-sensitivity` |
| Editor | Horizontal scrolling sensitivity (characters per scroll) | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | EDITOR-040 | 10 | 10 | setting exists | `editor.horizontal-scrolling-sensitivity` |
| Editor | Editor horizontal scrollbar location | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | EDITOR-039 | Adjust according to available space | Adjust according to available space | setting exists | `editor.horizontal-scroll-bar-location` |
| Editor | Text rendering method | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | — | — | Automatic | behavior missing | — |
| Editor | Enable virtual space | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | EDITOR-059 | off | off | fixed in the spec | for each language; column carets are apart from it (EDITOR-116) |
| Editor | Word wrap | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | — | — | off for C# | behavior missing | for each language; out of scope in text-editor.md |
| Editor | Line numbers | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | EDITOR-004 | on | on for C# | fixed in the spec | for each language; the editor model already has the switch, but nothing sets it |
| Editor | Enable single-click URL navigation | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | — | — | on for C# | behavior missing | SYNTAX-069 only colors addresses |
| Editor | Navigation bar | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | DOCWELL-047 | on | on for C# | setting exists | `editor.navigation-bar`, one for all languages; per-language pages are not built yet |
| Editor | Automatic brace completion | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | EDITOR-124 | on | on for C# | fixed in the spec | for each language |
| Editor | Show horizontal scroll bar | [Text Editor > All Languages > Scroll Bars](pages/text-editor.md), OPTEDITOR-008 | EDITOR-039 | on | on | fixed in the spec | for each language |
| Editor | Show vertical scroll bar | [Text Editor > All Languages > Scroll Bars](pages/text-editor.md), OPTEDITOR-008 | EDITOR-036 | on | on | fixed in the spec | for each language |
| Editor | Show annotations over vertical scroll bar | [Text Editor > All Languages > Scroll Bars](pages/text-editor.md), OPTEDITOR-008 | EDITOR-037, EDITOR-038 | on | on | fixed in the spec | for each language |
| Editor | Show changes | [Text Editor > All Languages > Scroll Bars](pages/text-editor.md), OPTEDITOR-008 | EDITOR-038 | on | on | fixed in the spec | for each language |
| Editor | Show caret position | [Text Editor > All Languages > Scroll Bars](pages/text-editor.md), OPTEDITOR-008 | EDITOR-037 | on | on | fixed in the spec | for each language |
| Editor | Show marks | [Text Editor > All Languages > Scroll Bars](pages/text-editor.md), OPTEDITOR-008 | — | — | on | behavior missing | breakpoints and bookmarks |
| Editor | Show errors | [Text Editor > All Languages > Scroll Bars](pages/text-editor.md), OPTEDITOR-008 | DIAG-060 | on | on | setting exists, no page yet | `editor.show-errors-in-scroll-bar`, one for all languages |
| Editor | Bar mode or map mode for the vertical scroll bar | [Text Editor > All Languages > Scroll Bars](pages/text-editor.md), OPTEDITOR-008 | EDITOR-036 | bar mode | bar mode for C# | fixed in the spec | map mode is out of scope in text-editor.md |
| Editor | Indenting: None, Block or Smart | [Text Editor > C# > Tabs](pages/text-editor-csharp.md), OPTCSHARP-003 | EDITOR-129 | Smart for C#, Block without a language | Smart | fixed in the spec | for each language |
| Editor | Tab size | [Text Editor > C# > Tabs](pages/text-editor-csharp.md), OPTCSHARP-003 | EDITOR-030 | 4 | 4 | fixed in the spec | for each language; the editor model already has the value, but nothing sets it |
| Editor | Indent size | [Text Editor > C# > Tabs](pages/text-editor-csharp.md), OPTCSHARP-003 | EDITOR-030 | 4 | 4 | fixed in the spec | as above |
| Editor | Insert spaces or Keep tabs | [Text Editor > C# > Tabs](pages/text-editor-csharp.md), OPTCSHARP-003 | EDITOR-067, EDITOR-118 | spaces, unless the file uses tabs | Insert spaces | fixed in the spec | for each language |
| Editor | Enter outlining mode when files open | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-013 | on | on | fixed in the spec | — |
| Editor | Collapse #regions on file open | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-150 | on | on | setting exists | `editor.collapse-regions-on-file-open` |
| Editor | Collapse usings on file open | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-013 | not given | off | behavior missing | — |
| Editor | Show outlining for declaration level constructs | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-013 | on | on | fixed in the spec | — |
| Editor | Show outlining for code level constructs | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-088 | on | on | fixed in the spec | — |
| Editor | Show outlining for comments and preprocessor regions | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-013, EDITOR-089, EDITOR-090 | on | on | fixed in the spec | — |
| Editor | Collapse #regions when collapsing to definitions | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-075 | off | off | fixed in the spec | Collapse to Definitions is not there yet, so the page shows it in the not-implemented red |
| Editor | Collapse local functions when collapsing to definitions | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | EDITOR-075 | not given | off | behavior missing | — |
| Editor | Show procedure line separators | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | off | behavior missing | — |
| Editor | Automatically format when typing | [Text Editor > C# > Code Style > Formatting > General](pages/text-editor-csharp.md), OPTCSHARP-006 | FORMAT-010 | on | on | setting exists | `csharp.format-when-typing` |
| Editor | Automatically format statement on ; | [Text Editor > C# > Code Style > Formatting > General](pages/text-editor-csharp.md), OPTCSHARP-006 | FORMAT-010, COMPLETION-066 | on | on | setting exists | `csharp.format-statement-on-semicolon` |
| Editor | Automatically format block on } | [Text Editor > C# > Code Style > Formatting > General](pages/text-editor-csharp.md), OPTCSHARP-006 | FORMAT-010 | on | on | setting exists | `csharp.format-block-on-closing-brace` |
| Editor | Automatically format on return | [Text Editor > C# > Code Style > Formatting > General](pages/text-editor-csharp.md), OPTCSHARP-006 | FORMAT-010 | on | on | setting exists | `csharp.format-on-return` |
| Editor | Automatically format on paste | [Text Editor > C# > Code Style > Formatting > General](pages/text-editor-csharp.md), OPTCSHARP-006 | FORMAT-010 | on | on | setting exists | `csharp.format-on-paste` |
| Editor | Run Code Cleanup profile on Save | [Text Editor > Code Cleanup](pages/text-editor.md), OPTEDITOR-003 | — | — | off | behavior missing | the button is out of scope in EDITOR-045 |
| Completion list | Auto list members | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | COMPLETION-001 | on | on | fixed in the spec | for each language |
| Completion list | Hide advanced members | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | — | — | off for C# | behavior missing | for each language |
| Completion list | Parameter information | [Text Editor > C# > General](pages/text-editor-csharp.md), OPTCSHARP-001 | PARAMINFO-004 | on | on | setting exists | `parameter-info.show-while-typing`; other languages have no such box |
| Completion list | Default completion mode | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | COMPLETION-080 | Automatic | Automatic | setting exists | `completion-list.default-mode` |
| Completion list | Show completion list after a character is typed | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-001 | on | on | fixed in the spec | — |
| Completion list | Show completion list after a character is deleted | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-012 | off | off | setting exists | `completion-list.show-after-deleting` |
| Completion list | Automatically show completion list in argument lists | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-005 | on | on | fixed in the spec | — |
| Completion list | Highlight matching portions of completion list items | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-041 | on | on | fixed in the spec | — |
| Completion list | Show completion item filters | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-165 | on | on | setting exists | `completion-list.show-item-filters` |
| Completion list | Automatically complete statement on semicolon | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-066 | not given | on | fixed in the spec | the spec lets `;` commit the item and leaves the rest to the editor |
| Completion list | Snippets behavior | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-024 | always | Always include snippets | fixed in the spec | — |
| Completion list | Enter key behavior | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-067 | Never add new line on enter | Never add new line on enter | fixed in the spec | — |
| Completion list | Show name suggestions | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-009 | on | on | fixed in the spec | — |
| Completion list | Show items from unimported namespaces | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | COMPLETION-162 | on | on | setting exists | `completion-list.show-unimported-items`; the expander button changes it for the open list |
| Completion list | Tab twice to insert arguments (experimental) | [Text Editor > C# > Completion List](pages/text-editor-csharp.md), OPTCSHARP-012 | — | — | off | behavior missing | — |
| Completion list | Show completion list (in regular expressions) | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | COMPLETION-182 | on | on | fixed in the spec | `csharp.show-completion-in-regular-expressions`; the language host does not offer the items yet, so the page shows it in the not-implemented red |
| Coloring | Color Theme | [Environment > General](pages/environment.md), OPTENV-001 | OPTIONS-075 | Dark | Dark | fixed in the spec | only one theme exists |
| Coloring | Item foreground, item background, Bold (for each display item) | [Environment > Fonts and Colors](pages/environment.md), OPTENV-007 | SYNTAX-001 | from the theme | from the theme | fixed in the spec | — |
| Coloring | Enable brace pair colorization | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | BRACKET-020 to BRACKET-023, BRACKET-030 | off | off | setting exists | `editor.brace-pair-colorization` |
| Coloring | Colorize regular expressions | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | SYNTAX-070, SYNTAX-091 | on | on | fixed in the spec | `csharp.colorize-regular-expressions` |
| Coloring | Colorize JSON strings | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | SYNTAX-071, SYNTAX-091 | on | on | fixed in the spec | `csharp.colorize-json-strings` |
| Coloring | Strike out obsolete symbols | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | SYNTAX-073 | on | on | fixed in the spec | `csharp.strike-out-obsolete-symbols`; the language host does not report obsolete names yet |
| Coloring | Fade out unused usings | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | SYNTAX-089 | on | on | fixed in the spec | `csharp.fade-out-unused-usings` |
| Coloring | Fade out unused members | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | on | behavior missing | not observed; in the not-implemented red (SYNTAX-089) |
| Coloring | Fade out unreachable code | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | SYNTAX-089 | on | on | fixed in the spec | `csharp.fade-out-unreachable-code` |
| Tabs | Set tab layout | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-001 | Top | Top | fixed in the spec | tabs at the left or right are out of scope |
| Tabs | Insert new tabs to the right of existing tabs | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-004 | off | off | setting exists | `document-well.insert-new-tabs-to-the-right` |
| Tabs | Show tabs in multiple rows | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-034, DOCWELL-062 | off, then as chosen last | off | setting exists | `document-well.show-tabs-in-multiple-rows` |
| Tabs | Toggle multiple rows with mouse wheel | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-034, DOCWELL-062 | on | on | setting exists | `document-well.toggle-multiple-rows-with-mouse-wheel` |
| Tabs | Bold text on selected tabs | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-024 | on | on | fixed in the spec | the operator's choice; the product's default is off |
| Tabs | Minimum tab width | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-008 | 60 | 60 | fixed in the spec | `document-well.minimum-tab-width` |
| Tabs | Maximum tab width | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-008 | 215 | 215 | fixed in the spec | `document-well.maximum-tab-width` |
| Tabs | Show Close button on document tabs | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-010 | on | on | fixed in the spec | — |
| Tabs | Show Close button in the document well | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-015 | off | off | fixed in the spec | — |
| Tabs | Show invisible tabs in italic in tab dropdown menu | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-031 | off | off | fixed in the spec | — |
| Tabs | Dirty indicator | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-009 | "\*" | Default (\*) | fixed in the spec | — |
| Tabs | Colorize document tabs by | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-013, DOCWELL-039 to DOCWELL-041 | on, File extension | on, File extension | fixed in the spec | `document-well.color-tabs-by`; rules by regular expression are not specified |
| Tabs | Show pinned tabs in a separate row | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-027 | off | off | fixed in the spec | `document-well.pinned-tabs-have-their-own-row` |
| Tabs | Show Pin button on unpinned tabs | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-011 | on | on | fixed in the spec | — |
| Tabs | Allow new files to be opened in the preview tab | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-053 | not given | on | setting exists | `document-well.open-new-files-as-preview` |
| Tabs | Preview selected files in Find Results | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-053 | not given | on | setting exists | `document-well.preview-files-in-find-results` |
| Docking | Close button affects active tool window only | [Environment > General](pages/environment.md), OPTENV-022 | DOCK-025 | on | on | setting exists | `docking.close-button-affects-active-tool-window-only` |
| Docking | Auto Hide button affects active tool window only | [Environment > General](pages/environment.md), OPTENV-001 | DOCK-041 | off | off | fixed in the spec | — |
| Docking | Show auto-hidden windows on mouse over | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCK-033 | off | off | fixed in the spec | `docking.show-auto-hidden-windows-on-hover` |
| Docking | Keep the auto-hide flyout open when it loses focus | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCK-033 | off | off | fixed in the spec | — |
| Docking | Floating tool windows always stay on top of the main window | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCK-031 | on | on | fixed in the spec | — |
| Docking | Floating tab wells always stay on top of the main window | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | DOCWELL-075 | not given | off | setting exists | `document-well.floating-documents-stay-on-top` |
| Main window | Apply title case styling to menu bar | [Environment > General](pages/environment.md), OPTENV-021 | MENUBAR-001 | on | on | setting exists | `environment.title-case-menu-bar` |
| Main window | Use compact menu and search bar | [Environment > General](pages/environment.md), OPTENV-001 | MAINWIN-005, MAINWIN-009 | on | on | fixed in the spec | after a restart |
| Main window | Show status bar | [Environment > General](pages/environment.md), OPTENV-001 | MAINWIN-033 | on | on | fixed in the spec | after a restart in the product |
| Main window | Items to show in Window menu | [Environment > General](pages/environment.md), OPTENV-026 | DOCK-037 | 10 | 10 | setting exists | `environment.window-menu-item-count` |
| Main window | Items to show in recently used files list | [Environment > General](pages/environment.md), OPTENV-020 | RECENTSLN-003 | 10 | 10 | setting exists | `environment.recent-item-count`, for the recent solutions; Recent Files is missing |
| Main window | On startup, open | [Environment > General](pages/environment.md), OPTENV-001 | — | — | Start window | behavior missing | — |
| Main window | Light or dark tooltips | [Environment > General](pages/environment.md), OPTENV-023 | GITBASE-064 | light | not on the page | setting exists | added by us (OPTIONS-079); `environment.tooltip-colors` |
| Navigation history | none found | — | NAVHIST-001 | — | — | — | the captured pages have no setting for it |
| Undo | Display warning when global undo will modify edited files | [Environment > Documents](pages/environment.md), OPTENV-004 | UNDOREDO-050 | on | on | fixed in the spec | switches off a question, so for the user only (OPTIONS-081) |
| Documents and changes from outside | Detect when file is changed outside the environment | [Environment > Documents](pages/environment.md), OPTENV-004 | OUTSIDE-090 | on | on | fixed in the spec | the spec asks for the setting |
| Documents and changes from outside | Reload modified files unless there are unsaved changes | [Environment > Documents](pages/environment.md), OPTENV-004 | OUTSIDE-010, OUTSIDE-090 | on | on | fixed in the spec | the spec asks for the setting |
| Documents and changes from outside | Allow editing of read-only files; warn when attempting to save | [Environment > Documents](pages/environment.md), OPTENV-004 | OUTSIDE-043, OUTSIDE-090 | on | on | fixed in the spec | the spec asks for the setting |
| Documents and changes from outside | Open file using directory of currently active document | [Environment > Documents](pages/environment.md), OPTENV-004 | FILECMD-015 | not given | on | fixed in the spec | the spec does not say in which folder the picker opens |
| Documents and changes from outside | Check for consistent line endings on load | [Environment > Documents](pages/environment.md), OPTENV-004 | — | — | off | behavior missing | — |
| Documents and changes from outside | Save documents as Unicode when data cannot be saved in codepage | [Environment > Documents](pages/environment.md), OPTENV-004 | — | — | off | behavior missing | — |
| Documents and changes from outside | Automatically save files when Rustide is in the background | [Environment > Documents](pages/environment.md), OPTENV-004 | — | — | off | behavior missing | — |
| Documents and changes from outside | Save files with a specific encoding | [Environment > Documents](pages/environment.md), OPTENV-004 | OUTSIDE-016 | off: a file keeps its encoding | off | fixed in the spec | — |
| Documents and changes from outside | Save AutoRecover information every (minutes) | [Environment > AutoRecover](pages/environment.md), OPTENV-003 | RECOVER-060 | on, 5 | on, 5 | setting exists | `recovery.keep-unsaved-work`, `recovery.interval-minutes` |
| Documents and changes from outside | Keep AutoRecover information for (days) | [Environment > AutoRecover](pages/environment.md), OPTENV-003 | RECOVER-060 | 7 | 7 | setting exists | `recovery.days-kept` |
| Documents and changes from outside | Reopen documents on solution load | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | SOLSTATE-020, SOLSTATE-050 | on | on | setting exists | `documents.reopen-with-solution` |
| Solution Explorer | Track Active Item in Solution Explorer | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | SETOOL-012 | off | off | fixed in the spec | the toolbar button does it on request |
| Solution Explorer | Restore Solution Explorer project hierarchy state on solution load | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | SOLSTATE-040, SOLSTATE-050 | on | on | setting exists | `solution-explorer.restore-expanded-nodes` |
| Solution Explorer | Open project files with double-click or the Enter key when supported | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | SETREE-034 | on | on | fixed in the spec | `solution-explorer.open-project-files-with-enter-or-double-click` |
| Solution Explorer | Preview selected files in Solution Explorer | [Environment > Tabs and Windows](pages/environment.md), OPTENV-014 | SETOOL-014 | not given | off; on in Rustide (operator, 2026-12-26) | setting exists | `solution-explorer.preview-selected-files`; the toolbar button switches it |
| Solution Explorer | Show Miscellaneous files in Solution Explorer | [Environment > Documents](pages/environment.md), OPTENV-004 | — | — | off | behavior missing | — |
| Solution Explorer | Show "Remove Unused References" command in Solution Explorer | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | SECTX-012, SECTX-015 | on | on | fixed in the spec | the row is in the menu and is red |
| Solution Explorer | Ignore solution and project settings (for file nesting) | [Projects and Solutions > SDK-Style Projects](pages/projects-and-solutions.md), OPTPROJ-007 | SENEST-008 | off | off | fixed in the spec | — |
| Solution Explorer search | Search within external items | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | SESEARCH-017, SESEARCH-071 | off | not on the page | setting exists | added by us (OPTIONS-078); `solution-explorer.search-within-external-items` |
| File operations | Prompt before moving files to a new location | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | FILEOP-126 | off | off | fixed in the spec | the spec asks for the option |
| File operations | Enable symbolic renaming when renaming files | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | FILEOP-081 | on | on | fixed in the spec | — |
| File operations | Prompt for symbolic renaming when renaming files | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | FILEOP-081 | off | off | fixed in the spec | — |
| File operations | Enable namespace update when moving files | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | FILEOP-128 | on | on | fixed in the spec | — |
| File operations | Prompt to update namespace when moving files | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | FILEOP-128 | off | off | fixed in the spec | — |
| File operations | Namespace declarations | [Text Editor > C# > Code Style > General](pages/text-editor-csharp.md), OPTCSHARP-005 | FILEOP-029 | file-scoped | Block scoped | fixed in the spec | **differs from the value seen**; file-scoped is the operator's decision |
| Language services | Show error squiggles | [Text Editor > General](pages/text-editor.md), OPTEDITOR-001 | DIAG-035 | on | on | setting exists | `editor.show-error-squiggles` |
| Language services | Run background code analysis for | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | ERRORLIST-050 | not given | Current document | behavior missing | — |
| Language services | Show compiler errors and warnings for | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | ERRORLIST-050 | not given | Open documents | behavior missing | — |
| Language services | Source generator execution | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | Balanced | behavior missing | decides when code of the solution's generators runs |
| Language services | Show Quick Info on hover | [Text Editor > All Languages > General](pages/text-editor.md), OPTEDITOR-007 | SYMINFO-030 | on | on | setting exists | `editor.show-symbol-information-on-hover`; one for all languages |
| Language services | Show remarks in Quick Info | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | SYMINFO-031 | on | on | setting exists | `editor.show-remarks-in-symbol-information` |
| Language services | Highlight references to symbol under cursor | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | SYMHIGH-021 | on | on | setting exists | `editor.highlight-symbol-references` |
| Language services | Highlight related keywords under cursor | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | on | behavior missing | — |
| Language services | Enable reference hints | [Text Editor > Reference Hints](pages/text-editor.md), OPTEDITOR-006 | REFHINT-040 | on | on | fixed in the spec | `editor.show-reference-hints` |
| Inheritance margin | Show inheritance margin | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | INHERIT-040 | on | on | fixed in the spec | `editor.show-inheritance-margin` |
| Inheritance margin | Combine inheritance margin with indicator margin | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | INHERIT-008, INHERIT-040 | off | off | fixed in the spec | `editor.combine-inheritance-margin-with-indicator-margin` |
| Inheritance margin | Include global imports | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | INHERIT-022, INHERIT-040 | on | on | fixed in the spec | `editor.include-global-imports-in-inheritance-margin` |
| Language services | Show Inlay hints | [Text Editor > Inlay Hints](pages/text-editor.md), OPTEDITOR-005 | — | — | While Pressing Alt+F1 | behavior missing | — |
| Language services | Place 'System' directives first when sorting usings | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | USINGS-022 | on | off | setting exists | `csharp.sort-system-usings-first`; **differs from the value seen**: the documented default |
| Language services | Separate using directive groups | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | USINGS-022 | off | off | setting exists | `csharp.separate-using-groups` |
| Language services | Add missing using directives on paste | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | off | behavior missing | — |
| Language services | Generate XML documentation comments for `///` | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | on | behavior missing | — |
| Language services | Insert `//` at the start of new lines when writing `//` comments | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | on | behavior missing | — |
| Language services | Insert `*` at the start of new lines when writing `/* */` comments | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | on | behavior missing | — |
| Language services | Split string literals on enter | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | on | behavior missing | — |
| Git | User name; Email | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITBASE-044 | Git's configuration | left out: private | fixed in the spec | two settings, kept by Git; for one repository on OPTSOURCE-003 |
| Git | Default location | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITMENU-004 | — | left out: private | behavior missing | cloning needs its own spec |
| Git | Default branch name | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITMENU-004 | — | empty | behavior missing | as above |
| Git | Prune remote branches during fetch | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITREMOTE-030 | Git's configuration | Unset | fixed in the spec | kept by Git; for one repository on OPTSOURCE-003 |
| Git | Rebase local branch when pulling | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITREMOTE-032 | Git's configuration, unset means merging | Unset | fixed in the spec | kept by Git; for one repository on OPTSOURCE-003 |
| Git | Cryptographic network provider | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITBASE-044 | Git's configuration | Unset | fixed in the spec | kept by Git |
| Git | Credential helper | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITBASE-040, GITBASE-044 | Git's configuration | Unset | fixed in the spec | kept by Git |
| Git | Automatically activate multiple repositories | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITBASE-007 | one repository until stage 7 | Yes | fixed in the spec | **differs from the value seen** |
| Git | Enable download of author images from 3rd party source | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITHISTORY-035 | off | off | fixed in the spec | for the user only |
| Git | Commit changes after merge by default | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITBRANCH-060 | on | on | fixed in the spec | the spec names the setting |
| Git | Enable push --force-with-lease | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITREMOTE-043 | off | off | fixed in the spec | the spec names it `git.allow-force-push`; for the user only |
| Git | Open folder in Solution Explorer when opening a Git repository | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | — | — | on | behavior missing | — |
| Git | Automatically load the solution when opening a Git repository | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | — | — | on | behavior missing | opening a solution can run commands, so for the user only |
| Git | Automatically check out branches with double-click or Enter key | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITHISTORY-017 | off | off | fixed in the spec | `git.check-out-branches-with-double-click-or-enter`; for the user only |
| Git | Restore the Git Repository window on restart | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITHISTORY-004 | off | off | fixed in the spec | the spec names the setting |
| Git | Diff Tool; Merge Tool | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | — | — | None | behavior missing | two settings, kept by Git; for one repository on OPTSOURCE-003 |
| Git | Enable commit graph for better Git performance | [Source Control > Git Repository Settings > General](pages/source-control.md), OPTSOURCE-003 | — | — | True | behavior missing | for one repository |
| Git | Commit All includes new files | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITCHANGES-036 | on | not on the page | fixed in the spec | added by us (OPTIONS-079); the spec names it `git.commit-all-includes-new-files` |
| Git | Ask before staging or committing unsaved files | [Source Control > Git Global Settings](pages/source-control.md), OPTSOURCE-002 | GITBASE-050, GITBASE-053 | on | not on the page | fixed in the spec | added by us (OPTIONS-079); the spec names it `git.ask-before-using-unsaved-files`; for the user only |
| Build | Maximum number of parallel project builds | [Projects and Solutions > Build And Run](pages/projects-and-solutions.md), OPTPROJ-004 | BUILD-016 | the number of processors, at most 32 | 27 | fixed in the spec | the spec asks for the setting, `build.maximum-parallel-projects`; the value seen is the operator's |
| Build | Only build startup projects and dependencies on Run | [Projects and Solutions > Build And Run](pages/projects-and-solutions.md), OPTPROJ-004 | STARTBAR-020 | not given | on | fixed in the spec | the spec says "what is out of date", not of which projects |
| Build | On Run, when projects are out of date | [Projects and Solutions > Build And Run](pages/projects-and-solutions.md), OPTPROJ-004 | STARTBAR-020 | Always build | Always build | fixed in the spec | the documentation says: for C++ projects only |
| Build | On Run, when build or deployment errors occur | [Projects and Solutions > Build And Run](pages/projects-and-solutions.md), OPTPROJ-004 | — | — | Do not launch | behavior missing | as above |
| Build | Build output verbosity | [Projects and Solutions > Build And Run](pages/projects-and-solutions.md), OPTPROJ-004 | BUILD-047 | Minimal | Minimal | fixed in the spec | open question 6 of building.md |
| Build | Build log file verbosity | [Projects and Solutions > Build And Run](pages/projects-and-solutions.md), OPTPROJ-004 | — | — | Minimal | behavior missing | no log file; out of scope in building.md |
| Build | Run build at low process priority | [Projects and Solutions > Build And Run](pages/projects-and-solutions.md), OPTPROJ-004 | — | — | off | behavior missing | — |
| Build | Don't call MSBuild if a project appears to be up to date | [Projects and Solutions > SDK-Style Projects](pages/projects-and-solutions.md), OPTPROJ-007 | UPTODATE-100 | on | on | fixed in the spec | the spec asks for the setting, `build.skip-up-to-date-projects` |
| Build | Logging Level (of the up to date check) | [Projects and Solutions > SDK-Style Projects](pages/projects-and-solutions.md), OPTPROJ-007 | UPTODATE-093 | None | None | fixed in the spec | the spec asks for the setting, `build.up-to-date-log-level` |
| Build | Skip analyzers for implicitly triggered builds | [Text Editor > C# > Advanced](pages/text-editor-csharp.md), OPTCSHARP-004 | — | — | on | behavior missing | — |
| Build | Allow NuGet to download missing packages | [NuGet Package Manager > General](pages/nuget-package-manager.md), OPTNUGET-001 | RESTORE-030 | on | on | setting exists | `packages.download-missing`; for the user only |
| Build | Automatically check for missing packages during build | [NuGet Package Manager > General](pages/nuget-package-manager.md), OPTNUGET-001 | RESTORE-031 | on | on | setting exists | `packages.restore-before-build`; for the user only |
| Build | Stop the build after the first failed project | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-040 | off | off | fixed in the spec | `build.stop-after-first-failed-project` |
| Build | Show a list of the projects at the end of a build | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-043 | off | off | fixed in the spec | `build.show-report` |
| Build | Show when a build ended and how long it took | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-042 | off | off | fixed in the spec | `build.show-end-time` |
| Debugger | Show elapsed time in the editor while debugging | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | DEBUGRUN-042 | on | on | setting exists | `debug.show-elapsed-time` |
| Debugger | Bring Rustide to the foreground when breaking in the debugger | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | DEBUGRUN-004 | on | on | setting exists | `debug.bring-to-front-on-pause` |
| Debugger | Enable My Code Only | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | OPTDEBUG-021 | on | on | setting exists | `debug.my-code-only` |
| Debugger | Warn if no user code on start debugging | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | OPTDEBUG-022 | on | on | setting exists | `debug.warn-without-my-code` |
| Debugger | Suppress JIT optimization on module load | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | OPTDEBUG-023 | off | off | setting exists | `debug.suppress-optimization` |
| Debugger | Prevent using precompiled images on module load | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | OPTDEBUG-023 | off | off | setting exists | `debug.prevent-precompiled-code` |
| Debugger | Step over properties and operators | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | OPTDEBUG-024 | on | on | setting exists | `debug.step-over-properties` |
| Debugger | Require source files to exactly match the original version | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | OPTDEBUG-025 | on | on | setting exists | `debug.require-matching-source` |
| Debugger | Highlight current statement and statements with breakpoints | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | OPTDEBUG-026 | on | on | setting exists | `debug.highlight-statements`; the fill of breakpoints comes with them |
| Debugger | Keep expanded data tips open until clicked away | [Debugging > General](pages/debugging.md), OPTDEBUG-001 | OPTDEBUG-032 | off | off | setting exists | `debug.keep-expanded-values-open` |
| Output and Error List | Show Output window when build starts | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | BUILD-050 | on | on | fixed in the spec | OPTIONS-079 |
| Output and Error List | Always show Error List if build finishes with errors | [Projects and Solutions > General](pages/projects-and-solutions.md), OPTPROJ-001 | BUILD-051 | on | on | fixed in the spec | OPTIONS-079 |
| Output Coloring | Color the lines of the output | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-006 | on | not on the page | fixed in the spec | `output.color-lines` |
| Output Coloring | Patterns | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-010 | the list of OUTCOLOR-012 | the extension's own list | fixed in the spec | `output.color-patterns` |
| Output Coloring | Color: Build Message | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-220) | Green | fixed in the spec | `output.color-build-message`; OUTCOLOR-072 |
| Output Coloring | Color: Build Text | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-220) | Gray | fixed in the spec | `output.color-build-text`; OUTCOLOR-072 |
| Output Coloring | Color: Error | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-220) | Red | fixed in the spec | `output.color-error`; OUTCOLOR-072 |
| Output Coloring | Color: Warning | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-220) | Olive | fixed in the spec | `output.color-warning`; OUTCOLOR-072 |
| Output Coloring | Color: Information | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-220) | DarkBlue | fixed in the spec | `output.color-information`; OUTCOLOR-072 |
| Output Coloring | Color: Custom 1 | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-220) | DarkOrange | fixed in the spec | `output.color-custom-1`; OUTCOLOR-072 |
| Output Coloring | Color: Custom 2 | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-220) | DarkSalmon | fixed in the spec | `output.color-custom-2`; OUTCOLOR-072 |
| Output Coloring | Color: Custom 3 | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-220) | Purple | fixed in the spec | `output.color-custom-3`; OUTCOLOR-072 |
| Output Coloring | Color: Custom 4 | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-220) | Brown | fixed in the spec | `output.color-custom-4`; OUTCOLOR-072 |
| Output Coloring | Show time stamps | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-050 | off | off | fixed in the spec | `output.time-stamps` |
| Output Coloring | Time stamps on every line | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-053 | off | off | fixed in the spec | `output.time-stamps-on-every-line` |
| Output Coloring | Show hours in time stamps | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-054 | off | off | fixed in the spec | `output.time-stamps-show-hours` |
| Output Coloring | Use the system's time format | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-054 | off | off | fixed in the spec | `output.time-stamps-use-system-format` |
| Output Coloring | Format of the time since the start | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-052 | `mm:ss:fff` | the same | fixed in the spec | `output.time-stamp-elapsed-format` |
| Output Coloring | Format of the time since the line before | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-052 | `mm:ss:fff` | the same | fixed in the spec | `output.time-stamp-difference-format` |
| Output Coloring | Color of time stamps | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-221) | CornflowerBlue | fixed in the spec | `output.color-time-stamp` |
| Output Coloring | Show the program's output when debugging starts | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-060 | off | off | fixed in the spec | `debug.show-output-when-debugging-starts`; needs the debugger |
| Output Coloring | Color find results | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-061 | off | off | fixed in the spec | `find.color-results`; needs find results |
| Output Coloring | Color: file name in find results | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-222) | Gray | fixed in the spec | `find.color-file-name`; needs find results |
| Output Coloring | Color: found text in find results | [Output Coloring > General](pages/output-coloring.md), OPTOUTCOLOR-001 | OUTCOLOR-071 | of the theme (THEMEDARK-222) | Green | fixed in the spec | `find.color-found-text`; needs find results |
| Code Coverage | Take code coverage when tests run | [Code Coverage > General](pages/code-coverage.md), OPTCOVERAGE-001 | COVERAGE-004 | on | on | fixed in the spec | `code-coverage.enabled` |
| Code Coverage | Also when tests fail | [Code Coverage > General](pages/code-coverage.md), OPTCOVERAGE-001 | COVERAGE-007 | on | on | fixed in the spec | `code-coverage.collect-when-tests-fail` |
| Code Coverage | Only for runs with more tests than | [Code Coverage > General](pages/code-coverage.md), OPTCOVERAGE-001 | COVERAGE-008 | 0 | 0 | fixed in the spec | `code-coverage.run-above-test-count` |
| Code Coverage | Folder for results in the solution's folder | [Code Coverage > General](pages/code-coverage.md), OPTCOVERAGE-001 | COVERAGE-081 | empty | empty | fixed in the spec | `code-coverage.results-folder` |
| Code Coverage | Folder with another version of the collector | [Code Coverage > General](pages/code-coverage.md), OPTCOVERAGE-001 | COVERAGE-111 | empty | empty | fixed in the spec | `code-coverage.collector-folder`; for the user only |
| Code Coverage | Show the toolbar of the Code Coverage window | [Code Coverage > General](pages/code-coverage.md), OPTCOVERAGE-001 | COVERAGE-052 | on | on | fixed in the spec | `code-coverage.show-toolbar` |
| Code Coverage | Show coverage in the editor | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-024 | on | on | fixed in the spec | `code-coverage.show-in-editor` |
| Code Coverage | After an edit, find the code that is affected | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-042 | with the language services | with the language services | fixed in the spec | `code-coverage.follow-edits` |
| Code Coverage | In Razor files, mark only code written there | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-046 | off | off | fixed in the spec | `code-coverage.razor-code-only`; needs the language services for Razor |
| Code Coverage | Show in the indicator margin | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-024 | on | on | fixed in the spec | `code-coverage.show-in-margin` |
| Code Coverage | Indicator margin: covered lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-024 | on | on | fixed in the spec | `code-coverage.margin-covered` |
| Code Coverage | Indicator margin: partially covered lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-024 | on | on | fixed in the spec | `code-coverage.margin-partially-covered` |
| Code Coverage | Indicator margin: uncovered lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-024 | on | on | fixed in the spec | `code-coverage.margin-uncovered` |
| Code Coverage | Indicator margin: changed code | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-045 | off | off | fixed in the spec | `code-coverage.margin-changed` |
| Code Coverage | Indicator margin: new code | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-045 | off | off | fixed in the spec | `code-coverage.margin-new` |
| Code Coverage | Indicator margin: code that is not included | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-045 | off | off | fixed in the spec | `code-coverage.margin-not-included` |
| Code Coverage | Show in the scroll bar | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-024 | on | on | fixed in the spec | `code-coverage.show-in-scroll-bar` |
| Code Coverage | Scroll bar: covered lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-024 | on | on | fixed in the spec | `code-coverage.scroll-bar-covered` |
| Code Coverage | Scroll bar: partially covered lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-024 | on | on | fixed in the spec | `code-coverage.scroll-bar-partially-covered` |
| Code Coverage | Scroll bar: uncovered lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-024 | on | on | fixed in the spec | `code-coverage.scroll-bar-uncovered` |
| Code Coverage | Scroll bar: changed code | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-045 | off | off | fixed in the spec | `code-coverage.scroll-bar-changed` |
| Code Coverage | Scroll bar: new code | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-045 | off | off | fixed in the spec | `code-coverage.scroll-bar-new` |
| Code Coverage | Scroll bar: code that is not included | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-045 | off | off | fixed in the spec | `code-coverage.scroll-bar-not-included` |
| Code Coverage | Color the lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-027 | off | off | fixed in the spec | `code-coverage.highlight-lines` |
| Code Coverage | Colored lines: covered lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-027 | on | on | fixed in the spec | `code-coverage.highlight-covered` |
| Code Coverage | Colored lines: partially covered lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-027 | on | on | fixed in the spec | `code-coverage.highlight-partially-covered` |
| Code Coverage | Colored lines: uncovered lines | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-027 | on | on | fixed in the spec | `code-coverage.highlight-uncovered` |
| Code Coverage | Colored lines: changed code | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-045 | off | off | fixed in the spec | `code-coverage.highlight-changed` |
| Code Coverage | Colored lines: new code | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-045 | off | off | fixed in the spec | `code-coverage.highlight-new` |
| Code Coverage | Colored lines: code that is not included | [Code Coverage > Editor Marks](pages/code-coverage.md), OPTCOVERAGE-002 | COVERAGE-045 | off | off | fixed in the spec | `code-coverage.highlight-not-included` |
| Code Coverage | Include | [Code Coverage > Included Code](pages/code-coverage.md), OPTCOVERAGE-003 | COVERAGE-062 | empty | empty | fixed in the spec | `code-coverage.include` |
| Code Coverage | Exclude | [Code Coverage > Included Code](pages/code-coverage.md), OPTCOVERAGE-003 | COVERAGE-061, COVERAGE-062 | the two entries of COVERAGE-061 | two lists, not opened | fixed in the spec | `code-coverage.exclude` |
| Code Coverage | Include the test projects | [Code Coverage > Included Code](pages/code-coverage.md), OPTCOVERAGE-003 | COVERAGE-063 | on | on | fixed in the spec | `code-coverage.include-test-assembly` |
| Code Coverage | Include only projects that the test projects refer to | [Code Coverage > Included Code](pages/code-coverage.md), OPTCOVERAGE-003 | COVERAGE-064 | off | off | fixed in the spec | `code-coverage.include-referenced-projects` |
| Code Coverage | If a test project has run settings for coverage, use only those | [Code Coverage > Included Code](pages/code-coverage.md), OPTCOVERAGE-003 | COVERAGE-066 | on | on | fixed in the spec | `code-coverage.run-settings-only` |
| Code Coverage | Hide what has no code that can run | [Code Coverage > Report](pages/code-coverage.md), OPTCOVERAGE-004 | COVERAGE-058 | on | on | fixed in the spec | `code-coverage.hide-not-coverable` |
| Code Coverage | Hide what is not covered at all | [Code Coverage > Report](pages/code-coverage.md), OPTCOVERAGE-004 | COVERAGE-058 | off | off | fixed in the spec | `code-coverage.hide-uncovered` |
| Code Coverage | Hide what is fully covered | [Code Coverage > Report](pages/code-coverage.md), OPTCOVERAGE-004 | COVERAGE-058 | off | off | fixed in the spec | `code-coverage.hide-fully-covered` |
| Code Coverage | Show classes with their namespace | [Code Coverage > Report](pages/code-coverage.md), OPTCOVERAGE-004 | COVERAGE-059 | on | on | fixed in the spec | `code-coverage.types-with-namespace` |
| Code Coverage | Namespace | [Code Coverage > Report](pages/code-coverage.md), OPTCOVERAGE-004 | COVERAGE-059 | always in full | always in full | fixed in the spec | `code-coverage.namespace-display` |
| Code Coverage | Cyclomatic complexity above | [Code Coverage > Report](pages/code-coverage.md), OPTCOVERAGE-004 | COVERAGE-071 | 30 | 30 | fixed in the spec | `code-coverage.cyclomatic-complexity-limit` |
| Code Coverage | Crap score above | [Code Coverage > Report](pages/code-coverage.md), OPTCOVERAGE-004 | COVERAGE-071 | 15 | 15 | fixed in the spec | `code-coverage.crap-score-limit` |
| Code Coverage | NPath complexity above | [Code Coverage > Report](pages/code-coverage.md), OPTCOVERAGE-004 | COVERAGE-071 | 200 | 200 | fixed in the spec | `code-coverage.npath-complexity-limit` |

## Differences between the specs and the values seen

The operator decided on 2026-12-18 that the values seen are Rustide's defaults, and the specs follow them. Two
differences remain, both decided: new files get a file-scoped namespace (operator, FILEOP-029), and several repositories
at once come with stage 7 of Git (GITBASE-007).

A third holds until the operator answers: the colors of Output Coloring are those of the theme, because seven of the
colors seen are hard to read on the Dark theme (decision, operator asked; OUTCOLOR-072).

## Settings that are on no page

They are changed where they are used, and are settings like all others (ADR 0004):

| Feature | Setting | Requirement |
|---|---|---|
| Solution Explorer search | Search within file contents | SESEARCH-017, SESEARCH-072 |
| Completion list | `completion-list.last-mode`, the mode in use when Rustide was last closed | COMPLETION-080 |
| Editor | `editor.last-zoom`, the zoom that the user set last, at which documents open | EDITOR-139 to EDITOR-141 |
| Comparison | Difference display mode | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | COMPARE-091 | Whole line | Whole line | setting exists | `comparison.display-mode` |
| Comparison | Click to peek in margin | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | COMPARE-094 | Single click | Single click | setting exists | `comparison.open-from-margin` |
| Comparison | Show the difference overview margin | [Text Editor > Advanced](pages/text-editor.md), OPTEDITOR-002 | COMPARE-092 | on | off | setting exists | `comparison.show-overview-margin` |
| Comparison | View mode | none; the gear menu of a comparison | COMPARE-090 | side by side | — | setting exists | `comparison.view-mode` |
| Comparison | Ignore Trim Whitespace | none; the gear menu of a comparison | COMPARE-004, COMPARE-090 | on | — | setting exists | `comparison.ignore-trim-whitespace` |
| Comparison | Synchronize views | none; the gear menu of a comparison | COMPARE-043, COMPARE-090 | on | — | setting exists | `comparison.synchronize-views` |
| Comparison | Compare branches from where they parted | none; a comparison of two branches | COMPARE-074, COMPARE-090 | off | — | setting exists | `comparison.branches-from-merge-base` |
| Error List | `error-list.show-errors`, `error-list.show-warnings`, `error-list.show-messages` | ERRORLIST-012 |
| Error List | `error-list.columns`, which columns are shown, their widths and their order | ERRORLIST-017, ERRORLIST-018 |
| Error List | `error-list.grouping` | ERRORLIST-021 |
| Test Explorer | `test-explorer.columns`, the widths and the order of the columns | TESTEXP-049 |
| Find Symbol Results | `symbol-results.columns`, the widths and the order of the columns | GODEF-021 |
| Containers window | `containers.columns`, the widths and the order of the columns of all tables in the details | CONTAINERS-046 |
| Recover Unsaved Work | `recovery.columns`, the widths and the order of the columns | RECOVER-048 |
| Memory Profiler | `memory-profiler.program-columns`, `memory-profiler.type-columns`, `memory-profiler.object-columns`, `memory-profiler.comparison-columns`, `memory-profiler.compared-object-columns`, `memory-profiler.generation-columns`, `memory-profiler.reference-columns`, `memory-profiler.holder-columns`, `memory-profiler.path-columns`, `memory-profiler.merged-path-columns`, `memory-profiler.dominator-columns`, `memory-profiler.similar-retention-columns`: the widths and the order of the columns of each table, and which are shown; `memory-profiler.storage-limit`, `memory-profiler.storage-days`, `memory-profiler.storage-folder`: how many gigabytes the kept snapshots have at most, after how many days without being opened one goes, and where they are; `memory-profiler.follow-objects`: whether objects are followed from one snapshot to the next; `memory-profiler.record-allocations`: whether allocations are recorded from the beginning of a session | MEMPROF-007, MEMPROF-044, MEMPROF-097, MEMPROF-101 |
| Output | `output.word-wrap` | OUTPUT-033 |
| Git Changes | the default action (`git.open-file-as-default-action`); list or tree (`git.changes-list-view`) and whether the filter box is shown (`git.changes-filter-shown`), both shared with the tab of two commits or branches | GITCHANGES-080, COMPARE-078 |

## Out of scope

- The pages of features no spec describes yet: debugging except the rows above, tests except code coverage, containers, databases,
  designers, the terminal, the task list, templates, package sources, and languages other than C#. Their settings are in
  [pages/](pages/) and get rows here when such a feature gets its spec.
- The preferences for code style, naming and formatting (OPTCSHARP-005 to OPTCSHARP-011), except the two behaviors that
  a spec touches today: namespace declarations and formatting while typing. They come with the feature that checks or
  formats code.
- The MCP pages, whose settings are in [mcp-page.md](mcp-page.md).
- Keyboard shortcuts (OPTENV-010): they belong to the command registry (AGENTS.md rule 22).
