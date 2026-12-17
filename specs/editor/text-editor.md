# Text editor

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured, editor zoom 90%
Observer: agent session, 2026-12-17; revised by a second agent session, 2026-12-17, from three more captures, a
capture of Rustide itself and the operator's review of Rustide's first editor (marked **operator**); revised by a third
agent session, 2026-12-17, from two more captures and the operator's feedback on column carets and zoom
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/finding-and-replacing-text (page dated 2026-10-08, multi-caret
selection); https://devblogs.microsoft.com/visualstudio/?p=183943 ("Improving your productivity in the Visual Studio
Editor", 2018-08-30: multiple carets, duplicate, expand selection);
https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/preprocessor-directives (page dated 2026-05-01);
https://learn.microsoft.com/en-us/cpp/preprocessor/region-endregion and
https://learn.microsoft.com/en-au/archive/blogs/zainnab/visual-studio-2013-organize-your-code-with-named-regions
(region names); https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getcaretblinktime (caret blink
time, page dated 2024-02-22);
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
edits, collapses regions they are not working on, and zooms. This spec covers the basic editor: what it shows, the
standard keyboard and mouse behavior, and the line, selection and multiple-caret commands a programmer reaches for
while editing. Syntax highlighting, language services and the navigation bar
([../shell/document-well.md](../shell/document-well.md), DOCWELL-020) come later. Colors are in
[../theme/dark.md](../theme/dark.md).

The code in the captures is the operator's private work. This spec describes only its structure ("a class", "a method
body", "a documentation comment"), never its text.

Each requirement names its source: **capture**, **public documentation**, **operator** (a decision the operator stated
while reviewing Rustide; it is authoritative even where the product differs), or **inferred** (a reading of the
evidence that a capture or the operator should confirm).

**Second round.** One newer capture puts the product (left, 90% zoom, with semantic coloring) beside Rustide's first
editor (right, 100% zoom, no coloring), showing the same kind of code: a method whose parameter list spans many lines,
two `if` statements whose body is a single statement on the next line without braces, and a `return` of a constructor
call whose argument list spans many lines. Another capture shows only Rustide, with the operator's red marks on two of
its guide lines. Measurements from both are in the table under "Structure guides compared".

**Third round.** Two more captures and the operator's feedback on Rustide's column carets. The first capture shows only
the product, at 90% zoom: a rectangle selected with the mouse across five lines of a method body, most of it in the
empty space past the lines' ends. The second puts Rustide (left, 100% zoom, no coloring) beside the product (right,
90% zoom, with semantic coloring), each with four column carets made with Shift+Alt and an arrow key over the same
kind of lines: two long lines and two shorter ones that end before the carets' column. The operator's feedback: Alt+drag
and Ctrl+Shift+drag make no rectangular selection in Rustide, and Shift+Alt+arrows put the new carets at the end of
shorter lines instead of in the caret's column. The same round records operator decisions on the zoom box
(EDITOR-042, EDITOR-044) and answers question 26. Measurements are in the table under "Column carets compared".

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
  sits, through the line of its closing brace), and a group of lines at the top of the file. When a member's
  declaration spans several lines (a parameter list over many lines), its region and its glyph start on the
  declaration's last line, the one that ends the parameter list just before the body, not on its first line: the
  margin beside the earlier declaration lines shows only the enclosing region's line (capture, second round; Rustide
  already does this). Which constructs form regions comes from the language (inferred; Rustide computes them from the
  syntax tree, AGENTS.md rule 4). Further regions: EDITOR-088 (multi-line statements), EDITOR-089 and EDITOR-090
  (preprocessor directives).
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
  the language and is open (question 8). For a `#region` the replacement text is the region's name (EDITOR-089).
- **EDITOR-017** — The whole row of a collapsed region, from the text area's left edge to the vertical scroll bar, has
  a fill slightly lighter than the editor background (THEMEDARK-058) (capture, both captures).
- **EDITOR-018** — Hovering over a collapsed region's box shows the hidden text in a tooltip (public documentation).
- **EDITOR-019** — Copying or cutting a collapsed region copies all its text; pasting gives the text with its regions
  expanded (public documentation). Undo and redo also undo and redo collapsing and expanding (public documentation).

### Collapsing keeps the view still

- **EDITOR-094** — Collapsing or expanding a region never scrolls the view on its own: the region's first line (the
  line with its glyph, which stays visible either way) stays at the same height on screen, and only the lines below
  it move up or down. This holds for a click on the glyph, a double-click in the outlining margin, Toggle Outlining
  Expansion and the other outlining commands (operator: Rustide's first editor scrolls the view to the caret's line
  after a collapse, so the user has to search for the line they just collapsed). The commands that change many
  regions at once (EDITOR-074 to EDITOR-076) keep the first line visible at the top of the view in place, or, if that
  line becomes hidden, the visible line that now contains it (inferred).
- **EDITOR-095** — When a collapse hides the caret, the caret moves to the start of the collapsed region's one
  visible line, and a selection reaching into the hidden lines is cleared (inferred). Moving the caret this way does
  not scroll the view (EDITOR-094); the caret's line is visible already, since it is the line that was toggled. A
  collapse started from the keyboard while the region's first line is scrolled out above the view scrolls just far
  enough to show that line at the top of the view (inferred; this is the only case where outlining scrolls).

### Preprocessor regions

- **EDITOR-089** — A `#region` directive and its matching `#endregion` form a collapsible region, from the `#region`
  line through the `#endregion` line, with the expander glyph on the `#region` line (operator: "#regions and other #
  preprocessors should also have collapsable arrows"; public documentation: C# reference, regions can be expanded and
  collapsed with the editor's outlining). The collapsed region shows one line: the region's name (the text after
  `#region` on its line, trimmed) in the collapsed box of EDITOR-016, at the column of the `#` (inferred from public
  documentation: the C++ reference says the region's optional name is shown in the code editor, and a Microsoft blog
  says C# shows it on the collapsed line without repeating it; question 18). A `#region` without a name shows
  `#region` in the box (inferred).
- **EDITOR-090** — A conditional compilation block, from an `#if` line through its matching `#endif` line, is a
  collapsible region with its glyph on the `#if` line (operator). The collapsed line shows the start of the `#if`
  line followed by " ..." in the box, like other regions (inferred). Whether each `#elif` and `#else` branch is also a
  region of its own is open (question 19); until it is answered, the block is one region.
- **EDITOR-091** — Preprocessor regions nest with each other and with brace regions as their lines say: a `#region`
  inside a class body is drawn inside the class's region line in the outlining margin, and a class inside a `#region`
  inside the region's line (inferred). C# does not allow a `#region` block to overlap an `#if` block (public
  documentation); a directive region that overlaps a brace region (opens inside one block and closes in another) is
  still shown, and the margin draws its line at its own nesting depth (inferred). Directive regions get no structure
  guide lines (inferred: they have no braces). Directives that cover only their own line (`#pragma`, `#nullable`,
  `#define`, `#error` and the like) get no glyph. A directive with no match (an `#endregion` or `#endif` without its
  start, or a start without its end) forms no region (inferred).

### Structure guide lines

- **EDITOR-020** — Dashed vertical structure guide lines show the extent of each multi-line block: a block in braces,
  and also a parenthesized list spread over several lines, such as a parameter list or an argument list (capture;
  public documentation: options page, "Show structure guide lines"). A statement whose body is a single statement
  without braces gets no guide (EDITOR-086).
- **EDITOR-021** — A guide line sits at the indentation of the line where its construct begins: for a block, the
  first line of the declaration or statement that owns the block (for a method, the line with its modifiers and name,
  even when its parameter list continues over more lines); for a parenthesized list, the first line of the statement
  or declaration that holds the list. The guide's x is that line's first non-blank character's column, on the
  vertical stroke of an opening brace placed at that column: 2 px right of the character cell's left edge at 90%
  (about 2 px at 100%; a third of a character width) (capture: guides of nested blocks at columns 0, 4 and 8 with
  four-space indentation; second round: a method body's guide at the method's column 4, although the line before its
  `{` is indented to column 8). *Revised:* Rustide's first editor places a block's guide at the indentation of the line
  just before the `{`, which puts the body guide of a method with a multi-line parameter list one level too deep,
  on top of the body's text (operator marked this as wrong).
- **EDITOR-022** — A block's guide runs from the top of the line after the line holding its opening brace to the
  bottom of the last line before the line holding its closing brace. A parenthesized list's guide runs from the top
  of the line after the line holding its opening parenthesis to the bottom of the line holding its closing
  parenthesis when that line also holds the last item (as in `last);`), or to the bottom of the last item's line when
  the closing parenthesis starts a line of its own (inferred for the second case). So for a method with a multi-line
  parameter list there are two guides at the same column: one beside the parameter lines, ending on the line with
  the closing parenthesis, and one beside the body; the line holding the `{` has no guide (capture, second round, in
  both the product and Rustide). Guides are drawn through blank lines, collapsed rows and reference hint rows alike
  (capture).
- **EDITOR-023** — Guide lines are 1 px wide and drawn in a mid gray (THEMEDARK-054) as dashes: one period is 6 px at
  100%, 4 px drawn and 2 px blank; at 90% the period is 5.4 px with about two thirds drawn, the dash ends blended into
  the background (capture, second round: the product at 90% measures 27 px for five periods, covering 0.67 of the
  length; Rustide at 100% draws exactly 4 px on, 2 px off in the same #676767). Each guide's pattern starts with a dash
  at its own top and runs on continuously, regardless of line boundaries; two guides at the same column, such as the
  parameter list's and the body's (EDITOR-022), each start their own pattern (capture: the body guide's dashes are
  about half a period out of step with the parameter list guide's above it).
- **EDITOR-024** — Guide lines are drawn over the caret line's highlight box and over the selection, blended with the
  selection color (capture).
- **EDITOR-025** — Guide lines take no room: text is not shifted by them (capture).
- **EDITOR-086** — An `if`, `else`, `for`, `foreach`, `while`, `do`, `using`, `lock` or `fixed` statement whose body is
  a single statement without braces gets no structure guide and no collapsible region, even when the body sits on the
  next line (operator: "single statement ifs don't have dashed lines"; capture, second round: two `if` statements
  with a one-line body show neither a guide nor a glyph; the loops and other statements are inferred to behave the
  same). When the body is a braced block, the block gets its guide and region as usual.
- **EDITOR-087** — A guide line is drawn under the text, never over it: where a character's glyph covers the guide's
  column (text written at a lower indentation than the block, such as a comment or a directive at column 0), the
  glyph is drawn whole on top of the guide (inferred: in the product's captures no guide crosses a character, while
  Rustide's first editor paints its misplaced guide's dashes over the characters' pixels).

### Multi-line statement regions

- **EDITOR-088** — A statement that spans several lines because of a parenthesized list (for example a `return` of a
  constructor call whose arguments are on lines of their own) is a collapsible region from the statement's first line,
  where its glyph sits, through the line where the statement ends (capture, second round: a glyph on such a statement's
  first line, and a region line ending with its tick on the last argument line, which holds the closing `);`; Rustide's
  first editor shows no glyph there). The argument list keeps its own guide (EDITOR-020).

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
  1 px wide (capture: spread over 2 pixel columns at 90%). It blinks as EDITOR-093 says.
- **EDITOR-093** — While the editor has keyboard focus, the caret blinks: it is shown for one blink interval, hidden
  for the next, and so on (operator: "the text caret doesn't pulsate, like any normal text cursor"). The interval is
  the operating system's caret blink time (public documentation: Windows gives the time to show or hide the caret in
  milliseconds, set by the user, or a value meaning "do not blink", in which case the caret stays shown); on systems
  without such a setting, 530 ms (inferred). Every caret movement, edit, click or selection change shows the caret at
  once and restarts the blink cycle, so the caret stays solid while the user types or moves it and starts blinking
  again one interval after the last action (inferred). With several carets (EDITOR-096) they blink together. When the
  editor loses focus the caret is hidden (inferred). Blinking changes only the caret: it causes no other repainting or
  work (AGENTS.md rule 46).

### Mouse pointer

- **EDITOR-092** — Over the text area the mouse pointer is the text-selection I-beam (operator: "cursor needs to be the
  beam one over the editor"). Over the margins, the scroll bars, the bottom bar and the navigation bar it is the normal
  arrow (inferred; whether the line number and selection margins show a different arrow is open, question 20). Over a
  collapsed region's box the pointer is the normal arrow, since the box is one unit (inferred). During a drag
  selection started in the text the pointer stays the I-beam (inferred).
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
  are open (question 10). A column rectangle's fill also covers the empty space past line ends (EDITOR-104).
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
  (question 3). *Revised (operator decision 2026-12-17):* the box's text is editable: clicking it lets the user type
  any whole-number zoom from 20% to 400%, written either as a percent ("150%", also "150 %") or as a bare integer
  ("150") (operator); spaces before and after the value are ignored (inferred). Enter applies the typed value to the
  editor at once; Esc puts back the current zoom's text and changes nothing (operator). A value outside 20 to 400, a
  number with a fraction, or text that is not a number leaves the zoom unchanged, and on Enter the box shows the
  current zoom again in its usual form ("90 %") (operator for the unchanged zoom; what the box shows is inferred).
  After Enter or Esc, keyboard focus returns to the editor's text; leaving the box any other way (clicking elsewhere)
  acts like Esc (inferred). A value applied from the box is shown in the usual form ("150" becomes "150 %") (inferred).
- **EDITOR-043** — Zoom scales the editor's text, line height and left margins together (capture: all of them at 90%;
  inferred as a rule). Zoom belongs to each editor view: zooming one document does not zoom the others (public
  documentation: product blog). The zoom of a newly opened document is 100% (inferred).
- **EDITOR-044** — Ctrl + mouse wheel zooms in (wheel away) and out (wheel toward the user) (public documentation;
  directions inferred). Ctrl+Shift+. zooms in and Ctrl+Shift+, zooms out (public documentation). The step between
  levels and the smallest and largest zoom are open (question 3). *Revised (operator decision 2026-12-17):* the zoom
  ranges from 20% to 400% (operator). Each Ctrl + mouse wheel step changes the zoom by 10 percentage points, up or
  down, and no longer steps through the zoom box's list (operator). The result is kept within 20 to 400: one step up
  from 395% gives 400%, and a step beyond either end does nothing (inferred). A step from a typed value that is not a
  multiple of 10 adds or subtracts 10 (155% becomes 165% or 145%) (inferred). One wheel notch is one step; on a
  touchpad or a wheel that reports smaller movements, movements add up until they make a notch's worth (inferred).
  The zoom box shows the new value at once (inferred).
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
- **EDITOR-063** — Shift+Alt with arrows, and Alt with a drag, make a column selection: one selection on each line
  of a rectangle of lines and columns. *Revised:* this is now in scope; EDITOR-103 and EDITOR-104 say how it works.
  *Revised (third round):* the rectangle keeps its columns on every line, also on lines too short to reach them
  (EDITOR-116); the operator's feedback also names Ctrl+Shift+drag for it (EDITOR-104).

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

### Multiple carets

The operator asked for "advanced text editing like Ctrl+Alt+Shift, Ctrl+Alt+Arrows, Alt+Arrows, etc (multi row
selection, etc)". The keys below are the product's documented defaults (public documentation: keyboard shortcuts page,
Text Editor context, and the multi-caret section of the find and replace page), unless marked otherwise. Command
labels are given in bold; they also appear in an **Edit > Multiple Carets** submenu (public documentation names the
submenu; its exact items are inferred from the command names).

- **EDITOR-096** — **Add Caret**: Ctrl+Alt+click adds a caret at the clicked point and keeps the existing carets and
  their selections (public documentation). Ctrl+Alt+drag adds a caret with a selection from the press point to the
  pointer (inferred). Ctrl+Alt+click on an existing caret removes that caret, unless it is the only one (inferred).
- **EDITOR-097** — **Insert Next Matching Caret** (Shift+Alt+.): adds a selection at the next occurrence, after the
  last added one and wrapping at the end of the document, of the text selected by the most recently added selection,
  with a caret at its end (public documentation: "adds selections matching your current selection", one at a time).
  With an empty selection, the first press selects the word at the caret instead of adding anything (inferred).
  Matching is exact and case-sensitive (inferred). When no further occurrence exists, nothing is added and the main
  window's status bar says so (inferred; AGENTS.md rule 30).
- **EDITOR-098** — **Skip Next Matching Caret** (Ctrl+Shift+Alt+.): moves the most recently added selection to the
  next occurrence, so an unwanted match can be skipped (public documentation: product blog, 2018; label inferred from
  the behavior).
- **EDITOR-099** — **Insert Carets at All Matching** (Shift+Alt+;): adds a selection at every occurrence in the
  document of the selected text (public documentation: keyboard shortcuts page; the product blog of 2018 gives
  Ctrl+Shift+Alt+, for the same action, question 21). With an empty selection it first takes the word at the caret
  (inferred).
- **EDITOR-100** — With several carets, every editing action applies at each caret at once, as one undo step: typing,
  Backspace, Delete, Enter, Tab, the word deletions, and each caret movement of EDITOR-049 to EDITOR-053 with or
  without Shift (public documentation: "make the same edit in two or more places at the same time"; Ctrl+Shift+arrow
  expands every selection). Carets whose selections come to touch or overlap merge into one (inferred).
- **EDITOR-101** — Copy and cut with several selections put the selections' texts on the clipboard one per line, in
  document order (inferred). Pasting text with as many lines as there are carets puts one line at each caret, in
  order; any other paste inserts the whole clipboard at every caret (public documentation).
- **EDITOR-102** — Esc removes every caret but the primary one (the first caret, or the last one added: question 22),
  and a second Esc clears its selection (EDITOR-058) (public documentation for Esc as "Selection cancel"; which caret
  stays is inferred).
- **EDITOR-103** — **Column carets from the keyboard**: Shift+Alt+Up and Shift+Alt+Down extend the selection to a
  rectangle and give it one caret per line, in the caret's column (public documentation: in Visual Studio 2022 these
  keys and Shift+Alt+drag "select with multiple carets"; an option switches them back to box selection, which Rustide
  does not offer, question 23). Shift+Alt+Left and Shift+Alt+Right widen or narrow the rectangle by one character,
  Ctrl+Shift+Alt+Left and Ctrl+Shift+Alt+Right by one word, Shift+Alt+Home and Shift+Alt+End to the start and the end
  of each line (public documentation for the keys). Every line of the rectangle gets its caret in the same column (the
  column of the caret the rectangle grew from, or the column Shift+Alt+Left or Right moved it to), whatever the line's
  length: a line that ends before that column,
  including an empty line, gets its caret in the empty space past its end, in that column (EDITOR-116) (operator:
  "adds carets on new lines at the end of the text on that line, not the column where the caret originally was
  located"; capture, third round: the product's four carets stand in one column, two of them 8 and 14 columns past the
  ends of their lines). Typing then replaces each line's part of the rectangle, or inserts on every line when the
  rectangle has no width (inferred); a line whose part lies wholly or partly past its end is first padded up to the
  rectangle's left column, as EDITOR-116 says (inferred). Columns are display columns, with tabs counted at the tab
  size (EDITOR-030) (inferred). *Revised:* the earlier text put a shorter line's caret at the line's end, with an empty
  selection; Rustide built it so, the column was lost on shorter lines, and the operator marked it wrong. How the
  carets are drawn: EDITOR-117.
- **EDITOR-104** — **Column carets with the mouse**: Shift+Alt+drag and Alt+drag make the same rectangle as
  EDITOR-103, from the press point to the pointer (public documentation for Shift+Alt+drag; Alt+drag from the earlier
  key documentation of EDITOR-063). The bottom bar's caret position (EDITOR-046) shows the primary caret (inferred).
  *Revised (third round):* the rectangle spans every line from the press point's line to the pointer's line, and the
  columns from the press point's column to the pointer's column, measured in display columns, so either corner may
  lie past the end of its line (capture: a drag over five lines whose left edge is in the middle of the first line's
  text and whose right edge is 11 columns past the end of the longest line). The selection fill covers the
  rectangle's columns on every line, including empty lines and the parts past each line's end, so it forms one solid
  rectangle with no gaps between the lines (capture: the fill is unbroken from the first line's top to the last line's
  bottom, and from the left edge to the right edge on all five lines, although on four of them the text ends before
  the left edge). Each line has a caret at the pointer's column, at the rectangle's edge where the drag ended
  (capture: a caret on all five lines at the right edge). The rectangle follows the pointer while the button is held;
  dragging past the view's edges scrolls as EDITOR-059 says (inferred). Alt+drag, Shift+Alt+drag and Ctrl+Shift+drag
  all make this rectangle (operator: "alt + mouse drag and ctrl+shift+mouse drag doesnt make a rectangular
  selection"; Ctrl+Shift+drag is not in the public documentation, question 27).
- **EDITOR-116** — **Carets past the end of a line**: a column caret (EDITOR-103, EDITOR-104) may stand in the empty
  space past the end of its line. There it is drawn exactly as on a long line, at the x of its column, with nothing
  between the line's last character and the caret (capture, third round: on two lines that end 8 and 14 columns before
  the carets' column, the product draws the caret at the same x as on the long lines, in empty background). Placing,
  moving or drawing such a caret does not change the text: the line keeps its length, the document is not marked
  changed, and nothing goes into undo (operator: the caret keeps its column; that no text changes is inferred, since
  the capture shows nothing added to the shorter lines). The selection fill of a rectangle is drawn there too
  (EDITOR-104). When the user types, pastes, or types over a rectangle at such a caret, that line is first filled with
  spaces from its end up to the caret's column (or the rectangle's left column), then the text is inserted there, so
  every line's insertion lands in the same column; the padding and the insertion are one undo step together with the
  edits at the other carets (inferred). The padding is always spaces, even in a file indented with tabs (inferred;
  question 28). Enter at such a caret breaks the line at its end, without padding (inferred). Backspace at such a caret
  moves it one column to the left without changing the text, and Delete there changes nothing on that line, while the
  carets on longer lines delete as usual (inferred; question 28). Left and Right move every column caret one column,
  so a caret past the end of its line stays in the carets' common column (Left from one column past the end puts it
  at the end); Up and Down move them as EDITOR-049 says; End puts each caret at its own line's end, Home as EDITOR-050
  says (inferred). Once only one caret is left (Esc, EDITOR-102), a caret past its line's end moves to the line's end
  (inferred). Outside column carets the caret never stands past a line's end: a single caret clicked past the end goes
  to the end (EDITOR-059), and the product's option to allow that everywhere is out of scope. The caret position
  (EDITOR-046) of a primary caret past its line's end shows the column it stands in, as if the line were padded
  (inferred). Through automation (EDITOR-085) each caret reports its place in the text and, separately, how many
  columns past the line's end it stands (zero on a normal caret) (inferred; AGENTS.md rule 61).
- **EDITOR-117** — **How several carets are drawn**: every caret is drawn on its own line, the line's full height, at
  its column's x, so column carets form one straight vertical row of bars, broken only by the gaps between lines
  (capture, third round, both captures). With several carets, no line gets the caret line's box (EDITOR-032), not even
  the primary caret's line (capture: the product draws no box on any of its four caret lines, while Rustide's first
  editor draws the box on the top caret's line). Only the primary caret's line number is drawn in near-white
  (EDITOR-005); the other caret lines' numbers stay gray (capture). The product draws the primary caret, the one on
  the line where the drag or the Shift+Alt+Up or Down movement ended, in a dark red, and the other carets in a dark
  blue, about 2 px wide (capture; which caret counts as primary is inferred from where each movement must have ended,
  question 22; whether those colors are the product's defaults is open, question 29). Until question 29 is answered,
  Rustide draws every caret in the caret color of EDITOR-031, all blinking together (EDITOR-093).

### Line and selection commands

- **EDITOR-105** — **Move Selected Lines Up** (Alt+Up) and **Move Selected Lines Down** (Alt+Down) move the caret's
  line, or every line the selection touches, one line up or down, past the neighboring line; the caret and selection
  move with the text (public documentation for the keys and labels; behavior inferred). At the first or last line
  nothing moves. A collapsed region next to the moved lines is passed as one line (inferred). With several carets,
  each caret's lines move (inferred).
- **EDITOR-106** — **Duplicate** (Ctrl+D) inserts a copy of the caret's line below it when nothing is selected, or a
  copy of the selected text right after the selection, and leaves the clipboard unchanged (public documentation:
  product blog). The caret moves into the copy (inferred).
- **EDITOR-107** — **Line Open Above** (Ctrl+Enter) and **Line Open Below** (Ctrl+Shift+Enter) insert an empty line
  above or below the caret's line, wherever the caret is in that line, and put the caret on it, indented like the
  caret's line (public documentation for the keys and labels; behavior inferred).
- **EDITOR-108** — **Expand Selection** (Shift+Alt+=) grows the selection to the next larger syntactic unit around it
  (word, expression, statement, block, member, type), and **Contract Selection** (Shift+Alt+-) steps back to the
  previous, smaller one (public documentation: product blog, "the next logical code block"). **Expand Selection to
  Containing Block** (Shift+Alt+]) grows it straight to the enclosing braced block (public documentation for the key;
  behavior inferred). Rustide takes the units from the syntax tree (inferred).
- **EDITOR-109** — **Make Uppercase** (Ctrl+Shift+U) and **Make Lowercase** (Ctrl+U) change the case of the selected
  text and keep it selected (public documentation for the keys; behavior inferred). With nothing selected, what they
  change is open (question 24).
- **EDITOR-110** — **Comment Selection** (Ctrl+K, Ctrl+C) puts a line comment marker at the start of every line the
  selection touches (or the caret's line), all at the smallest indentation among those lines; **Uncomment Selection**
  (Ctrl+K, Ctrl+U) removes one marker from each of those lines; **Toggle Line Comment** (Ctrl+/, and Ctrl+K, Ctrl+/)
  comments the lines if any of them is not commented and uncomments them otherwise (public documentation for the keys
  and labels; placement and toggling inferred). The marker comes from the document's language (`//` for C#); a
  language without line comments makes these commands report that they do not apply (inferred; AGENTS.md rule 30).
- **EDITOR-111** — **Line Transpose** (Shift+Alt+T) swaps the caret's line with the line below; **Word Transpose**
  (Ctrl+Shift+T) swaps the word at the caret with the next word (public documentation for the keys and labels;
  behavior inferred).
- **EDITOR-112** — **Swap Anchor** (Ctrl+K, Ctrl+A) moves the caret to the other end of the selection, keeping the
  selection (public documentation for the key and label; behavior inferred).
- **EDITOR-113** — **Go to Brace** (Ctrl+]) moves the caret to the bracket matching the one next to it; **Go to Brace
  Extend** (Ctrl+Shift+]) also selects up to it (public documentation for the keys and labels; behavior inferred).
- **EDITOR-114** — **Delete Horizontal White Space** (Ctrl+K, Ctrl+\\) removes the spaces and tabs around the caret, or
  within the selection (public documentation for the key and label; behavior inferred).
- **EDITOR-115** — The product binds no Text Editor command to Ctrl+Alt+Up, Ctrl+Alt+Left or Ctrl+Alt+Right; its
  global Ctrl+Alt+Down opens the tab list (EDITOR-084). Alt+Left and Alt+Right are bound to navigating back and
  forward and to word completion, which come with later features (public documentation). Rustide binds nothing new to
  these keys until the operator says what "Ctrl+Alt+Arrows" should do (question 25).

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
  save, close, add and remove carets, the line and selection commands) is a command that also works headless and
  through MCP, and the editor's state (open documents, their text, every caret and selection, collapsed regions, zoom)
  can be read (AGENTS.md rules 22 and 61; not an observation).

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

### Structure guides compared (second round)

The side-by-side capture is 1267 × 689: the product on the left at 90% zoom (line pitch 15.3 px), Rustide on the right
at 100% (line pitch 17 px). The Rustide-only capture is 1222 × 735 at 100%. Background #1E1E1E in all three. Positions
are image pixels.

| Item | Product (90%) | Rustide (100%) | How measured |
|---|---|---|---|
| Guide color | #676767 at the dashes' cores; ends blended (#5E5E5E, #4C4C4C, #424242, #393939, #303030, #272727) | #676767, no blending | pixel columns |
| Dash pattern | period 5.4 px (27 px for 5 periods); 0.67 of the length covered; about 3.6 px dash, 1.8 px gap | period 6 px: 4 px dash, 2 px gap | pixel columns, intensity summed over 5 periods |
| Pattern phase | restarts at each guide's top; the body guide is about half a period out of step with the parameter list guide above it at the same column | restarts at each guide's top | dash positions compared between columns |
| Guide x vs. brace | guide column x 137, `{` stroke at x 136–138 | guide x 727, `{` stroke at x 726–728 | pixel rows through the brace |
| Columns of the guides | 0, 4 (parameter list and body), 8 (argument list) at x 109, 137, 164 | 0 at x 697; 4 (parameter list only) at x 727; body guide at column 8, x 758 | pixel rows |
| Body guide of a method with a multi-line parameter list | column 4, the method's own column | column 8, the column of the last parameter line; its dashes replace the pixels of the body's characters | pixel columns |
| Line holding the `{` | no guide at its column | no guide at its column | pixel column |
| Guide beside single-statement `if` bodies | none | none of its own (the misplaced body guide at column 8 runs past the `if` lines) | pixel rows |
| Multi-line `return` with an argument list | expander glyph on its first line; region line ends with a tick on the last argument line; argument guide at the statement's column, from the next line through the last argument line | no glyph; argument guide coincides with the misplaced body guide | pixel columns |
| Outlining region line | #545454, #5B5B5B where two overlap | #545454 | pixel column |

In the Rustide-only capture the operator drew a red brace with a cross beside two guides: the guide beside a
constructor's multi-line parameter list (at the constructor's column, from the line after the one with the opening
parenthesis to the line with the closing parenthesis) and the guide beside its body (one level deeper than the
constructor, over the body's first characters). The second is the misplaced body guide described above. The first
matches what the product draws in the side-by-side capture. *Answered (operator, 2026-12-17):* that first guide is
correct and stays; only the misplaced body guide was wrong (question 26).

### Column carets compared (third round)

The rectangle capture is 686 × 245 and shows only the product at 90% zoom. The side-by-side capture is 1056 × 192:
Rustide on the left at 100% zoom, the product on the right at 90%. Background #1E1E1E in both. Positions are image
pixels. Columns count from 0 at the first character of the method declaration; the body's statements start at column
4 and the one-line bodies of its `if` statements at column 8. The code is indented with four spaces per level; no
tabs show.

| Item | Product | Rustide (100%) | How measured |
|---|---|---|---|
| Line pitch | 15.5 px (five lines in 78 px) | 17 px | fill rows; caret heights |
| Character pitch | about 6.9 to 7.0 px (a 29-character word in 201 px; two line ends 6 columns apart, 42 px apart) | about 7.6 to 7.7 px | glyph extents |
| Rectangle from a mouse drag | five lines: the first ends at column 58, inside the rectangle, then an empty line, then three lines ending at columns 26, 30 and 26, all before the rectangle's left edge; rectangle from column 41 to column 69 on all five, so its right edge is 11 columns past the longest line's end | — | fill edges against glyph columns |
| Rectangle fill | #264F78 from x 305 to x 497 on every line, unbroken between lines from y 99 to y 176; left edge pixel #22374B; last row #26496D | — | pixel rows and columns |
| Carets of the rectangle | one per line at x 498–499 (the right edge, the drag's end column): #0C70B5 and #163C55 on the four upper lines, each broken by 1 to 2 px where lines meet; #A4151C and #531718 on the bottom line | — | pixel column |
| Column carets from Shift+Alt+arrow | four lines; carets at x 891–892, column 41, on all four: the first line ends at x 834 (column 33, 8 columns short), the third at x 792 (column 27, 14 columns short), the second and fourth have text through the column and the caret stands between two characters | four lines; carets at x 286 (end of the first line, column 33), x 340 (second line, column 40, between two characters), x 241 (end of the third line, column 27), x 340 (fourth line, column 40) | pixel columns |
| Caret look | 2 px wide, 14 px tall; top line #891212 and #6E1515; the other three #0F5B8D and #134C71 (lighter where drawn over glyphs) | 1 px wide, 17 px tall, #DCDCDC on all four | pixel columns |
| Caret line box with several carets | none on any caret line | on the top caret's line: 2 px rows of #464646 at top and bottom, from x 4 to the pane's right edge | pixel rows |
| Line numbers | the top caret line's number bright, the other three gray | not in the crop | visual |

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
- Collapsing a region while several carets are inside it: each hidden caret moves to the collapsed line's start, and
  carets that end up in the same place merge (inferred from EDITOR-095 and EDITOR-100).
- Insert Next Matching Caret in a very large file: the search for the next occurrence must not block typing or
  scrolling (AGENTS.md rule 24); Insert Carets at All Matching with tens of thousands of matches is bounded by the
  performance budgets (AGENTS.md rule 46).
- A `#region` whose name is longer than the view: the collapsed box shows as much as fits (inferred).
- Deleting a `#endregion` or `#endif` line: the region disappears; if it was collapsed it expands first, so no text
  stays hidden without a glyph (inferred).

## Out of scope

- Syntax highlighting and semantic coloring (later, AGENTS.md rule 4); brace matching; delimiter highlighting; the
  highlighted box around other occurrences of a word (seen on one word in a capture).
- Reference hint rows above declarations, test status hints, quick action glyphs (a small screwdriver seen left of the
  text), completion lists, error squiggles, the file health indicator's contents and code cleanup.
- The navigation bar (DOCWELL-020) and splitting the editor.
- The option that lets a single caret stand past a line's end everywhere (EDITOR-116 allows it only for column
  carets).
- The option that makes Shift+Alt+arrows a box selection instead of column carets (EDITOR-103); drag and drop of
  text, word wrap, visible white space, sticky scroll, line spacing options, the scroll bar's map mode, bookmarks and
  breakpoints; Hide Selection and Stop Hiding Current (user-defined regions); Format Document and Format Selection
  (they need language services); next and previous highlighted reference.
- Encoding detection and conversion; the Insert/Overwrite and Selections items of the bottom bar.

## Open questions

1. Does the bottom bar (its height, the zoom box, the text) scale with the zoom, as the margins do? Please capture the
   editor at 100% zoom, the same file and scroll position as now, so every size can be measured without dividing by
   0.9.
2. Which editor font and size are set? Please capture Tools > Options > Environment > Fonts and Colors with "Show
   settings for" set to Text Editor. (The measured pitch, 7.6 px at 100%, is a little narrower than Cascadia Mono at
   10 points would give.)
3. Please capture the zoom box's list open, and say the smallest and largest zoom reachable with Ctrl + mouse wheel and
   how much one wheel notch changes it. *Partly answered (operator decision 2026-12-17):* Rustide's zoom ranges from
   20% to 400% and the wheel changes it by 10 percentage points (EDITOR-044); the list's values are still open.
4. Is change tracking on in the captures, and how do the marks of changed and of saved lines look? Please edit
   two lines, capture, save, and capture again, at 100% zoom.
5. Please capture a block whose opening brace is at the end of the declaration line, to see where its guide starts.
6. What happens when the user types on a collapsed row, or presses Delete or Backspace next to it?
7. How does the outlining margin look while the pointer is over a region (the highlight color, and whether the region's
   text is highlighted too)? Please capture it at 100% display scaling.
8. What replacement text does a collapsed class or method show (for example "{...}")? Please collapse one of each and
   capture. (For `#region`, see question 18.)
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
18. Please collapse a `#region` with a name, and one without, and capture both, to confirm that the collapsed box shows
    the name (EDITOR-089), and at which column.
19. With `#if`, `#elif`, `#else` and `#endif` in a file, does each branch get its own expander glyph, or only the `#if`
    line? Please capture the outlining margin beside such a block, expanded and with one branch collapsed.
20. Which mouse pointer shows over the line numbers and the selection margin (the normal arrow, or an arrow pointing
    to the right)? Please describe it, since pointers are not in screen captures.
21. Does Ctrl+Shift+Alt+, still select all matches (the 2018 product blog gives it; the current keyboard page lists only
    Shift+Alt+;)? Please look up the "Insert carets at all matching" command in Tools > Options > Environment > Keyboard
    and say which keys it lists.
22. After adding carets with Ctrl+Alt+click or Shift+Alt+., which caret stays when Esc is pressed: the first one, or
    the last one added? And does the view follow the caret added by Shift+Alt+. when the match is off screen?
23. Is "Use box selection" (Tools > Options > Text Editor > Advanced) off in your installation, so Shift+Alt+arrows
    make column carets? Rustide follows the documented default, column carets, and offers no box mode.
24. With nothing selected, what do Ctrl+U and Ctrl+Shift+U change: the character after the caret, the word at the
    caret, or nothing?
25. What should Ctrl+Alt+Up and Ctrl+Alt+Down do in the editor? The product binds them to nothing there (Ctrl+Alt+Down
    opens the tab list everywhere). Other editors use them to add a caret on the line above or below. Please decide;
    until then Rustide keeps the product's bindings.
26. In the Rustide capture with red marks, the guide beside the constructor's parameter list is marked too, but the
    product draws a guide in the same place in the side-by-side capture. What is wrong with that one: its position,
    that it is a separate guide from the body's, its dashes, or something else? *Answered (operator, 2026-12-17):*
    nothing; that guide is correct and stays as EDITOR-022 describes it.
27. The feedback names Ctrl+Shift+drag, alongside Alt+drag, as a way to make a rectangle (EDITOR-104). The public
    documentation gives Shift+Alt+drag. Should Ctrl+Shift+drag make a rectangle in Rustide, or was Shift+Alt+drag
    meant? Until answered, Rustide makes the rectangle with all three.
28. With column carets of which some stand past their lines' ends (EDITOR-116), what do Backspace and Delete do on the
    shorter lines, and is the padding typed there spaces even in a file indented with tabs? Please make four column
    carets over two long and two short lines, press Backspace, then Delete, then type a letter, and capture after
    each step (with Edit > Advanced > View White Space on, so the padding shows).
29. Are the product's caret colors in the third round's captures (dark red on the primary caret, dark blue on the
    others) its defaults, or set in Tools > Options > Environment > Fonts and Colors? Please capture that page with the
    caret items selected. A single caret in the earlier captures is light gray.
30. Zoom In and Zoom Out (Ctrl+Shift+. and Ctrl+Shift+,) change the zoom by one step "as Ctrl + mouse wheel does"
    (EDITOR-078), which now means 10 percentage points. Is that intended, or should the keys keep another step (for
    example the zoom box's list)?
