# Text editor

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured, editor zoom 90%
Observer: agent session, 2026-12-17
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page dated
2026-10-15, General profile); https://learn.microsoft.com/en-us/visualstudio/ide/reference/options-text-editor-general
(page dated 2026-10-08); https://learn.microsoft.com/en-us/visualstudio/ide/outlining (page dated 2026-10-08);
https://learn.microsoft.com/en-us/visualstudio/ide/reference/options-text-editor-all-languages-tabs (page dated
2026-10-08); https://learn.microsoft.com/en-us/visualstudio/ide/code-generation-in-visual-studio (zoom);
https://devblogs.microsoft.com/visualstudio/weve-upgraded-the-ui-in-visual-studio-2022/ (default editor font);
https://learn.microsoft.com/en-us/archive/blogs/zainnab/visual-studio-2013-zooming-in-and-out-of-text-in-the-editor
(zoom per document); https://devblogs.microsoft.com/visualstudio/tips-and-tricks-zooming-in-the-vs-2010-editor/
(typing a zoom level)

## Summary

The text editor is the document view for any text file: it shows the file's lines with margins on the left (an
indicator margin, line numbers, change marks, the outlining margin with its expand and collapse glyphs), dashed
structure guide lines that join the start and end of each block, the caret, the selection, scroll bars, and a bar
along its bottom with the zoom box and the caret position. A user opens a file into it, moves around, selects,
edits, collapses regions they are not working on, and zooms. This spec covers the basic editor: what it shows and the
standard keyboard and mouse behavior. Syntax highlighting, language services and the navigation bar
([../shell/document-well.md](../shell/document-well.md), DOCWELL-020) come later. Colors are in
[../theme/dark.md](../theme/dark.md).

The code in the captures is the operator's private work. This spec describes only its structure ("a class", "a method
body", "a documentation comment"), never its text.

Each requirement names its source: **capture**, **public documentation**, or **inferred** (a reading of the evidence
that a capture or the operator should confirm).

**Zoom note.** Both captures show the editor at 90% zoom (the zoom box reads "90 %"). The editor's text and its left
margins scale with the zoom; the bottom bar may too (question 1). Sizes below are measured at 90% and also given at
100% by dividing by 0.9, marked "about"; the 100% values are inferred until a capture at 100% zoom confirms them.

## Requirements

### Layout

- **EDITOR-001** — Inside the document well, below the tab strip and the navigation bar, the editor shows from left
  to right: the left margins (EDITOR-002), the text area, and the vertical scroll bar (EDITOR-036). Below them runs
  the editor's bottom bar (EDITOR-041) across the full width of the well, holding the zoom box, the horizontal scroll
  bar and the caret position (capture).
- **EDITOR-002** — The left margins are, from left to right: the indicator margin (EDITOR-003), the line number margin
  (EDITOR-004), a selection margin holding the change marks (EDITOR-007, EDITOR-008), and the outlining margin
  (EDITOR-010). There are no lines or fills between them; all but the indicator margin share the editor background
  (capture). At 90% zoom the text area starts 123 px from the well's left border (about 137 px at 100%).
- **EDITOR-003** — The indicator margin is a strip along the editor's left edge, 15 px wide at 90% (about 17 px at
  100%), filled a lighter gray than the editor (THEMEDARK-052). It holds glyphs such as breakpoints and bookmarks
  (public documentation: options page, "Indicator margin"). In the captures it is empty.

### Line numbers

- **EDITOR-004** — The line number margin shows each visible line's number, 1-based, right-aligned so that the last
  digit ends 67 px from the well's left border at 90% (about 74 px at 100%), vertically aligned with its line's text
  (capture). Numbers are drawn in a mid gray (THEMEDARK-051), in the editor's text font and zoom (digits 8 px tall at
  90%) (capture).
- **EDITOR-005** — The number of the caret's line is drawn in near-white instead of gray (THEMEDARK-051) (capture,
  both captures).
- **EDITOR-006** — Lines hidden inside a collapsed region get no number row: the numbers jump over them (capture: a
  collapsed region on line 1 is followed by line 12). Rows that are not text lines (such as the reference hint rows a
  language service adds above a declaration) get no number either (capture).

### Change marks

- **EDITOR-007** — When change tracking is on, a vertical yellow mark in the selection margin shows lines changed
  since the file was last saved; when the file is saved the marks of those lines turn green (public documentation:
  options page, "Track changes"). In the capture the mark column is 5 px wide at 90% (about 6 px at 100%), its right
  side 2 px left of the outlining margin's glyphs, as tall as the line (THEMEDARK-059).
- **EDITOR-008** — A collapsed region that contains changed lines shows a hollow mark on its one visible line: a 1 px
  yellow outline of the same 5 × line-height box (capture; that the outline stands for changes hidden inside the
  region is inferred).
- **EDITOR-009** — Clicking in the selection margin (between the line numbers and the text) selects that whole line;
  dragging there selects consecutive lines (public documentation: options page, "Selection margin").

### Outlining margin

- **EDITOR-010** — The outlining margin is the column just left of the text. Every line where a collapsible region
  starts shows an expander glyph there; it is shown at all times, not only on hover (capture, both captures). (Newer
  versions offer showing expanders only on hover, public documentation; out of scope.)
- **EDITOR-011** — An expanded region's glyph is a thin downward chevron, 8 px wide and 6 px tall at 90%; a collapsed
  region's glyph is a thin right-pointing chevron, 5 px wide and 8 px tall at 90%. Both are light gray
  (THEMEDARK-053) and centered on the same vertical axis (capture).
- **EDITOR-012** — Below an expanded region's chevron, a 1 px vertical line in a dark gray (THEMEDARK-053) runs down
  the chevron's axis, starting 3 px below the chevron, to the bottom of the region's last line, where it turns right
  in a 4 px horizontal tick (an "L" shape). The line of an enclosing region passes the glyphs of the regions nested in
  it, with a 3 px gap above and below each glyph. Where the lines or ticks of nested regions overlap, the overlap is
  slightly brighter (#5B5B5B instead of #545454), as if the lines were drawn partly transparent (capture).
- **EDITOR-013** — Collapsible regions in the captures: a multi-line documentation comment (from its first to its
  last line), a type declaration and a member declaration (each from the declaration's first line, where the glyph
  sits, through the line of its closing brace), and a group of lines at the top of the file. Which constructs form
  regions comes from the language (inferred; Rustide computes them from the syntax tree, AGENTS.md rule 4).
- **EDITOR-014** — Clicking an expander glyph collapses an expanded region or expands a collapsed one (public
  documentation: the region "appears under a caret sign", and selecting it expands the region). Double-clicking a
  line in the region's span on the outlining margin collapses the region (public documentation).
- **EDITOR-015** — Hovering over the outlining margin highlights the region under the pointer (public documentation;
  its look is open, question 7).

### Collapsed regions

- **EDITOR-016** — A collapsed region shows as one line: the region's replacement text in a box, at the column where
  the region's first line's text starts. The box has a 1 px gray border (THEMEDARK-058) drawn around the characters'
  cells, and its text is drawn in a uniform gray instead of the usual colors. In the captures the replacement text is
  the start of the region's first line followed by " ..." (capture). For code blocks the replacement text is chosen by
  the language and is open (question 8).
- **EDITOR-017** — The whole row of a collapsed region, from the text area's left edge to the vertical scroll bar, has
  a fill slightly lighter than the editor background (THEMEDARK-058) (capture, both captures).
- **EDITOR-018** — Hovering over a collapsed region's box shows the hidden text in a tooltip (public documentation).
- **EDITOR-019** — Copying or cutting a collapsed region copies all its text; pasting gives the text with its regions
  expanded (public documentation). Undo and redo also undo and redo collapsing and expanding (public documentation).

### Structure guide lines

- **EDITOR-020** — Dashed vertical structure guide lines show the extent of each multi-line block: a block in braces,
  and also a parenthesized list spread over several lines, such as a parameter list or an argument list (capture;
  public documentation: options page, "Show structure guide lines").
- **EDITOR-021** — A guide line sits at the indentation of the line where its construct starts (the column of that
  line's first non-blank character), 2 px right of that character cell's left edge at 90% (about 2 px at 100%; a
  third of a character width) (capture: guides of nested blocks at columns 0, 4 and 8 with four-space indentation).
- **EDITOR-022** — A guide line runs from the top of the line after the line holding the construct's opening brace or
  parenthesis to the bottom of the last line before the line holding its closing brace; when the closing delimiter
  ends a line of content instead of starting its own line, the guide runs through that line (capture: a class body
  whose braces sit on their own lines; an argument list closed at the end of its last argument line). It is drawn
  through blank lines, collapsed rows and reference hint rows alike (capture).
- **EDITOR-023** — Guide lines are 1 px wide and drawn in a mid gray (THEMEDARK-054) as dashes: one period is 5.4 px
  at 90% (6 px at 100%), with about two thirds of each period drawn and one third left blank (inferred 4 px dash and
  2 px gap at 100%). The dash pattern runs on continuously from the guide's top, regardless of line boundaries
  (capture).
- **EDITOR-024** — Guide lines are drawn over the caret line's highlight box and over the selection, blended with the
  selection color (capture).
- **EDITOR-025** — Guide lines take no room: text is not shifted by them (capture).

### Text, font and lines

- **EDITOR-026** — Text is drawn in a monospaced font. Visual Studio 2022's default editor font is Cascadia Mono
  (public documentation: product blog); Rustide bundles Cascadia Mono (AGENTS.md rule 18). In the captures the
  character pitch is 6.85 px at 90% (about 7.6 px at 100%), and the line pitch is 15.3 px at 90% (about 17 px at 100%)
  (capture: 36 lines in 551 px). The font size the operator uses is open (question 2).
- **EDITOR-027** — Text without any coloring is near-white (THEMEDARK-050) on the editor background (THEMEDARK-046).
  Syntax coloring is out of scope here.
- **EDITOR-028** — The first line starts directly below the navigation bar, with no padding above it; the first
  character cell starts at the text area's left edge (capture).
- **EDITOR-029** — The view can be scrolled so that the last line is above the bottom of the view (capture: the last
  line of the file shows with empty editor below it while earlier lines are scrolled out at the top; how far past the
  end is open, question 9).
- **EDITOR-030** — Tabs are shown at the tab size, 4 columns by default; indentation is 4 columns by default (public
  documentation). The captured file is indented with four spaces per level (capture).

### Caret and current line

- **EDITOR-031** — The caret is a thin vertical bar, the full height of the line, in light gray (THEMEDARK-057), about
  1 px wide (capture: spread over 2 pixel columns at 90%). It blinks (inferred; the blink rate follows the operating
  system's setting, inferred).
- **EDITOR-032** — The caret's line is marked with a box around the line, without a fill: a 2 px border at top and
  bottom (THEMEDARK-055) and a thinner border at the left and right ends. The box spans from the text area's left
  edge to the vertical scroll bar and is the line's height (capture). Public documentation describes it as "a gray box"
  around the caret's line (options page, "Highlight current line").
- **EDITOR-033** — While a selection is not empty, the caret line's box is not drawn (capture: second capture, with a
  selection on the caret's line, shows no box; inferred as a rule).

### Selection

- **EDITOR-034** — Selected text is shown on a blue fill (THEMEDARK-056) covering each selected character cell over the
  full line height; text keeps its own colors on it (capture). The fill of a line ends at the last selected character
  (capture, single-line selection). How a selection that spans line ends looks, and the unfocused selection color,
  are open (question 10).
- **EDITOR-035** — The selection is drawn over the caret line's area and under the text; structure guides show through
  it (EDITOR-024) (capture).

### Scroll bars

- **EDITOR-036** — The vertical scroll bar runs along the editor's right edge from below the navigation bar's split
  button down to the bottom bar, 20 px wide (19 to 20 px measured; not affected by the zoom, inferred). It has a dark
  track, an 11 px wide lighter thumb centered in it, and small gray triangles pointing up at its top and down at its
  bottom (THEMEDARK-017) (capture).
- **EDITOR-037** — The vertical scroll bar marks the caret's line with a 2 px light gray horizontal line across the
  bar's full width, at the place in the bar that matches the caret's line in the document (capture; THEMEDARK-061).
- **EDITOR-038** — The vertical scroll bar also shows a mark for each changed line or collapsed region holding
  changes: a small yellow mark at the bar's left side, hollow like EDITOR-008 in the capture (capture). Other marks
  (errors, breakpoints, find results) are out of scope.
- **EDITOR-039** — The horizontal scroll bar sits in the bottom bar (EDITOR-041), between the bottom bar's left items
  and the caret position: a left triangle, a thumb 9 px tall in the same gray as the vertical thumb, and a right
  triangle (capture).
- **EDITOR-040** — Mouse wheel scrolls the view vertically; Shift with the wheel scrolls it horizontally (inferred).
  Ctrl+Up and Ctrl+Down scroll the view one line without moving the caret (public documentation).

### Bottom bar

- **EDITOR-041** — The editor's bottom bar is 17 px tall (at 90% zoom; question 1) with a gray fill (THEMEDARK-060),
  across the full width of the well. From left to right it holds: the zoom box (EDITOR-042), then the file health
  indicator (EDITOR-045), a 1 px vertical separator, a code cleanup button, the horizontal scroll bar (EDITOR-039),
  the caret position (EDITOR-046), and two boxed items for indentation and line endings (EDITOR-047, EDITOR-048)
  (capture). The capture also shows a third-party glyph right after the zoom box; Rustide omits it.
- **EDITOR-042** — The zoom box is a 60 px wide editable drop-down at the bar's left end, with a 1 px border and a fill
  lighter than the bar (THEMEDARK-060). It shows the current zoom as a number, a space and "%" (for example "90 %"),
  2 px from its left edge, and a small downward arrow 2 px from its right edge (capture). The user can type a zoom
  level into it (public documentation: product blog) or pick one from its list; the list's values are open
  (question 3).
- **EDITOR-043** — Zoom scales the editor's text, line height and left margins together (capture: all of them at 90%;
  inferred as a rule). Zoom belongs to each editor view: zooming one document does not zoom the others (public
  documentation: product blog). The zoom of a newly opened document is 100% (inferred).
- **EDITOR-044** — Ctrl + mouse wheel zooms in (wheel away) and out (wheel toward the user) (public documentation;
  directions inferred). Ctrl+Shift+. zooms in and Ctrl+Shift+, zooms out (public documentation). The step between
  levels and the smallest and largest zoom are open (question 3).
- **EDITOR-045** — The file health indicator shows a green round check glyph and "No issues found" when the file has
  no errors or warnings (capture; public documentation: options page, "Show file health indicator"). It needs
  diagnostics from language services; until then Rustide shows it only when it can tell the truth (AGENTS.md rule 30),
  so the basic editor leaves it out (inferred). The code cleanup button next to it is out of scope.
- **EDITOR-046** — The caret position reads "Ln: " and the 1-based line number, then "Ch: " and the 1-based character
  position within the line (capture: with the caret after the 17th character of line 26 it reads "Ln: 26" and
  "Ch: 18"). It updates as the caret moves (inferred).
- **EDITOR-047** — A boxed item shows how the file is indented: "SPC" for spaces (capture); "TAB" for tabs (inferred).
  The box has a 1 px border slightly lighter than the bar (THEMEDARK-060).
- **EDITOR-048** — A boxed item at the bar's right end shows the file's line endings: "LF" (capture); "CRLF" and "CR"
  for the other kinds (inferred). Public documentation lists, for Visual Studio 2022, the bar's possible items as
  Line/Col, Selections, Insert/Overwrite, Tab/Space and Line endings, which the user can turn off (options page, "Show
  editing context in the editor"). What clicking the indentation and line ending items does is open (question 11).

### Keyboard: moving the caret

All keys below are the documented defaults of the General profile (public documentation), unless marked inferred.

- **EDITOR-049** — Left and Right move the caret one character; Up and Down move it one line, keeping its horizontal
  position as well as the line allows (keeping the position is inferred).
- **EDITOR-050** — Home moves the caret to the start of the line and End to its end. Home first goes to the line's
  first non-blank character, and a second Home goes to column 1 (inferred; question 12).
- **EDITOR-051** — Ctrl+Left and Ctrl+Right move the caret to the previous and next word.
- **EDITOR-052** — Page Up and Page Down move the caret and the view by one page.
- **EDITOR-053** — Ctrl+Home and Ctrl+End move the caret to the start and the end of the document.
- **EDITOR-054** — Ctrl+Page Up and Ctrl+Page Down move the caret to the top and bottom line of the view, without
  scrolling (public documentation, Text Editor context; this takes precedence over the global Ctrl+Page Up and
  Ctrl+Page Down tab shortcuts while the editor has focus, inferred).
- **EDITOR-055** — Moving the caret onto a hidden line is not possible: Up and Down step over a collapsed region as one
  line (inferred).

### Keyboard and mouse: selecting

- **EDITOR-056** — Each caret movement of EDITOR-049 to EDITOR-054 with Shift held extends the selection from where it
  started (the anchor) to the new caret position: Shift+arrows, Shift+Home, Shift+End, Ctrl+Shift+Left,
  Ctrl+Shift+Right, Shift+Page Up, Shift+Page Down, Ctrl+Shift+Home, Ctrl+Shift+End.
- **EDITOR-057** — Ctrl+A selects the whole document.
- **EDITOR-058** — Esc clears the selection, leaving the caret where it is.
- **EDITOR-059** — Clicking in the text places the caret at the nearest character boundary and clears the selection.
  Dragging selects from the press point to the pointer, scrolling the view when the pointer leaves it (inferred).
- **EDITOR-060** — Double-clicking a word selects the whole word (public documentation: the "Select subword on double
  click" option, off unless chosen, makes it select part of a word instead).
- **EDITOR-061** — Shift+click extends the selection from its anchor to the clicked point (inferred).
- **EDITOR-062** — Clicking in the selection margin selects the line; dragging there selects lines (EDITOR-009).
- **EDITOR-063** — Shift+Alt with arrows, and Alt with a drag, make a box (column) selection (public documentation for
  the keys). Box selection is out of scope for the basic editor.

### Keyboard: editing

- **EDITOR-064** — Typing a character inserts it at the caret; with a non-empty selection, the typed character replaces
  the selection (replacement inferred).
- **EDITOR-065** — Backspace deletes the character before the caret, Delete the character after it; with a non-empty
  selection, either deletes the selection (inferred). Ctrl+Backspace deletes to the start of the word, Ctrl+Delete to
  its end.
- **EDITOR-066** — Enter breaks the line at the caret. The new line is indented like the line above (public
  documentation: "Block" indenting matches the previous line; "Smart" indenting by language comes with language
  support).
- **EDITOR-067** — Tab inserts indentation at the caret: spaces up to the next indent stop when the file indents with
  spaces, otherwise a tab (public documentation: insert spaces or keep tabs; default sizes 4). With a selection over
  several lines, Tab indents every selected line by one level (inferred).
- **EDITOR-068** — Shift+Tab removes one level of indentation from the caret's line, or from every selected line
  (public documentation for the key; the multi-line behavior is inferred).
- **EDITOR-069** — Ctrl+Z undoes the last edit; Alt+Backspace does the same. Ctrl+Y redoes; Ctrl+Shift+Z and
  Shift+Alt+Backspace do the same. Typing a run of characters undoes as one step (inferred; question 13). Undo restores
  the selection the edit started from (inferred).
- **EDITOR-070** — Ctrl+X cuts and Ctrl+C copies the selection to the clipboard; Shift+Delete and Ctrl+Insert do the
  same. Ctrl+V pastes at the caret, replacing any selection; Shift+Insert does the same.
- **EDITOR-071** — With nothing selected, Ctrl+X cuts and Ctrl+C copies the caret's whole line, including its line
  ending (public documentation: option "Cut or Copy the current line without selection", on by default (inferred)).
  Pasting such a line inserts it as a whole line above the caret's line (inferred; question 14).
- **EDITOR-072** — Ctrl+L cuts the caret's line, and Ctrl+Shift+L deletes it.

### Outlining commands

These are in the **Edit > Outlining** menu (public documentation).

- **EDITOR-073** — **Toggle Outlining Expansion** (Ctrl+M, Ctrl+M) collapses or expands the innermost region at the
  caret.
- **EDITOR-074** — **Toggle All Outlining** (Ctrl+M, Ctrl+L) sets all regions to the same state: if some are
  collapsed, all are expanded; otherwise all are collapsed (public documentation describes the mixed case; the
  all-expanded case is inferred).
- **EDITOR-075** — **Collapse to Definitions** (Ctrl+M, Ctrl+O) collapses the members of all types.
- **EDITOR-076** — **Stop Outlining** (Ctrl+M, Ctrl+P) removes all regions from the document: every region expands and
  the expander glyphs disappear. **Start Automatic Outlining** in the same menu turns them back on.
- **EDITOR-077** — A chord such as Ctrl+M, Ctrl+M is two key presses in a row; after the first, the editor waits for
  the second (how the waiting state is shown is open, question 15).

### Zoom commands

- **EDITOR-078** — **Zoom In** (Ctrl+Shift+.) and **Zoom Out** (Ctrl+Shift+,) change the active editor's zoom by one
  step, as Ctrl + mouse wheel does (EDITOR-044). The zoom box shows the new value at once (inferred).

### Document commands

- **EDITOR-079** — **File > Open > File...** (Ctrl+O) opens the operating system's file dialog; choosing a file opens it
  in a new editor tab and activates it, or activates its tab if it is already open (activation of an open file is
  inferred).
- **EDITOR-080** — **Save** (Ctrl+S) saves the active document; its tab loses the "*" marker (DOCWELL-009).
  **Save All** (Ctrl+Shift+S) saves every changed document.
- **EDITOR-081** — **Close** (Ctrl+F4) closes the active document. (Ctrl+W does the same in the General profile, but
  not in the Visual C# profile, public documentation; Rustide binds Ctrl+F4 (inferred) and the operator decides about
  Ctrl+W.) Closing a document with unsaved changes asks whether to save (inferred; the prompt is open, question 16).
- **EDITOR-082** — Ctrl+Tab and Ctrl+Shift+Tab switch to the next and previous document in the order they were last
  used, with a navigator list while Ctrl is held (public documentation names these "nav" commands; the list's look is
  open, question 17). Ctrl+F6 and Ctrl+Shift+F6 switch to the next and previous document window directly.
- **EDITOR-083** — Ctrl+Alt+Page Down and Ctrl+Alt+Page Up activate the next and previous tab in tab order (public
  documentation).
- **EDITOR-084** — Ctrl+Alt+Down opens the list of open documents (DOCWELL-016).

### Automation

- **EDITOR-085** — Everything above that a user can do (open, move the caret, select, edit, undo, collapse, zoom,
  save, close) is a command that also works headless and through MCP, and the editor's state (open documents, their
  text, caret, selections, collapsed regions, zoom) can be read (AGENTS.md rules 22 and 61; not an observation).

## Measurements

Measured on the two operator captures (1651 × 953 and 1452 × 837 crops of the main window, display scale as in the
earlier whole-window capture, editor zoom 90%). Colors are single-pixel samples (System.Drawing GetPixel) of the PNGs;
for text and thin glyphs, the brightest pixel found, which may be dimmer than the true color. "Offset" is image x
minus the x of the document well's left border.

| Item | At 90% zoom (measured) | About at 100% (÷ 0.9, inferred) | How measured |
|---|---|---|---|
| Indicator margin | offsets 1–15 (15 px), #333333 | 17 px | pixel row |
| Line number right edge | offset 67 | 74 | glyph extents, 1 to 2 digits |
| Line number digits | 8 px tall; #8A8A8A; caret line #E0E0E0 | 9 px tall | glyph extents |
| Change mark column | offsets 100–104 (5 px), line height | 6 px | pixel rows and columns |
| Expander glyph column | offsets 107–114 (8 px); axis at offset 111 | axis at 123 | glyph extents |
| Expanded chevron | 8 × 6 px, brightest #D3D3D3 | 9 × 7 px | glyph extents |
| Collapsed chevron | 5 × 8 px, brightest #C1C1C1 | 6 × 9 px | glyph extents |
| Region line | 1 px, #545454 (#5B5B5B where two overlap); end tick 4 px | 1 px; tick 4 px | pixel columns |
| Gap between region line and a glyph | 3 px above and below | 3 px | pixel column |
| Text area left edge | offset 123 | 137 | collapsed-row fill, selection, current line box |
| Character pitch | 6.85 px (6.83–6.86 over lines of 143 and 172 characters) | 7.6 px | glyph extents |
| Line pitch | 15.3 px (36 lines in 551 px) | 17 px | line number rows |
| Structure guide | 1 px; #676767 dashes; period 5.4 px, about 3.5 px drawn | period 6 px: 4 px dash, 2 px gap | pixel column |
| Guide offset from the character cell | 2 px | 2 px | guides at columns 0, 4, 8 |
| Current line box | 15 px tall; top and bottom 2 px (#3D3D3D, #464646); left 1 px #414141 | 2 px border #464646 | pixel rows and columns |
| Caret | 2 columns: #959595 to #A4A4A4 and #4D4D4D; line height | about 1 px | pixel columns |
| Selection | fill #264F78; last row darker #213040 | — | pixel columns |
| Collapsed row | fill #232323 from the text area to the scroll bar; box border #747474 (#7F7F7F corners); text brightest #808080 | — | pixel rows |
| Hollow change mark | 1 px outline #BA9F30 (corners #CDAE31), 5 × 15 px | — | pixel rows |
| Plain text | brightest #D9D9D9 | — | glyph samples |
| Vertical scroll bar | about 20 px wide; thumb 11 px wide #4D4D4D; track #2E2E2E; arrows #999999, 5 px tall | same (inferred) | pixel rows and columns |
| Caret mark in scroll bar | 2 px tall, full bar width, #DCDCDC | — | pixel column |
| Bottom bar | 17 px tall, fill #2E2E2E, followed by the well's 1 px bottom border | question 1 | pixel column |
| Zoom box | offsets 1–60 (60 px) × 17 px; fill #383838; border #424242; text from offset 3, #F6F6F6; arrow offsets 52–57, #D6D6D6 | — | pixel extents |
| File health indicator | glyph offsets 104–114 (11 px), green #92E492; label offsets 120–203 | — | pixel extents |
| Separator | offset 262, 1 px × 13 px, #B6BDC5 | — | pixel column |
| Horizontal scroll bar | left arrow offsets 331–335; thumb 342–1129, 9 px tall #4D4D4D; right arrow 1236–1240 | — | pixel row |
| Caret position | "Ln: 26" offsets 1269–1298; "Ch: 18" offsets 1317–1348; text #F6F6F6, capitals 8 px tall | — | pixel extents |
| Indentation item | box offsets 1358–1396, border #3E3E42; "SPC" 1368–1386 | — | pixel extents |
| Line endings item | box offsets 1397–1427; "LF" 1407–1417 | — | pixel extents |
| Well width in the capture | 1429 px including borders | — | pixel row |

## Edge cases

- Empty file: one line, numbered 1, with the caret at its start (inferred).
- A file whose last line has no line ending: not observed.
- Very long lines: the horizontal scroll bar's thumb shrinks; word wrap (Ctrl+E, Ctrl+W, public documentation) is out
  of scope.
- Very large files (100,000 lines): the line number margin widens to fit the largest number (inferred), and
  performance budgets apply (AGENTS.md rule 46).
- Editing inside a collapsed region (for example by Find and Replace): the region may lose its outlining (public
  documentation); typing with the caret on a collapsed row expands the region (inferred; question 6).
- A block whose opening brace sits at the end of the declaration line: where its guide starts is inferred from
  EDITOR-022 (question 5).

## Out of scope

- Syntax highlighting and semantic coloring (later, AGENTS.md rule 4); brace matching; delimiter highlighting; the
  highlighted box around other occurrences of a word (seen on one word in a capture).
- Reference hint rows above declarations, test status hints, quick action glyphs (a small screwdriver seen left of the
  text), completion lists, error squiggles, the file health indicator's contents and code cleanup.
- The navigation bar (DOCWELL-020) and splitting the editor.
- Box selection, multiple carets, drag and drop of text, word wrap, visible white space, sticky scroll, line spacing
  options, the scroll bar's map mode, bookmarks and breakpoints.
- Encoding detection and conversion; the Insert/Overwrite and Selections items of the bottom bar.

## Open questions

1. Does the bottom bar (its height, the zoom box, the text) scale with the zoom, as the margins do? Please capture the
   editor at 100% zoom, the same file and scroll position as now, so every size can be measured without dividing by
   0.9.
2. Which editor font and size are set? Please capture Tools > Options > Environment > Fonts and Colors with "Show
   settings for" set to Text Editor. (The measured pitch, 7.6 px at 100%, is a little narrower than Cascadia Mono at
   10 points would give.)
3. Please capture the zoom box's list open, and say the smallest and largest zoom reachable with Ctrl + mouse wheel and
   how much one wheel notch changes it.
4. Is change tracking on in the captures, and how do the marks of changed and of saved lines look? Please edit
   two lines, capture, save, and capture again, at 100% zoom.
5. Please capture a block whose opening brace is at the end of the declaration line, to see where its guide starts.
6. What happens when the user types on a collapsed row, or presses Delete or Backspace next to it?
7. How does the outlining margin look while the pointer is over a region (the highlight color, and whether the region's
   text is highlighted too)? Please capture it at 100% display scaling.
8. What replacement text does a collapsed class, method or `#region` show (for example "{...}", or the region's
   name)? Please collapse one of each and capture.
9. How far can the view scroll past the last line: until the last line is at the top, or by one page?
10. Please capture a selection spanning three lines (does the fill run to the right edge of the view on the lines
    that continue?), and the same selection after clicking into Solution Explorer (the unfocused selection color).
11. What happens when the "SPC" and "LF" items are clicked? Please capture any menu they open.
12. With the caret in the middle of an indented line, what do the first and second Home presses do?
13. Does undo take back typing word by word, or a whole run of typing at once?
14. After copying a whole line with nothing selected (EDITOR-071), where does Ctrl+V put it when the caret is in the
    middle of another line?
15. After pressing Ctrl+M, is there any sign in the status bar that the editor waits for the second key?
16. Please capture the prompt shown when closing a document with unsaved changes.
17. Please capture the window shown while Ctrl+Tab is held with several documents open.
