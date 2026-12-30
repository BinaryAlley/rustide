# Text editor

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured, editor zoom 90% (100% in some
fourth-round captures)
Observer: agent session, 2026-12-17; revised by a second agent session, 2026-12-17, from three more captures, a capture
of Rustide itself and the operator's review of Rustide's first editor (marked **operator**); revised by a third agent
session, 2026-12-17, from two more captures and the operator's feedback on column carets and zoom; revised by a fourth
agent session, 2026-12-18, from the operator's answers to open questions 1 to 27 and sixteen more captures; revised by
an agent session, 2026-12-18, from the capture of the options page and the operator's decision on the defaults
(EDITOR-007, EDITOR-008, EDITOR-038, EDITOR-039, EDITOR-133 to EDITOR-135)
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
(typing a zoom level); https://learn.microsoft.com/en-us/visualstudio/version-control/git-line-staging (published
screenshots of the change marks); https://learn.microsoft.com/en-us/visualstudio/ide/reference/options-text-editor-advanced
(place of the horizontal scroll bar)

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

**Fourth round.** The operator answered open questions 1 to 27 and made sixteen more captures of the product, all
cropped to one part of the window: the Fonts and Colors options page, the zoom box's list, change marks, a block whose
opening brace ends its declaration line, the preview tooltip of a collapsed region, a collapsed method and a collapsed
class, a selection over six lines with the editor focused and unfocused, the menus of the indentation and line ending
items, the prompt shown when closing a changed document, the window shown while Ctrl+Tab is held, collapsed `#region`
blocks with and without a name, a conditional compilation block, and the navigation bar after Ctrl+Alt+Up or Down. Some
of them are at 90% zoom (line pitch 15.3 px) and some at 100% (line pitch 17 px); each measurement says which.
Measurements are in the table under "Fourth round".

**Zoom note.** The first two captures show the editor at 90% zoom (the zoom box reads "90 %"). The editor's text and
its left margins scale with the zoom; the bottom bar does not (EDITOR-041). Sizes below are measured at 90% and also
given at 100% by dividing by 0.9, marked "about"; the fourth round's captures at 100% zoom confirm the character pitch
(7.6 px) and the line pitch (17 px); the other 100% values are still inferred.

## Requirements

### Layout

- **EDITOR-001** — Inside the document well, below the tab strip and the navigation bar, the editor shows from left
  to right: the left margins (EDITOR-002), the text area, and the vertical scroll bar (EDITOR-036). Below them runs
  the editor's bottom bar (EDITOR-041) across the full width of the well, holding the zoom box, the horizontal scroll
  bar and the caret position (capture).
- **EDITOR-002** — The left margins are, from left to right: the indicator margin (EDITOR-003), the inheritance margin
  when it is shown (INHERIT-001), the line number margin (EDITOR-004), a selection margin holding the change marks
  (EDITOR-007, EDITOR-008), and the outlining margin (EDITOR-010). There are no lines or fills between them; all but the
  indicator margin share the editor background (capture). At 90% zoom, without the inheritance margin, the text area
  starts 123 px from the well's left border (about 137 px at 100%); the inheritance margin adds its width to that
  (INHERIT-001).
- **EDITOR-003** — The indicator margin is a strip along the editor's left edge, 15 px wide at 90% (about 17 px at
  100%), filled a lighter gray than the editor (THEMEDARK-052). It holds glyphs such as breakpoints and bookmarks
  (public documentation: options page, "Indicator margin"). In the captures it is empty; when the inheritance margin
  is combined with it, the inheritance icons are drawn there (INHERIT-008). The setting `editor.indicator-margin`, on by
  default, says whether the strip is there (OPTEDITOR-001). Without it everything right of it moves left by its width,
  and the icons in it, such as those of breakpoints, are not drawn; what they stand for stays (decision).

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

- **EDITOR-007** — **Change marks.** While change tracking is on (public documentation: options page, "Track changes"),
  the selection margin marks the lines that were changed. The setting `editor.track-changes`, on by default, switches it
  (OPTEDITOR-001). While it is off, nothing is compared and nothing is asked of Git: there are no marks in the margin,
  in the scroll bar (EDITOR-038) or in the editor's state. Rustide still remembers the text as it was opened and as it was
  saved, so the marks are the same after switching it back on as if it had been on all the time (decision). What the
  lines are compared with is the setting
  `editor.change-tracking-mode` (capture and public documentation: options page, "Tracking mode"), which agents may
  change:

  | Choice | Value | The text is compared with | Marks |
  |---|---|---|---|
  | Git changes, the default (operator, 2026-12-18) | `git` | the file's version in the last commit | added, changed and deleted lines, each with a look of its own (EDITOR-133) |
  | File changes | `file` | the file as it was when it was opened | changed lines only: yellow when changed since the file was last saved, green when changed and saved (public documentation) |

  Each mark also says whether the change is saved (EDITOR-008). The marks stand in a column 5 px wide at 100% zoom
  (about 4.5 px at 90%; 5 px on screen in the operator's side-by-side comparison with the product at 91%, 2026-12-21),
  whose right side is 2 px left of the outlining margin's glyphs, and are as tall as their lines (capture). They mark
  whole lines, not characters, and follow every edit without making typing wait (AGENTS.md rule 24; decision).
- **EDITOR-008** — **Hollow means not saved, filled means saved** (published screenshots; capture: hollow yellow
  outlines beside lines just typed). A mark is one box around a whole run of consecutive lines with the same kind of
  change and the same state, with no line between the rows; a collapsed row counts as one row and takes the mark of the
  changes hidden in it (capture: one outline beside five rows the operator had just typed, two of them collapsed
  `#region` rows, and one beside at least seven rows). A hollow box is a 1 px outline, 5 px wide (capture; #D0B132 for
  yellow, THEMEDARK-059). A collapsed row that hides several kinds of change is marked as changed, and as not saved if
  one of them is not (decision).
- **EDITOR-133** — **The marks for "Git changes"** (THEMEDARK-291; published screenshots, except where marked):

  | Change since the last commit | Saved | Not saved |
  |---|---|---|
  | Added lines | filled green box | hollow green box |
  | Changed lines | blue box crossed by short dark diagonal slashes, about 7 px apart (capture; that it stands for saved changes is inferred) | hollow blue box with blue diagonal slashes inside |
  | Deleted lines | filled red triangle, pointing right, on the border between the two lines where they were | the triangle's outline (decision) |

  A line set back to its committed text has no mark, also while that is not saved yet, since it equals the last commit
  (decision). Where lines are replaced by a block of new lines, all the lines of that block count as changed, also when
  there are more new lines than old ones; only a block that replaces no old line is added. This covers deleted lines
  meeting changed ones and added lines meeting them alike (operator, 2026-12-21, in a side-by-side comparison with the
  product). Resting the pointer on a mark shows what it stands for, in our own words, such as "Added, not saved"
  (published screenshot for the kind of text).
- **EDITOR-134** — **Without a committed version.** With the choice "Git changes", a file that has no version in the
  last commit gets the marks of "File changes" instead: without a repository, outside it, in a repository without
  commits, a new file, also once it is staged, an ignored file, and a file Git cannot read (decision). It fits the
  captures, where a yellow outline stood beside lines just typed although "Git changes" was chosen (inferred). When the
  file gets a committed version, or loses it, the marks change by themselves.
- **EDITOR-135** — **What the marks really compare with is said.** The Git feature gives the marks of "Git changes"
  (GITLINK-030). While it has not answered yet, and in a Rustide without it, every file is treated as in EDITOR-134. The
  editor's state says both `changeTrackingMode`, the setting, and `changesComparedWith`, `lastCommit` or `file`, what
  the marks really show (AGENTS.md rules 30 and 61; decision). The default is `git`.
- **EDITOR-009** — Clicking in the selection margin (between the line numbers and the text) selects that whole line;
  dragging there selects consecutive lines (public documentation: options page, "Selection margin"). The setting
  `editor.selection-margin`, on by default, says whether the margin is there (OPTEDITOR-001). Without it the outlining
  margin and the text move left to the line numbers, and the change marks beside the lines are gone with their tooltips,
  while those in the scroll bar stay (EDITOR-038). A click on a line number selects the line with and without the margin.
  Whatever margins are there, the pointer always meets what is drawn under it (decision).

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
  its look is open, question 7). *Revised (operator, 2026-12-17):* hovering changes nothing in the margin or in the
  text: no highlight of the region's line, glyph or text. The only effect of hovering is the preview tooltip of a
  collapsed region (EDITOR-018).

### Collapsed regions

- **EDITOR-016** — A collapsed region shows as one line: the region's replacement text in a box, at the column where
  the region's first line's text starts. The box has a 1 px gray border (THEMEDARK-058) drawn around the characters'
  cells, and its text is drawn in a uniform gray instead of the usual colors. In the captures the replacement text is
  the start of the region's first line followed by " ..." (capture). For code blocks the replacement text is chosen by
  the language and is open (question 8). For a `#region` the replacement text is the region's name (EDITOR-089).
  *Revised (fourth round):* the first round's collapsed region was a `#region` whose name is a long row of "="
  signs around a word, so its box held the region's name, not the start of a line followed by " ..." (capture,
  first round, looked at again). There are two forms:
  - A region over a block or a multi-line construct (a type, a member, a multi-line statement, EDITOR-013 and
    EDITOR-088) keeps its first line's text in its usual colors, and right after that line's last character, with
    no space, shows a box holding "..." (three periods) in gray. The rest of the region, from the end of its first
    line through its last line, is hidden behind the box (capture, fourth round: a collapsed method shows its whole
    declaration line, which ends with its parameter list, then the box; a collapsed class shows its declaration line,
    then the box; neither shows its braces). At 100% zoom the box is 25 px wide (three character cells and 1 px more
    on each side) and as tall as the line, 17 px, with a 1 px #808080 border; the periods sit on the baseline, in a
    dim gray (capture).
  - A `#region` (EDITOR-089) shows only its box, holding the region's name, with nothing before it on the row.
  A multi-line documentation comment collapses like a block, keeping its first line and showing the "..." box
  (inferred; not captured).
- **EDITOR-017** — The whole row of a collapsed region, from the text area's left edge to the vertical scroll bar, has
  a fill slightly lighter than the editor background (THEMEDARK-058) (capture, both captures).
- **EDITOR-018** — Hovering over a collapsed region's box shows the hidden text in a tooltip (public documentation).
  *Revised (fourth round):* hovering over a collapsed region shows a preview tooltip (operator, 2026-12-17: also
  when hovering in the outlining margin beside it; capture). The tooltip holds the region's whole text, every line
  of it from the region's first line through its last (for a `#region`, from the `#region` line through the
  `#endregion` line), with the same syntax colors as in the editor, in the editor's monospaced font but smaller: a
  line pitch of 12.75 px while the editor, at 100% zoom, has 17 px (capture). It is a box with a #2E2E2E fill and a
  1 px border (#424242 on the left and top, #3A3A3A on the right and bottom), with the text 8 px from its left
  border and 7 px from its top and bottom borders; it is as wide as its longest line needs, ending 12 px past it. It
  opens below the collapsed row, its top 11 px below the row's bottom, its left edge near the pointer (capture; that
  it follows the pointer's x is inferred), and closes when the pointer leaves the box or the glyph (inferred).
  Whether hovering beside an expanded region shows a preview is not known; Rustide shows none there (inferred). A
  region with more lines than fit on the screen shows as many as fit (inferred).
- **EDITOR-019** — Copying or cutting a collapsed region copies all its text; pasting gives the text with its regions
  expanded (public documentation). Undo and redo also undo and redo collapsing and expanding (public documentation).
- **EDITOR-123** — **Editing at a collapsed row** (operator, 2026-12-17, answering question 6): typing a character
  with the caret on a collapsed row expands the region and inserts the character at the caret (operator: a space).
  Backspace with the caret right after the "..." box deletes everything the box stands for, so only the text before
  the box stays on the row (operator); the box counts as one unit for Backspace. Delete removes only a line break,
  not the hidden text (operator). Which line break that is depends on where the caret was, which the answer does not
  say: with the caret just before the box it would be the line break the hidden text starts with, and with the caret
  after the box the one that ends the region's last line; in both cases Delete removes the single next character of
  the text, as it does anywhere else (inferred; question 6). The caret stands either before the box or after it,
  never inside it: Left and Right step over the box as one character (inferred). Whether Backspace and Delete expand
  the region first, as typing does, is open (question 6); until it is answered, Backspace that deletes the box leaves
  nothing to expand, and Delete expands the region before deleting (inferred). All of these are one undo step each,
  and undo brings back the deleted text expanded (inferred).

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
  `#region` in the box (inferred). *Confirmed (operator, 2026-12-17; capture, fourth round):* a collapsed `#region`
  with a name shows only the name in the box, and one without a name shows `#region`; in both the box's left border
  is at the column where the `#region` line's text starts, 2 px left of the first character, with nothing before it
  on the row. At 100% zoom the box is as tall as the line (17 px) and as wide as its text's character cells plus
  about 1 px on each side; the border is #808080 and the text a uniform gray (capture: names of 4 and of about 165
  characters).
- **EDITOR-090** — A conditional compilation block, from an `#if` line through its matching `#endif` line, is a
  collapsible region with its glyph on the `#if` line (operator). The collapsed line shows the start of the `#if`
  line followed by " ..." in the box, like other regions (inferred). Whether each `#elif` and `#else` branch is also a
  region of its own is open (question 19); until it is answered, the block is one region. *Contradiction (fourth
  round):* the product makes no region of a conditional compilation block: beside an `#if`, `#elif`, `#endif` block
  the outlining margin shows no glyph on any of the three lines (operator, 2026-12-17: "they don't seem to be
  collapsible"; capture: a block whose branches hold only blank lines). This requirement is the operator's own
  decision, which stands even where the product differs, so Rustide keeps it until the operator says otherwise
  (question 31). Until then the collapsed line follows the code block form of EDITOR-016 (the `#if` line's text, then
  the "..." box) instead of the " ..." text above (inferred).
- **EDITOR-091** — Preprocessor regions nest with each other and with brace regions as their lines say: a `#region`
  inside a class body is drawn inside the class's region line in the outlining margin, and a class inside a `#region`
  inside the region's line (inferred). C# does not allow a `#region` block to overlap an `#if` block (public
  documentation); a directive region that overlaps a brace region (opens inside one block and closes in another) is
  still shown, and the margin draws its line at its own nesting depth (inferred). Directive regions get no structure
  guide lines (inferred: they have no braces). Directives that cover only their own line (`#pragma`, `#nullable`,
  `#define`, `#error` and the like) get no glyph. A directive with no match (an `#endregion` or `#endif` without its
  start, or a start without its end) forms no region (inferred).
- **EDITOR-150** — **`#region` blocks start collapsed** (operator, 2026-12-30). A document that is opened shows every
  `#region` block collapsed that has its `#endregion`, from the first time its text is drawn: the text is not shown
  first and folded afterwards. Blocks inside of a collapsed one are collapsed too, so opening the outer one shows them
  as one line each. This is about opening alone (decision, 2026-12-30): a block that is typed, pasted or that an outside
  change brings while the document is open stays open, and other regions, such as members, comments and `#if` blocks,
  start expanded. The setting `editor.collapse-regions-on-file-open` ("Collapse #regions on file open"), on by default,
  switches it off; a change of it holds for the documents that are opened from then on (decision).
- **EDITOR-151** — **What the user opened is open again** (operator, 2026-12-30). For each file Rustide remembers which
  `#region` blocks the user has expanded, and these start expanded: after its tab was closed, after the solution was
  closed, and after a restart (SOLSTATE-019). Files that are opened without a solution are remembered while Rustide
  runs. With the setting of EDITOR-150 off it is the other way round: blocks start expanded, and those that the user has
  collapsed start collapsed. What was remembered while the setting had the other value stays remembered and counts again
  when it is switched back (decision). What counts is what the user does to a region: clicking its glyph, Toggle
  Outlining Expansion and Toggle All Outlining, whoever runs them, an agent included. Stop Outlining expands
  everything for the moment and is not remembered (decision, 2026-12-30). Both panes of a split editor share this, as they
  share which regions are collapsed (SPLIT-015).
- **EDITOR-152** — **How a block is recognized again** (operator, 2026-12-30: which region in what file; decision for
  the rest): by its name, by the `#region` blocks around it, and by its number among those with the same name in the
  same block, and never by its line. So edits elsewhere, also by other programs, change nothing. A block that is not
  recognized, because it is new or has another name now, starts as the setting says. The letter case of the name
  counts, the white space around it does not. Of a name longer than 200 characters the beginning counts, and a block
  inside of more than 32 others is not remembered.
- **EDITOR-153** — **Nobody lands inside of a collapsed block** (decision, 2026-12-30). A jump, such as Go To
  Definition, an error, a search result, a pause of the debugger, a bookmark or a line from the command line, expands
  the blocks around its place, and so do the carets and selections that come back with a document (SOLSTATE-021) and the
  commands that put the main caret or its selection somewhere: `editor.set-selection`, `edit.insert-caret` and
  `editor.set-primary-selection`. Blocks that were expanded this way are not remembered: only what the user expanded is.
  Collapsing a region around the caret still moves the caret to its first line (EDITOR-095).
- **EDITOR-154** — **Comparisons, the peek view and previews start with everything expanded** (decision, 2026-12-30),
  since what they show has to be seen. What is collapsed or expanded there is not remembered.

### Structure guide lines

- **EDITOR-020** — Dashed vertical structure guide lines show the extent of each multi-line block: a block in braces,
  and also a parenthesized list spread over several lines, such as a parameter list or an argument list (capture;
  public documentation: options page, "Show structure guide lines"). A statement whose body is a single statement
  without braces gets no guide (EDITOR-086). The setting `editor.show-structure-guide-lines`, on by default, says whether
  they are drawn; without them nothing else changes (OPTEDITOR-001; decision).
- **EDITOR-021** — A guide line sits at the indentation of the line where its construct begins: for a block, the
  first line of the declaration or statement that owns the block (for a method, the line with its modifiers and name,
  even when its parameter list continues over more lines); for a parenthesized list, the first line of the statement
  or declaration that holds the list. The guide's x is that line's first non-blank character's column, on the
  vertical stroke of an opening brace placed at that column: 2 px right of the character cell's left edge at 90%
  and 3 px at 100% (a third of a character width, rounded to whole pixels; capture, fourth round at 100%: the guide
  of column 4 on the vertical stroke of a `{` at column 4) (capture: guides of nested blocks at columns 0, 4 and 8 with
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
  (capture). *Confirmed (fourth round):* when the opening brace ends the declaration line itself (`... ) {`), the
  body's guide starts at the top of the line right after the declaration line, at the declaration's column, and ends
  at the bottom of the line before the closing brace's line, the same rule (capture: a method at column 4 whose `{`
  ends its declaration line; the guide runs from the first body line through the last, and the closing brace's line
  has none).
- **EDITOR-023** — Guide lines are 1 px wide and drawn in a mid gray (THEMEDARK-054) as dashes: one period is 6 px at
  100%, 4 px drawn and 2 px blank; at 90% the period is 5.4 px with about two thirds drawn, the dash ends blended into
  the background (capture, second round: the product at 90% measures 27 px for five periods, covering 0.67 of the
  length; Rustide at 100% draws exactly 4 px on, 2 px off in the same #676767). Each guide's pattern starts with a dash
  at its own top and runs on continuously, regardless of line boundaries; two guides at the same column, such as the
  parameter list's and the body's (EDITOR-022), each start their own pattern (capture: the body guide's dashes are
  about half a period out of step with the parameter list guide's above it). *Measured at 100% (fourth round):* each
  6 px period of the product's guide is 3 px at #717171, 1 px at about half strength (#484848), 1 px of background
  and 1 px at half strength, so a dash covers 4 px with its ends on half pixels. The dash color at 100% is #717171;
  the #676767 measured at 90% is that color drawn 0.9 px wide (inferred: #1E1E1E plus 0.9 of the difference to
  #717171 gives #676767). THEMEDARK-054 should be checked against this (capture).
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
  (capture: 36 lines in 551 px). The font size the operator uses is open (question 2). *Answered (operator,
  2026-12-17; capture of the Fonts and Colors options page with settings shown for the text editor):* the editor font
  is Cascadia Mono at size 10, so Rustide's default editor font is Cascadia Mono 10 pt. At 100% zoom the product's
  character pitch is 7.6 px and its line pitch 17 px (capture, fourth round: an 85-character line 646 px long, and
  rows 17 px apart); why the pitch is a little narrower than Cascadia Mono's advance at 10 pt and 96 dpi (about
  7.8 px) is not known, and the line pitch includes spacing beyond the font's own height (inferred).
- **EDITOR-027** — Text without any coloring is near-white (THEMEDARK-050) on the editor background (THEMEDARK-046).
  Syntax coloring is out of scope here.
- **EDITOR-028** — The first line starts directly below the navigation bar, with no padding above it; the first
  character cell starts at the text area's left edge (capture).
- **EDITOR-029** — The view can be scrolled so that the last line is above the bottom of the view (capture: the last
  line of the file shows with empty editor below it while earlier lines are scrolled out at the top; how far past the
  end is open, question 9). *Answered (operator, 2026-12-17):* the view scrolls down until the last line is the first
  line at the top of the view, with only empty editor below it, and no further. With collapsed regions, the last
  line means the last visible row (inferred).
- **EDITOR-030** — Tabs are shown at the tab size, 4 columns by default; indentation is 4 columns by default (public
  documentation). The conventions of a project go before both, and before the kind of indentation and of line breaks
  that the file shows ([coding-conventions.md](coding-conventions.md)). The captured file is indented with four spaces per level (capture).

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
  editor loses focus the caret is hidden (inferred; capture, fourth round: after a click into Solution Explorer the
  editor draws no caret at the end of its selection). Blinking changes only the caret: it causes no other repainting or
  work (AGENTS.md rule 46).

### Mouse pointer

- **EDITOR-092** — Over the text area the mouse pointer is the text-selection I-beam (operator: "cursor needs to be the
  beam one over the editor"). Over the margins, the scroll bars, the bottom bar and the navigation bar it is the normal
  arrow (inferred; whether the line number and selection margins show a different arrow is open, question 20).
  *Revised (operator, 2026-12-17):* over the line number margin and the selection margin the pointer is an arrow
  pointing to the right instead of the normal arrow; it tells the user that a click there selects lines (EDITOR-009)
  (operator; that it is the normal arrow mirrored, pointing up and to the right, is inferred, since pointers do not
  show in captures). Rustide draws its own pointer image for it where the operating system has none (AGENTS.md rule
  16). Over the indicator margin and the outlining margin it stays the normal arrow (inferred). Over a
  collapsed region's box the pointer is the normal arrow, since the box is one unit (inferred). During a drag
  selection started in the text the pointer stays the I-beam (inferred).
- **EDITOR-032** — The caret's line is marked with a box around the line, without a fill: a 2 px border at top and
  bottom (THEMEDARK-055) and a thinner border at the left and right ends. The box spans from the text area's left
  edge to the vertical scroll bar and is the line's height (capture). Public documentation describes it as "a gray box"
  around the caret's line (options page, "Highlight current line"). The setting `editor.highlight-current-line`, on by
  default, says whether the box is drawn; the number of the line keeps its color without it (EDITOR-005; decision).
- **EDITOR-033** — While a selection is not empty, the caret line's box is not drawn (capture: second capture, with a
  selection on the caret's line, shows no box; inferred as a rule).

### Selection

- **EDITOR-034** — Selected text is shown on a blue fill (THEMEDARK-056) covering each selected character cell over the
  full line height; text keeps its own colors on it (capture). The fill of a line ends at the last selected character
  (capture, single-line selection). How a selection that spans line ends looks, and the unfocused selection color,
  are open (question 10). A column rectangle's fill also covers the empty space past line ends (EDITOR-104).
  *Answered (capture, fourth round, at 100% zoom):* a selection over several lines is filled line by line, and the
  fill does not run to the right edge of the view. On the first line it starts at the selection's start; on every
  later line it starts at the text area's left edge (column 0, including the indentation). On each line whose line
  ending is selected, the fill runs to one character cell past the line's last character, the cell standing for the
  line ending; an empty line inside the selection shows just that one cell (8 px at 100%). On the last line the fill
  ends at the caret. A line longer than the view is filled to the view's edge. So the fill's right edge is ragged,
  following each line's length (capture: a selection from a word in the middle of one line to the middle of a line
  five lines below, over lines of different lengths and one empty line). The fill is #264F78 while the editor has
  focus. When the editor loses focus (here, a click into Solution Explorer), the selection keeps the same shape and
  turns a neutral gray, #343434, and the caret is no longer drawn (capture).
- **EDITOR-035** — The selection is drawn over the caret line's area and under the text; structure guides show through
  it (EDITOR-024) (capture).

### Scroll bars

- **EDITOR-036** — The vertical scroll bar runs along the editor's right edge from below the navigation bar's split
  button down to the bottom bar, 20 px wide (19 to 20 px measured; not affected by the zoom, inferred). It has a dark
  track, an 11 px wide lighter thumb centered in it, and small gray triangles pointing up at its top and down at its
  bottom (THEMEDARK-017) (capture). A triangle is 9 px wide, 5 px tall and 6 px from the end of the bar (capture). The
  thumb, the marks of EDITOR-037 and EDITOR-038 and the pages of a press have the track between the triangles, which
  begins as far behind a triangle as that is from the end of the bar, so 17 px from the end (decision, after the
  measured horizontal bar). A bar too short for both gives each triangle half of it, and no triangle, thumb or mark is
  drawn that does not fit (decision). A peek view has the same bar (PEEK-005) (capture).
- **EDITOR-037** — The vertical scroll bar marks the caret's line with a 2 px light gray horizontal line across the
  bar's full width, at the place in the bar that matches the caret's line in the document (capture; THEMEDARK-061). It
  is beside the thumb while the line is in view, and beside its middle when the line is in the middle of the view
  (operator with a capture, 2026-12-20); the same holds for the other marks.
- **EDITOR-038** — The vertical scroll bar also shows the marks of EDITOR-007 at its left side, 6 px wide (capture;
  confirmed in the operator's side-by-side comparison with the product, 2026-12-21), at the place that matches the lines,
  in the same colors, filled or hollow in the same way. The marks stand for the text's lines alone: reference hints above
  lines take no room in them, so they do not shift marks or open gaps around hinted lines (operator, 2026-12-21). A
  deletion is a filled or hollow box in red as tall as a line, starting just above the line and reaching the changed
  lines below it (published screenshot; capture for the striped blue one and its width; operator, 2026-12-21). A mark is
  as tall as the lines it covers and at least 3 px tall (decision). Other marks (errors, breakpoints, find results) are
  out of scope.
- **EDITOR-039** — **The horizontal scroll bar** is a left triangle, a thumb 9 px tall in the same gray as the vertical
  thumb, and a right triangle (capture). The triangles are those of EDITOR-036, lying on their side: 5 px long and 9 px
  tall, 6 px from the ends of the bar and 6 px from the track between them (capture). Where the bar is, is the setting `editor.horizontal-scroll-bar-location` (options
  page, "Editor horizontal scrollbar location"), which agents may change:

  | Choice | Value | Where |
  |---|---|---|
  | Adjust according to available space, the default (operator, 2026-12-18) | `adjust` | in the bottom bar while there is room, else above it |
  | Always show in the bottom bar | `in-bottom-bar` | in the bottom bar (EDITOR-041), between its left items and the caret position (capture), however narrow |
  | Always show above the bottom bar | `above-bottom-bar` | in a row of its own between the text and the bottom bar (public documentation), across the full width of the text area, as tall as the bottom bar (decision) |

  The documentation only says that the first choice adjusts the bar to the available space. Rustide takes that to mean
  (decision): the bar stays in the bottom bar as long as at least 120 px are left for it, triangles included, and moves
  into the row above when there is less, as in a narrow window. Only the width decides, never the text, so the bar does
  not jump while the user types, scrolls or selects: the items that come and go (SELCOUNT-003, OVERWRITE-030) do not
  count, and the caret position counts with a fixed width, enough for a line and a column of seven digits each
  (decision, 2026-12-19). The row above takes its height from the text area, and the first visible
  line stays the first.
- **EDITOR-137** — **The mouse on the horizontal scroll bar** (reported by the operator, 2026-12-24: the bar did nothing when
  it was pressed; decision for the details, after the vertical scroll bar). It works in both places of the bar
  (EDITOR-039), in each pane of a split editor (SPLIT-007) and in a peek view (PEEK-005). Dragging the thumb scrolls the
  view to the side: the thumb stays under the pointer as far as the bar goes, also while the pointer is above or below
  the bar, until the button is released. The end of the bar is where the widest line ends. A press beside the thumb
  scrolls by a page, as many columns as are in view, toward the press and no further than the text goes. Held, it goes on,
  as on the vertical bar (SCROLLBAR-012, operator, 2026-12-30). While the thumb
  is dragged, neither the bar nor the thumb changes its width, and the bar does not go away, whatever EDITOR-136 says
  about the place the view has come to; it follows that again when the button is released. A press on the bar gives the
  editor the keyboard focus, as one on the vertical scroll bar does, and moves no caret.
- **EDITOR-138** — **The arrows of the scroll bars** (the operator pointed out on 2026-12-24 that both bars have them;
  decision for what they do, which no source shows). A press of the left button on an arrow scrolls the view by one line
  up or down, or by 12 px at 100% to the left or right (SCROLLBAR-010). The place to press is the whole width of the bar
  from its end to the track, 17 px long. While the button is held, the view scrolls on after 250 ms, a step every 50 ms
  (both observed 2026-12-30).
  That ends when the button is released, when the view cannot scroll further, when the other pane of a split editor gets
  the focus, and when the document or the peek view is not on the screen any more. While the pointer is off the arrow
  with the button held the view rests, and goes on when the pointer comes back. Downward the last line can go to the top
  (EDITOR-029); to the right the view goes as far as the thumb does (EDITOR-137), and a view that is past that already
  stays. While an arrow of the horizontal bar is held, the bar does not go away. A press gives the editor the keyboard
  focus and moves no caret. The arrows are not dimmed at an end of the text; under the pointer and pressed they look as
  SCROLLBAR-001 says.
- **EDITOR-040** — Mouse wheel scrolls the view vertically; Shift with the wheel scrolls it horizontally (inferred).
  Ctrl+Up and Ctrl+Down scroll the view one line without moving the caret (public documentation).
  How far is the choice of two settings on the options page Text Editor > Advanced (OPTEDITOR-002), which agents may
  change and every open editor follows at once: `editor.vertical-scrolling-sensitivity`, the lines for one step of the
  wheel, 3 by default (documentation), and `editor.horizontal-scrolling-sensitivity`, the characters for one step to
  the side, with Shift or with a wheel that tilts, 10 by default (capture; the documentation gives 1). Both take 1 to
  100 (decision). The numbers hold as long as the operating system has the wheel at its own standard of three; a wheel
  that the user has made faster or slower there is so in Rustide too, in proportion (decision). On a touchpad the text
  goes along with the fingers at the defaults, and farther or less far in proportion to the numbers (decision).

### Bottom bar

- **EDITOR-136** — **When the horizontal scroll bar shows, and how wide its thumb is** (operator, 2026-12-19). The bar
  shows only while the text does not fit: while the widest line is wider than the text area, or the view is scrolled to
  the right. Otherwise its place in the bottom bar is empty, the items around it stay where they are, and a row of its
  own above the bottom bar (EDITOR-039) goes away. The width is that of the widest line of the whole document, not of the
  lines on the screen, so scrolling up and down changes neither the bar nor its thumb. Lines hidden in a collapsed region
  do not count (decision). It follows every edit, also when the widest line gets shorter or is deleted. In a very long
  file the width may be worked out in the background after opening; until then the bar goes by the widest line known so
  far, and typing and scrolling never wait for it (AGENTS.md rule 24; decision).
  Moving the caret does not change the bar either: the caret position beside it (EDITOR-046) always takes the room of the
  longest one possible in the document, its last line with its widest column, and its text stands at the right of that
  room. So the bar's end moves only when the document itself gets longer or wider (decision, 2026-12-19).
- **EDITOR-041** — The editor's bottom bar is 17 px tall (at 90% zoom; question 1) with a gray fill (THEMEDARK-060),
  across the full width of the well. From left to right it holds: the zoom box (EDITOR-042), then the file health
  indicator (EDITOR-045), a 1 px vertical separator, a code cleanup button, the horizontal scroll bar (EDITOR-039),
  the caret position (EDITOR-046), and two boxed items for indentation and line endings (EDITOR-047, EDITOR-048)
  (capture). The capture also shows a third-party glyph right after the zoom box; Rustide omits it. *Revised
  (operator, 2026-12-17; capture, fourth round):* the bottom bar does not scale with the zoom: its height, its items
  and their text keep the same size at every zoom (measured alike at 90% and at 100%: the bar 17 px tall, capitals
  8 px tall; and the zoom box 60 px wide at 212%).
  What the bar tells about the place and the file, its editing context, is the setting `editor.show-editing-context`,
  and one more for each item: `editor.show-caret-position` (EDITOR-046), `editor.show-indentation` (EDITOR-047) and
  `editor.show-line-endings` (EDITOR-048), all on by default (OPTEDITOR-001). An item shows while the context and its own
  setting are on. Two more belong to the context and show only while they have something to tell: how much is selected
  (SELCOUNT-001), left of the caret position, and that typing overwrites (OVERWRITE-030), right of it. The bar itself,
  the zoom box and the horizontal scroll bar always stay whatever these settings say, and the scroll bar gets the room of the items that are gone, also when it is decided whether it fits in the bar (EDITOR-039; decision).
  *Revised (operator, 2026-12-30):* right of all this, at the bar's right end, is the button that splits the editor side by
  side (SPLIT-027). Its width counts when it is decided whether the scroll bar fits in the bar. Which items a bar leaves
  out that is too narrow for them is in SPLIT-037.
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
  *Answered (capture, fourth round):* the list holds seven values, from top to bottom "20 %", "50 %", "70 %",
  "100 %", "150 %", "200 %" and "400 %", and opens upward from the box, as wide as the box (60 px), its bottom border
  directly on the box's top edge. The list has a #2E2E2E fill and a 1 px #424242 border; each value takes a 17 px
  row, its text 8 px from the list's left border, in near-white. While the list is open the box is drawn with a
  darker fill (#1F1F1F) and a lighter border (#707070), and its text is selected (a #006CBF fill under white
  text), ready to be typed over. The box may show a zoom that is not in the list (the capture shows "212 %"); then
  no list value is marked. Choosing a value applies it at once and closes the list (inferred). How the value under
  the pointer is marked was not captured; Rustide marks it as its other drop-down lists do (inferred).
- **EDITOR-043** — Zoom scales the editor's text, line height and left margins together (capture: all of them at 90%;
  inferred as a rule). It does not scale the bottom bar (EDITOR-041). Zoom belongs to each editor view: zooming one
  document does not zoom the others (public documentation: product blog). The zoom of a newly opened document is 100% (inferred).
  *Revised (operator, 2026-12-23):* a newly opened document starts at the level that the user set last, and at 100%
  only until the user has set one (EDITOR-139).
  *Revised (operator, 2026-12-23):* in an editor that is split in two panes the zoom belongs to each pane, not to the
  editor. The zoom box (EDITOR-042), Ctrl with the wheel (EDITOR-044) and the zoom commands (EDITOR-078) then act on
  one pane, and the state (EDITOR-085) has the zoom of each; [split-editor.md](split-editor.md) says which pane and
  how (SPLIT-022 to SPLIT-025).
- **EDITOR-044** — Ctrl + mouse wheel zooms in (wheel away) and out (wheel toward the user) (public documentation;
  directions inferred). Ctrl+Shift+. zooms in and Ctrl+Shift+, zooms out (public documentation). The step between
  levels and the smallest and largest zoom are open (question 3; the zoom box's list is in EDITOR-042). *Revised
  (operator decision 2026-12-17):* the zoom
  ranges from 20% to 400% (operator). Each Ctrl + mouse wheel step changes the zoom by 10 percentage points, up or
  down, and no longer steps through the zoom box's list (operator). The result is kept within 20 to 400: one step up
  from 395% gives 400%, and a step beyond either end does nothing (inferred). A step from a typed value that is not a
  multiple of 10 adds or subtracts 10 (155% becomes 165% or 145%) (inferred). One wheel notch is one step; on a
  touchpad or a wheel that reports smaller movements, movements add up until they make a notch's worth (inferred).
  The zoom box shows the new value at once (inferred).
- **EDITOR-139** — **A document starts at the last zoom** (operator, 2026-12-23 and 2026-12-24). A document that is
  opened starts at the zoom that the user set last, in this run of Rustide or an earlier one, whoever opens it, also
  when the same file was open before at another zoom. Before the user has set one, it starts at 100%. A document that is
  opened while Rustide still reads its settings waits for them, so that the first one after a start is right too
  (decision). Documents that are open keep their zoom when another one is zoomed (EDITOR-043), and a new pane still
  starts at that of the pane it is split from (SPLIT-023).
- **EDITOR-140** — **What counts as set by the user** (operator, 2026-12-24; decision where marked). Every way of
  zooming the editor of a document counts: Ctrl with the wheel (EDITOR-044), a level typed into the zoom box or chosen
  from its list (EDITOR-042), and the zoom commands (EDITOR-078). What counts is the level that this gives, also when
  it is the one that the editor had already (decision). In a split editor it is the level of the pane that is zoomed,
  whether that pane has the focus or not (SPLIT-022); going to the other pane and removing the split set nothing. Not
  counted are a level that is refused, the zoom of an agent, which changes the editor and nothing else, and the zoom of
  an editor inside another one (PEEK-005), which zooms by itself and starts at 100% as before (decision).
- **EDITOR-141** — **Where the last zoom is kept** (operator, 2026-12-23; decision for the name). It is the setting
  `editor.last-zoom`, one for all solutions, a whole number of percent from 20 to 400. It is on no page of the options
  window: it changes where the user zooms, and only there, so agents can read it (OPTIONS-083) and not set it. The
  file is written in the background, once for steps that follow each other quickly, such as those of the wheel, and at
  the latest when Rustide exits. A value in the file that is no such number counts as 100%.
- **EDITOR-045** — The file health indicator shows a green round check glyph and "No issues found" when the file has
  no errors or warnings (capture; public documentation: options page, "Show file health indicator"). It needs
  diagnostics from language services; until then Rustide shows it only when it can tell the truth (AGENTS.md rule 30),
  so the basic editor leaves it out (inferred). It is stage 4 of [diagnostics.md](diagnostics.md). The code cleanup button next to it is out of scope.
- **EDITOR-046** — The caret position reads "Ln: " and the 1-based line number, then "Ch: " and the 1-based character
  position within the line (capture: with the caret after the 17th character of line 26 it reads "Ln: 26" and
  "Ch: 18"). It updates as the caret moves (inferred).
- **EDITOR-047** — A boxed item shows how the file is indented: "SPC" for spaces (capture); "TAB" for tabs (inferred).
  The box has a 1 px border slightly lighter than the bar (THEMEDARK-060).
- **EDITOR-048** — A boxed item at the bar's right end shows the file's line endings: "LF" (capture); "CRLF" and "CR"
  for the other kinds (inferred). Public documentation lists, for Visual Studio 2022, the bar's possible items as
  Line/Col, Selections, Insert/Overwrite, Tab/Space and Line endings, which the user can turn off (options page, "Show
  editing context in the editor"). What clicking the indentation and line ending items does is open (question 11).
  *Answered (capture, fourth round):* clicking either item opens a small menu: EDITOR-118 and EDITOR-119.
- **EDITOR-142** — **Box and several carets** (observed 2026-12-25, question 39). While the selection is a rectangle, also one that is no
  character wide, the bar shows "BOX" between the caret position (EDITOR-046) and the indentation item (EDITOR-047), and with several
  carets that are no rectangle "MULTI", as plain text without a border. The other items move to the left for it. The caret position is
  that of the main caret. An agent reads which of the two it is in the state of the editor.
- **EDITOR-118** — **Indentation menu**: clicking the indentation item ("SPC" or "TAB", EDITOR-047) opens a menu with
  two items, "Spaces" and "Tabs", with a check mark before the one the document uses (capture, fourth round: "Spaces"
  checked while the item reads "SPC"). Choosing the other item makes the document indent with it from then on: Tab
  and Enter insert that kind of indentation (EDITOR-066, EDITOR-067), and the bottom bar item changes to "SPC" or
  "TAB" (inferred). Whether choosing it also converts the indentation already in the file is open (question 33); until
  it is answered, Rustide changes no text and the document is not marked changed (inferred). The choice belongs to
  the open document and is not saved as a setting (inferred). Choosing the checked item, pressing Esc or clicking
  elsewhere closes the menu and changes nothing (inferred).
- **EDITOR-119** — **Line ending menu**: clicking the line ending item ("CRLF", "LF" or "CR", EDITOR-048) opens a menu
  with three items, "CRLF", "LF" and "CR", in that order, with a check mark before the kind the document uses
  (capture, fourth round: "LF" checked while the item reads "LF"). Choosing another kind makes Enter insert that
  kind from then on, and the item shows it (inferred). Whether it also converts the line endings already in the file
  is open (question 33); until it is answered, Rustide changes no text (inferred). Esc or a click elsewhere closes
  the menu (inferred).
- **EDITOR-120** — **How the two menus look** (capture, fourth round): each menu opens upward, above the bottom bar,
  its bottom border 6 px above the bar's top (with its shadow between), its right edge 5 px left of the clicked
  item's right edge. The menu has a #2E2E2E fill, a 1 px #424242 border, 2 px of
  padding inside the border, and a soft dark shadow about 5 px wide along its right and bottom edges. Each item is
  22 px tall; the label starts about 35 px from the menu's left border, in near-white (#FAFAFA); the check mark (a
  light gray tick, #D6D6D6) sits about 12 px from the left border. The item under the pointer has a #3D3D3D fill and
  a 1 px #707070 border across the menu's width; a checked item under the pointer also shows an 18 × 18 px square of
  #333333 behind its check mark. The indentation menu is 130 px wide, the line ending menu 121 px (each about as
  wide as its longest label needs plus the check column and padding, inferred). The items are commands with their
  own ids, like every menu item (AGENTS.md rule 22).

### Keyboard: moving the caret

All keys below are the documented defaults of the General profile (public documentation), unless marked inferred.

- **EDITOR-049** — Left and Right move the caret one character; Up and Down move it one line, keeping its horizontal
  position as well as the line allows (keeping the position is inferred).
- **EDITOR-050** — Home moves the caret to the start of the line and End to its end. Home first goes to the line's
  first non-blank character, and a second Home goes to column 1 (inferred; question 12). *Confirmed (operator,
  2026-12-17):* with the caret in the middle of an indented line, the first Home moves it to the line's first
  non-blank character and the second Home to the line's very start, the left edge. A third Home goes back to the
  first non-blank character, and Home with the caret at the line's start also goes there (inferred). On a line
  holding only blanks, Home goes to the line's start (inferred).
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
  A press on selected text takes the text along instead (TEXTDRAG-001).
- **EDITOR-060** — Double-clicking a word selects the whole word (public documentation: the "Select subword on double
  click" option, off unless chosen, makes it select part of a word instead). That option is the setting
  `editor.select-subword-on-double-click`, off by default (OPTEDITOR-001). With it the double click selects the part of
  the name that the character under the pointer is in: a name has the parts that the completion list knows
  (COMPLETION-040), so `ReadXMLFile_name2` has `Read`, `XML`, `File` and `name2`. What stands between two parts, such as
  `_`, belongs to neither and is selected by itself. Spaces and punctuation are selected as without the setting (decision).
- **EDITOR-061** — Shift+click extends the selection from its anchor to the clicked point (inferred).
- **EDITOR-062** — Clicking in the selection margin selects the line; dragging there selects lines (EDITOR-009).
- **EDITOR-063** — Shift+Alt with arrows, and Alt with a drag, make a column selection: one selection on each line
  of a rectangle of lines and columns. *Revised:* this is now in scope; EDITOR-103 and EDITOR-104 say how it works.
  *Revised (third round):* the rectangle keeps its columns on every line, also on lines too short to reach them
  (EDITOR-116); the operator's feedback also names Ctrl+Shift+drag for it (EDITOR-104). *Revised (operator,
  2026-12-17):* only Alt+drag and Shift+Alt+drag make the rectangle with the mouse; Ctrl+Shift+drag does not
  (EDITOR-104).

### Keyboard: editing

- **EDITOR-064** — Typing a character inserts it at the caret; with a non-empty selection, the typed character replaces
  the selection (replacement inferred).
- **EDITOR-065** — Backspace deletes the character before the caret, Delete the character after it; with a non-empty
  selection, either deletes the selection (inferred). *Revised (observed 2026-12-29, question 40):* Ctrl+Backspace
  deletes the spaces and tabs before the caret, if any, and the word or run of signs before them, back to where that
  begins. Where only the indentation is before the caret it deletes that, and the line break before it stays. With the
  caret at the start of a line it deletes the line break and does the same at the end of the line before, so that line
  loses its last word; when it is empty, only the line break goes. *Revised (observed 2026-12-23, question 38):* Ctrl+Delete deletes up to where the next word or sign begins:
  the rest of the word or run of signs after the caret, if any, and the spaces and tabs after it. The line break after
  them stays. A bracket beside a word is a run of signs of its own (observed 2026-12-29). With the caret at the end of a line it deletes the line break and the next line's indentation; when that
  line is empty or blank, its own line break stays (inferred). All text fields do the same (TEXTFIELD-001).
  *Revised (observed 2026-12-30, question 40):* **in code each bracket and sign of the language goes by itself**, with
  both keys: Ctrl+Backspace makes `Run(` of `Run()`, and `Run()` of `Run();`. An operator of several signs, such as `++`
  or `+=`, goes as one. In plain text and in comments a run of signs goes as a whole, as above.
  - **What is code** (decision) the colors say that the editor gives at once, without the language host (SYNTAX-002):
    what they call punctuation or an operator is a sign of the language. All other signs, such as those in a string, are
    a run, which ends where a sign of the language begins. So are signs that have no color yet. In every language that
    is colored it is the same.
  - The spaces after signs go with the last one of them (decision). Text fields and the Immediate window have no such
    colors, so there it stays as in plain text.
- **EDITOR-066** — Enter breaks the line at the caret. The new line is indented like the line above (public
  documentation: "Block" indenting matches the previous line; "Smart" indenting by language comes with language
  support). *Revised (operator, 2026-12-18):* the new line gets no white space; its caret stands at the indentation
  the line needs (EDITOR-129, EDITOR-130), and the indentation is filled in when the user types (EDITOR-131). When
  text follows the caret, that text moves to the new line without the white space that preceded it, after real
  indentation up to the column the new line needs, written in the file's kind of indentation, and the caret goes
  before that text (inferred; Enter in the middle of a statement keeps the rest of it aligned with the block). When
  only white space follows the caret, that white space is removed from the broken line and the new line is empty
  (inferred).
- **EDITOR-067** — Tab inserts indentation at the caret: spaces up to the next indent stop when the file indents with
  spaces, otherwise a tab (public documentation: insert spaces or keep tabs; default sizes 4). With a selection over
  several lines, Tab indents every selected line by one level (inferred).
- **EDITOR-143** — **Adaptive formatting**: which kind of indentation a file gets is what most of its first indented
  lines have when it is opened, as long as the setting `editor.adaptive-formatting` is on, which is the default
  (capture; documentation). While it is off, the options for tabs count instead (documentation); as long as Rustide has
  no pages for them, that is spaces, four for each level, for every file (decision). A file in which no line is indented
  gets the same. Open documents follow a change of the setting at once, with their peek views and comparisons; no text
  changes (decision). Only the kind of indentation is taken from the file, not its width (decision). What the
  conventions of a project say goes before both (CONVENTION-030). Agents may change the setting. The options page is Text Editor > Advanced (OPTEDITOR-002).
- **EDITOR-068** — Shift+Tab removes one level of indentation from the caret's line, or from every selected line
  (public documentation for the key; the multi-line behavior is inferred).
- **EDITOR-069** — Ctrl+Z undoes the last edit; Alt+Backspace does the same. Ctrl+Y redoes; Ctrl+Shift+Z and
  Shift+Alt+Backspace do the same. Undo restores the selection the edit started from (inferred). *Revised (observed
  2026-12-30, question 13):* a run of typing is **one step**, however many words, spaces and signs it has and however
  long the pauses in it are. It ends when something else than typing comes in between:
  - Enter, which is a step of its own.
  - Backspace, of which **each** is a step of its own, also several in a row. Delete is the same (inferred).
  - A caret that is moved, also when it comes back to its place.
  - A word that the completion list puts in, which is a step of its own. The character that commits it begins the next
    run. That is why one Ctrl+Z sometimes takes back one word and sometimes several.
  - Every other command that changes the text, and saving (decision). An opening character that gets its closer is a
    step of its own too (EDITOR-128).

  What is typed after any of these begins a new step.
- **EDITOR-070** — Ctrl+X cuts and Ctrl+C copies the selection to the clipboard; Shift+Delete and Ctrl+Insert do the
  same. Ctrl+V pastes at the caret, replacing any selection; Shift+Insert does the same.
- **EDITOR-071** — With nothing selected, Ctrl+X cuts and Ctrl+C copies the caret's whole line, including its line
  ending (public documentation: option "Cut or Copy the current line without selection", on by default (inferred)).
  Pasting such a line inserts it as a whole line above the caret's line (inferred; question 14). *Confirmed (operator,
  2026-12-17):* with the caret in the middle of another line, Ctrl+V puts the copied line above the caret's line,
  whole, without splitting the caret's line. The caret stays at the same place in its own line, which moves down by
  one (inferred). The option is the setting `editor.cut-or-copy-line-without-selection` (OPTEDITOR-001). While it is
  off, both commands refuse with a message when nothing is selected, and leave the text and the clipboard as they are;
  Ctrl+L (EDITOR-072) is about the line and takes it still (decision).
- **EDITOR-145** — **Copying with colors**: what Copy, Cut and Line Cut put on the clipboard is always the plain text,
  and Rustide pastes only that. With the setting `editor.copy-rich-text` on, the default (capture), the same text is
  there for other programs as HTML too, in the font and the colors that it has in the editor (documentation; HTML is a
  decision). A text of more characters than `editor.rich-text-maximum-length` says, 10240 by default (capture) and from
  1 to 1000000 (decision), is copied without colors. The HTML is made in the background, so that copying never waits
  for it; when another text is on the clipboard by then, nothing is added (decision). Underlines, marks and the faded
  look of unnecessary code are left out, and text that is selected across both sides of a comparison in one column is
  copied plain (decision). Agents may change both settings. The options page is Text Editor > Advanced (OPTEDITOR-002).
  It works on Windows. On Linux the program that offers a text must offer its HTML with it, which the user interface
  library cannot, with Wayland as with X11; for macOS it is not built. Both rows are marked as not implemented there.
- **EDITOR-072** — Ctrl+L cuts the caret's line, and Ctrl+Shift+L deletes it.

### Automatic closing of brackets and quotes

The operator chose this behavior on 2026-12-18 (the opening bracket inserts its closer, the closer steps over it,
Backspace deletes the pair, Enter opens a block). Which characters pair is the language's choice; for C# it is
`(` `)`, `[` `]`, `{` `}`, `"` `"` and `'` `'` (operator). Each requirement below holds at every caret when there are
several (inferred), and through automation as well as from the keyboard, since typing is the same command
(EDITOR-085).

- **EDITOR-124** — **Pair insertion**: typing an opening character of a pair with an empty selection inserts the
  opening character and its closer, and puts the caret between them (operator). The closer is inserted only when the
  character after the caret is white space, the end of the line, or a closing character (`)`, `]`, `}`, `;`, `,`);
  before any other character only the opening character is inserted, so typing `(` in front of a word does not add
  `)` (inferred). No pair is inserted inside a comment, inside a string or character literal (a quote typed there is a
  plain character), or in inactive preprocessor code (inferred); a quote typed right after a letter or digit, as in
  `don't` outside code, is not paired (inferred). The caret counts as inside a comment, string, character literal or
  inactive code when both the character before it and the character after it belong to it, or when the character
  before it belongs to a comment or inactive code and the line ends at the caret; right after a string's closing
  quote it is outside (inferred). Until the language's syntax pass has classified the text, the caret counts as
  outside (inferred). *Revised (operator, 2026-12-18, answering question 35):* with a non-empty selection, typing an
  opening character puts the pair around the selected text instead of replacing it: the opening character before the
  selection, its closer after it, wherever the selection starts and ends and whatever follows it. The wrapped text
  stays selected, now between the two characters (inferred). Inside a comment, string, character literal or inactive
  code nothing is paired, and the typed character replaces the selection as EDITOR-064 says (inferred). With several
  selections, each is wrapped (inferred). The setting `editor.surround-selections`, on by default, says whether a
  selection is wrapped; while it is off, the typed character replaces the selection everywhere, without a closer, and
  pairs are inserted at an empty selection as before (OPTEDITOR-001; decision).
- **EDITOR-125** — **Stepping over the closer**: while the caret is between an opening character and the closer that
  EDITOR-124 inserted, typing that closer moves the caret past it instead of inserting another (operator). The pair is
  remembered from its insertion until the caret leaves the text between the two characters (by a click, a movement or
  an edit outside it); typing inside the pair, including a line break, keeps it remembered (inferred). A closer the
  user typed, or one already in the file, is never stepped over: typing `)` before such a `)` inserts a `)` (inferred).
  Nested pairs each step over their own closer, innermost first (inferred).
- **EDITOR-126** — **Deleting the pair**: Backspace with the caret right after an opening character and right before
  the closer EDITOR-124 inserted for it, the two characters next to each other, deletes both characters (operator);
  this holds also after text typed between them was deleted again (inferred). In any other
  position Backspace deletes one character as EDITOR-065 says (inferred).
- **EDITOR-127** — **Enter between braces**: Enter with the caret between `{` and `}` (nothing but spaces and tabs
  between them on the line, whether or not EDITOR-124 inserted the `}`) breaks the line twice: blanks between the caret
  and the braces, such as those that formatting puts there, do not count and go away (decision, 2026-12-25), the `}`
  moves to a line of its own,
  indented like the line holding the `{`, and the caret goes to the empty line between them, at the indentation that
  line needs (EDITOR-129, EDITOR-130) (operator). It applies only in a language whose pairs include `{` `}`; elsewhere
  Enter between braces is a plain Enter (inferred). *Revised (operator, 2026-12-18):* in a language whose style puts an
  opening brace on a line of its own, which C# does (operator: "in C# it is more popular to have the opening and
  closing braces in the same column"), a `{` that follows other text on its line also moves to a line of its own,
  indented like the line it was on, and the white space before it is removed from that line. So typing
  `if (true) {` and Enter, in a method body at column 8, leaves `if (true)` at column 8, `{` at column 8 on the next
  line, an empty line with the caret at column 12, and `}` at column 8. A `{` that already starts its line (after
  white space) stays where it is. The undo steps are EDITOR-128's.
- **EDITOR-128** — **Undo**: *Revised (operator, 2026-12-18, answering question 36):* the closer EDITOR-124 inserts is
  an undo step of its own, after the opening character's: the first Ctrl+Z after typing `(` and getting `()` removes
  only the `)`, the second removes the `(`. The paired opening character is itself a step of its own, so it never
  joins the typing before it (EDITOR-069). Enter between braces (EDITOR-127) is two undo steps: the first Ctrl+Z puts
  the `{` back at the end of the line it was typed on, with the `}` on the next line, directly underneath, indented
  like the `{` line and with no empty line between them; the second Ctrl+Z puts the `}` back right after the `{`
  (operator). So typing `if (true) {` and Enter takes four Ctrl+Z to return to `if (true) `: the brace layout, the line
  break, the `}`, then the `{` (operator). The steps are the same in a language without the own-line style, except
  that its first step has no `{` to move back (inferred). Redo replays the same steps in order (inferred). Wrapping a
  selection (EDITOR-124) is one undo step (inferred). Stepping over a closer changes no text and adds nothing to undo
  (inferred). With several carets, each undo step takes back that step at every caret, so the first Ctrl+Z removes
  every inserted closer (inferred). After each undo step the caret stands where it stood when that step was made, as
  EDITOR-069 says (inferred). In the own-line style, Enter between braces when the `{` already starts its line is still
  two undo steps: the line break, then the empty line between the braces (inferred). The two characters a wrapped
  selection gets are not an inserted pair: EDITOR-125 and EDITOR-126 do not apply to them (inferred). A selection made
  backwards keeps its direction after wrapping (inferred).

### Indentation of empty lines

The operator chose on 2026-12-18 that a caret on an empty line inside code stands at the indentation the code needs
there, wherever it got there from: a click, Up and Down, or Enter. No white space is inserted until the user types.

- **EDITOR-129** — **The indentation a line needs** is the language's to decide (inferred). For C#: a line inside a
  braced block (a type, a namespace block, a member's body, an accessor, a statement block, an initializer or a
  `switch` body) is indented one level deeper than the line holding the innermost such block's `{`; a line inside a
  `switch` section is one level deeper than its `case` or `default` label; a line holding a `}` is indented like the
  line holding its `{`; a line outside every block is at the left edge (column 0) (inferred from public documentation
  of "Smart" indenting and the product's default C# formatting, which indents block contents and case contents). A
  level is the file's indent size (EDITOR-030). "One level deeper than a line" means that line's own indentation in
  the file, in display columns (tabs counted at the tab size), plus one level, however that line was indented
  (inferred). Braces inside comments, strings and character literals do not count (inferred). A `case` or `default`
  label's own line follows the brace rule (one level deeper than the line holding the `switch` body's `{`), and when a
  braced block sits inside a `switch` section, the innermost construct decides: a line inside that block follows the
  brace rule from the block's `{` line (inferred). In a file no language serves, a line needs the indentation of the
  nearest line above it that holds any text (inferred: "Block" indenting, EDITOR-066).
- **EDITOR-130** — **Where the caret goes on an empty line**: on a line that is empty or holds only white space
  shorter than the indentation it needs, a single caret stands at that indentation, in the empty space past the
  line's end, drawn there like a caret past a line's end (EDITOR-116), with nothing changed in the text (operator).
  This happens when the caret is placed there by a click anywhere on the line, when Up or Down moves it onto the line,
  and when Enter makes the line (operator). Up and Down keep the caret's remembered horizontal position (EDITOR-049)
  for the next non-empty line: moving down through an empty line from column 30 puts the caret back at column 30 on
  the next line that is long enough (inferred). Placing the caret there does not mark the document changed and adds
  nothing to undo (inferred, as for EDITOR-116). With several carets, Enter does this at each caret (inferred).
- **EDITOR-131** — **Typing at that indentation**: typing or pasting at such a caret first fills the line up to the
  caret with the file's kind of indentation (spaces, or tabs and then spaces, as EDITOR-067 says), then inserts the
  text; the filling and the typed text are one undo step (inferred). When the line already holds some white space,
  that white space is replaced by the filling, so the line's whole indentation is in the file's kind (inferred). This
  differs from EDITOR-116, whose padding is always spaces. Moving the caret away from the line without typing leaves the line as it was (inferred).
- **EDITOR-132** — **Keys at that indentation**: Home and End keep the caret where it is on such a line, since the
  indentation is the line's first non-blank position and its end (inferred). Left moves the caret to the end of the
  previous line; Right moves it to the start of the next line (inferred, as on any line's end). Backspace drops the
  indentation and puts the caret at the line's real end, changing nothing; a second Backspace deletes the line break
  as usual (confirmed by the operator, 2026-12-18: Backspace on an indented empty line moves the caret to the start of
  the line). Delete joins the next line onto this one, as at any line's end, and the caret
  stays at the line's real end, before the joined text (inferred). Enter
  (EDITOR-066) breaks the line and puts the caret on the new line at the indentation it needs (operator). The caret
  position in the bottom bar (EDITOR-046) shows the column the caret stands in (inferred, as EDITOR-116 says).
  Through automation each caret reports how many columns past its line's end it stands (EDITOR-116).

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
  window's status bar says so (inferred; AGENTS.md rule 30). The view does not scroll to show an added selection that
  is off screen: it stays where it is (operator, 2026-12-17).
- **EDITOR-098** — **Skip Next Matching Caret** (Ctrl+Shift+Alt+.): moves the most recently added selection to the
  next occurrence, so an unwanted match can be skipped (public documentation: product blog, 2018; label inferred from
  the behavior).
- **EDITOR-099** — **Insert Carets at All Matching** (Shift+Alt+;): adds a selection at every occurrence in the
  document of the selected text (public documentation: keyboard shortcuts page; the product blog of 2018 gives
  Ctrl+Shift+Alt+, for the same action, question 21). With an empty selection it first takes the word at the caret
  (inferred). *Answered (operator, 2026-12-17):* only Shift+Alt+; does this, and it is the only key the product's
  keyboard options list for the command; Ctrl+Shift+Alt+, is not bound to it, and Rustide does not bind it either.
- **EDITOR-100** — With several carets, every editing action applies at each caret at once, as one undo step: typing,
  Backspace, Delete, Enter, Tab, the word deletions, and each caret movement of EDITOR-049 to EDITOR-053 with or
  without Shift (public documentation: "make the same edit in two or more places at the same time"; Ctrl+Shift+arrow
  expands every selection). Carets whose selections come to touch or overlap merge into one (inferred).
- **EDITOR-101** — Copy and cut with several selections put the selections' texts on the clipboard one per line, in
  document order (inferred). Pasting text with as many lines as there are carets puts one line at each caret, in
  order; any other paste inserts the whole clipboard at every caret (public documentation).
- **EDITOR-102** — Esc removes every caret but the primary one (the first caret, or the last one added: question 22),
  and a second Esc clears its selection (EDITOR-058) (public documentation for Esc as "Selection cancel"; which caret
  stays is inferred). *Answered (operator, 2026-12-17):* after carets were added with Ctrl+Alt+click or
  Shift+Alt+., the caret that stays is the first one, the caret that was there before any was added. Which caret
  stays after column carets (EDITOR-103, EDITOR-104) is not known: it may be the caret the rectangle grew from, or
  the one drawn in red in the captures, where the movement ended (question 34). Until it is answered, Rustide keeps
  the caret the rectangle grew from (the press point's line for a drag), so the rule is the same for every way of
  adding carets (inferred).
- **EDITOR-103** — **Column carets from the keyboard**: Shift+Alt+Up and Shift+Alt+Down extend the selection to a
  rectangle and give it one caret per line, in the caret's column (public documentation: in Visual Studio 2022 these
  keys and Shift+Alt+drag "select with multiple carets"; an option switches them back to box selection, which Rustide
  gets as a setting, see ../options/settings-index.md, question 23). Shift+Alt+Left and Shift+Alt+Right widen or narrow the rectangle by one character,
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
  carets are drawn: EDITOR-117. *Answered (operator, 2026-12-17):* in the operator's installation the option "Use box
  selection" is off, and Shift+Alt+arrows make what the operator calls a box selection. This agrees with this
  requirement and does not contradict it. The third round's captures, made in the same installation and so with the
  option off (inferred), show both sides at once: the mouse rectangle is one solid box-shaped fill with a caret on
  every line (EDITOR-104), and the Shift+Alt+arrow carets are four separately drawn carets in one column, the bottom
  one in another color (EDITOR-117). So "box selection" in the operator's answer names the rectangle's look, and
  "select with multiple carets" in the public documentation names how it is edited; both describe the behavior this
  requirement gives, which is the one Rustide implements. What the product does with the option on was not observed;
  EDITOR-144 follows the public documentation.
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
  selection"; Ctrl+Shift+drag is not in the public documentation, question 27). *Revised (operator, 2026-12-17):*
  only Alt+drag and Shift+Alt+drag make this rectangle. Ctrl+Shift+drag makes no rectangle; the earlier feedback
  meant Shift+Alt+drag. Rustide gives Ctrl+Shift+drag no column behavior.
- **EDITOR-144** — **Box selection**: with the setting `editor.box-selection` on (options page Text Editor > Advanced,
  OPTEDITOR-002; off by default, capture), the keys of EDITOR-103 and the mouse of EDITOR-104 select one box instead of
  adding carets (documentation). It looks the same, and typing goes on every line of it as before (decision). What
  differs:
  - An arrow key leaves the box and goes on with a single caret (documentation): the primary one, and every other
    movement of the caret does the same (decision).
  - It is copied and pasted as one block (documentation). Copying keeps a line for each row, also for one behind the end
    of its line. Pasted at one caret, each row goes on a line of its own, from the caret down and in its column: lines
    that end before that are filled up with spaces, lines that the text lacks are added, and a row that is shorter than
    the others is filled up where text follows it. Pasted over a box, it takes its place. The caret is behind the last
    row then, and all of it is one step to undo (decision). At several carets that are no box it is pasted as EDITOR-101
    says (decision).
  - What was copied as a box is pasted as one, whatever the setting says by then (decision). Other programs get its lines.
  A rectangle that is selected follows a change of the setting at once (decision). Agents may change the setting.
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
  (inferred). Outside column carets the caret never stands past a line's end, except at the indentation of an empty
  line (EDITOR-130): a single caret clicked past the end of a line with text goes to the end (EDITOR-059), and the
  product's option to allow that everywhere is out of scope. The caret position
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
  Rustide draws every caret in the caret color of EDITOR-031, all blinking together (EDITOR-093). *Note (fourth
  round):* the answer to question 22 says that Esc keeps the first caret, while the red caret here is on the line
  where the movement ended, not on the first caret's line; so the red caret may not be the one Esc keeps. Which
  caret counts as primary for column carets (the bright line number, the caret position of EDITOR-046 and Esc) is
  open (question 34); until then Rustide treats the caret the rectangle grew from as primary (EDITOR-102).

### Line and selection commands

- **EDITOR-105** — **Move Selected Lines Up** (Alt+Up) and **Move Selected Lines Down** (Alt+Down) move the caret's
  line, or every line the selection touches, one line up or down, past the neighboring line; the caret and selection
  move with the text (public documentation for the keys and labels; behavior inferred). At the first or last line
  nothing moves. A collapsed region next to the moved lines is passed as one line (inferred). With several carets,
  each caret's lines move (inferred).
- **EDITOR-106** — **Duplicate** (Ctrl+E, V) inserts a copy of the caret's line below it when nothing is selected, or a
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
  change is open (question 24). *Answered (operator, 2026-12-17):* with nothing selected, Ctrl+U makes the character
  right after the caret lowercase and moves the caret one character to the right, past it; Ctrl+Shift+U does the
  same, making it uppercase. Pressed again and again, they change one character after another. A character with no
  case (a digit, a space, punctuation) is passed over the same way, unchanged (inferred). At the end of a line
  nothing changes and the caret stays (inferred). With several carets, each caret does this (inferred).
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
  these keys until the operator says what "Ctrl+Alt+Arrows" should do (question 25). *Answered (operator,
  2026-12-17; capture, fourth round):* in the operator's installation, Ctrl+Alt+Up and Ctrl+Alt+Down, pressed in the
  editor, move the keyboard focus out of the text into the navigation bar (DOCWELL-020), onto its first box, the
  project box. The capture shows that box focused: its fill a lighter gray (#3D3D3D), a dotted 1 px focus rectangle
  (#9B9B9B dots) just inside its edges around the glyph and the name, and its tooltip open below it, on a light
  background (#F1F2F7), naming the box and Ctrl+F2 as its shortcut, with one sentence of help under it. The answer
  asks for the same in Rustide: Ctrl+Alt+Up and Ctrl+Alt+Down, while the editor has focus, run the same command as
  Ctrl+F2 (move focus to the navigation bar's project box). The navigation bar is built now (DOCWELL-042 to
  DOCWELL-047); when it is hidden or the language offers none, the command reports that the bar is not available
  (AGENTS.md rule 30). *Contradiction:* this differs from EDITOR-084 and DOCWELL-016, where Ctrl+Alt+Down opens the list of open
  documents (public documentation). The capture does not show which of the two keys was pressed or whether the list
  opened as well; question 32 asks. Until it is answered, inside the editor Ctrl+Alt+Down follows this answer, and
  everywhere else it still opens the list (inferred).

### Outlining commands

These are in the **Edit > Outlining** menu (public documentation).

- **EDITOR-073** — **Toggle Outlining Expansion** (Ctrl+M, Ctrl+M) collapses or expands the innermost region at the
  caret.
- **EDITOR-074** — **Toggle All Outlining** (Ctrl+M, Ctrl+L) sets all regions to the same state: if some are
  collapsed, all are expanded; otherwise all are collapsed (public documentation describes the mixed case; the
  all-expanded case is inferred).
- **EDITOR-075** — **Collapse to Definitions** (Ctrl+M, Ctrl+O) collapses the members of all types. It leaves `#region`
  blocks as they are, unless "Collapse #regions when collapsing to definitions" is on, which it is not by default
  (decision, 2026-12-30). Until the command exists, the setting is on its page in the not-implemented red
  (OPTIONS-033), because nothing could follow it.
- **EDITOR-076** — **Stop Outlining** (Ctrl+M, Ctrl+P) removes all regions from the document: every region expands and
  the expander glyphs disappear. **Start Automatic Outlining** in the same menu turns them back on.
- **EDITOR-077** — A chord such as Ctrl+M, Ctrl+M is two key presses in a row; after the first, the editor waits for
  the second (how the waiting state is shown is open, question 15). *Partly answered (operator, 2026-12-17):* after
  the first key of a chord, the main window's status bar shows a sign that the second key is awaited. Its text and
  look were not captured and are open (question 15). Until then Rustide shows, in its own words, the first key
  pressed and that it waits for the next one, at the status bar's left (inferred), and clears it when the chord ends,
  whether it completed, was cancelled with Esc, or the second key matched nothing (inferred).

### Zoom commands

- **EDITOR-078** — **Zoom In** (Ctrl+Shift+.) and **Zoom Out** (Ctrl+Shift+,) change the active editor's zoom by one
  step, as Ctrl + mouse wheel does (EDITOR-044). The zoom box shows the new value at once (inferred).

### Document commands

- **EDITOR-079** — **File > Open > File...** (Ctrl+O) opens the operating system's file dialog; choosing a file opens it
  in a new editor tab and activates it, or activates its tab if it is already open (activation of an open file is
  inferred).
- **EDITOR-080** — **Save** (Ctrl+S) saves the active document; its tab loses the "*" marker (DOCWELL-009).
  **Save All** (Ctrl+Shift+S) saves every changed document. *Revised (2026-12-18):* Ctrl+S is the command Save
  Selected Items. While Solution Explorer has the focus it saves the items selected there instead of the active
  document. [../shell/file-commands.md](../shell/file-commands.md) (FILECMD-020 to FILECMD-037) says what both commands
  save and when they are enabled.
- **EDITOR-081** — **Close** (Ctrl+F4) closes the active document. (Ctrl+W does the same in the General profile, but
  not in the Visual C# profile, public documentation; Rustide binds Ctrl+F4 (inferred) and the operator decides about
  Ctrl+W.) Closing a document with unsaved changes asks whether to save (inferred; the prompt is open, question 16).
  *Answered (capture, fourth round):* the prompt is EDITOR-121.
- **EDITOR-121** — **Save prompt**: closing a document with unsaved changes opens a modal dialog (capture, fourth
  round). From top to bottom: a title bar holding the application's name (Rustide shows "Rustide") and a close button
  at its right; a one-line question asking whether to save the changes to the items listed below (Rustide words it
  itself, AGENTS.md rule 15, for example "Do you want to save the changes to these items?"); a list box with one row
  per changed document, its file name followed by "*"; and, at the bottom right, three buttons, "Save", "Don't Save"
  and "Cancel". "Save" is the default button, drawn with a light border (capture), so Enter saves (inferred). Save
  saves the listed documents and then closes; Don't Save closes without saving; Cancel, Esc and the title bar's close
  button close the dialog and leave the document open, changed (inferred). A document that has never been saved
  asks for a file name first when Save is chosen (inferred). When several changed documents are closed at once (for
  example by closing the main window), the list shows them all (inferred from the list box). Sizes (capture): the
  dialog is 336 px wide and 292 px tall with a 30 px title bar (drawn light, #FFFFFF, by the operating system in the
  capture); the body is #242424; the question's text starts 21 px from the dialog's left edge and its capitals' tops
  are 24 px below the title bar; the list box (1 px #424242 border, the same fill) is 294 px wide and 157 px tall,
  6 px under the question, its rows' text 7 px from its left border; the buttons are 80 × 24 px with 10 px between them, the right
  one ending at the list box's right edge, 20 px above the dialog's bottom; "Save" has a #333333 fill and a 1 px
  #999999 border, the other two a #3D3D3D fill and no visible border. Text is near-white (#FAFAFA). *Revised
  (2026-12-18):* it is one of the questions of [../shell/question-dialog.md](../shell/question-dialog.md), which says
  how all of them look, take keys and are answered by agents (QUESTION-001). The title bar follows the theme and is not
  white (operator; QUESTION-016).
- **EDITOR-082** — Ctrl+Tab and Ctrl+Shift+Tab switch to the next and previous document in the order they were last
  used, with a navigator list while Ctrl is held (public documentation names these "nav" commands; the list's look is
  open, question 17). Ctrl+F6 and Ctrl+Shift+F6 switch to the next and previous document window directly.
  *Answered (capture, fourth round):* the navigator is EDITOR-122.
- **EDITOR-122** — **Navigator**: while Ctrl is held after Ctrl+Tab or Ctrl+Shift+Tab, a window shows the open tool
  windows and documents (capture, fourth round). Its parts, from top to bottom:
  - a header for the selected item: its 16 px glyph and its name in bold, larger UI text, and under them a short
    description of its kind (for a document, the kind of file, such as a C# file; Rustide words it itself);
  - two columns, each under a bold heading: "Active Tool Windows" on the left, listing the open tool windows, each
    with its glyph, and "Active Files" on the right, listing the open documents, each with its file type glyph and
    file name, the most recently used first, so the document being left is the first row and the one Ctrl+Tab moves
    to is the second (capture: the second row selected after one Ctrl+Tab; the order is from the public
    documentation's "in the order they were last used"). Names too long for their column end with "..." (capture);
  - a footer with the selected item's full path, shortened in the middle with "..." when it is too long (capture:
    the drive, then "...", then the last folders and the file name).

  The selected row has a violet fill (#7160E8) across its column, 20 px tall, with its text in white; other rows are
  near-white on the window's fill. Each further Tab moves the selection one row down, and Shift+Tab one row up,
  through the files column (inferred); the arrow keys move it within and between the columns, and a click selects a
  row (inferred). Releasing Ctrl activates the selected item and closes the window; Esc closes it and keeps the
  current document (inferred). Sizes (capture): the window is 389 px wide and 353 px tall with this content,
  #1F1F1F fill, a 1 px #3D3D3D border and a soft shadow about 5 px wide along its right and bottom edges; content
  starts 15 px from the left border; the header's name is 12 px below the top border; the column headings are about
  65 px from the top; rows are 21 px apart; in the left column the glyphs start 16 px and the names 37 px from the
  left border; the right column's glyphs start 199 px and its names 222 px from the left border; the selected row
  spans 198 px to 376 px from the left border; the path's text is 327 px from the top. Where the window appears on
  screen was not captured; Rustide centers it on the main window (inferred). Rustide's tool windows and documents
  use their own glyphs (AGENTS.md rule 16).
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
| Character pitch | 6.85 px (6.83–6.86 over lines of 143 and 172 characters) | 7.6 px (measured at 100%, fourth round) | glyph extents |
| Line pitch | 15.3 px (36 lines in 551 px) | 17 px (measured at 100%, fourth round) | line number rows |
| Structure guide | 1 px; #676767 dashes; period 5.4 px, about 3.5 px drawn | measured at 100%, fourth round: period 6 px: 3 px #717171, 1 px #484848, 1 px gap, 1 px #484848 | pixel column |
| Guide offset from the character cell | 2 px | 3 px (measured at 100%, fourth round) | guides at columns 0, 4, 8; at 100% a guide on a `{` stroke |
| Current line box | 15 px tall; top and bottom 2 px (#3D3D3D, #464646); left 1 px #414141 | 2 px border #464646 | pixel rows and columns |
| Caret | 2 columns: #959595 to #A4A4A4 and #4D4D4D; line height | about 1 px | pixel columns |
| Selection | fill #264F78; last row darker #213040 | fourth round: focused #264F78, unfocused #343434, no darker row | pixel columns |
| Collapsed row | fill #232323 from the text area to the scroll bar; box border #747474 (#7F7F7F corners); text brightest #808080 | — | pixel rows |
| Hollow change mark | 1 px outline #BA9F30 (corners #CDAE31), 5 × 15 px | fourth round: 1 px outline #D0B132, 5 px wide, around a run of rows | pixel rows |
| Plain text | brightest #D9D9D9 | — | glyph samples |
| Vertical scroll bar | about 20 px wide; thumb 11 px wide #4D4D4D; track #2E2E2E; arrows #999999, 5 px tall | same (inferred) | pixel rows and columns |
| Arrows of both scroll bars (peek view captures of 2026-12-22) | 9 px across, 5 px long, 6 px from the end of the bar; horizontal thumb 6 px from the arrow | — | pixel rows and columns |
| Caret mark in scroll bar | 2 px tall, full bar width, #DCDCDC | — | pixel column |
| Bottom bar | 17 px tall, fill #2E2E2E, followed by the well's 1 px bottom border | 17 px tall, measured at 100% (fourth round): the bar does not scale | pixel column |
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

### Fourth round

Sixteen captures of the product only, each a crop of one part of the window, background #1E1E1E. Zoom is given per
row: at 90% the line pitch is 15.3 px, at 100% it is 17 px. Positions are image pixels or distances within the
captured item. Single-pixel samples as above.

| Item | Measured | Zoom | How measured |
|---|---|---|---|
| Font setting | Cascadia Mono, size 10, on the options page with settings shown for the text editor | — | read from the capture |
| Character pitch | 7.6 px (an 85-character line from x 130 to x 775) | 100% | glyph extents |
| Line pitch | 17 px (rows of line numbers and fills 17 px apart) | 100% | line number rows |
| Structure guide | period 6 px: 3 px #717171, 1 px #484848, 1 px background, 1 px #484848; guide x on the `{` stroke (x 113 for both) | 100% | pixel columns |
| Guide of a block whose `{` ends the declaration line | at the declaration's column; from y 52 (top of the next line) to y 264 (bottom of the line before the `}`), the `}` row starting at y 265 | 90% | pixel column |
| Selection over six lines | fill #264F78; first line from the selection's start; later lines from the text area's left edge; each line with a selected line ending filled 8–10 px (one cell) past its last glyph; an empty line 8 px (x 91–98); last line to the caret (x 715–716) | 100% | pixel rows per line |
| Unfocused selection | fill #343434, same extents; no caret drawn | 100% | pixel rows per line |
| Collapsed block | declaration text in its own colors; box right after the last character (1 px gap), 25 × 17 px, border #808080, fill #232323 (the row's fill); three periods, dim | 100% | pixel rows and columns |
| Collapsed `#region` | box 2 px left of the text column; 17 px tall; border #808080; text uniform gray; "#region" box 55 px wide | 100% | pixel rows and columns |
| Collapsed row fill | #232323 from the text area's left edge (x 97 in that crop) to the right | 100% | pixel row |
| Preview tooltip | fill #2E2E2E; border #424242 left and top, #3A3A3A right and bottom; text 8 px from the left border, 7 px from top and bottom, 12 px from the right; line pitch 12.75 px (17 lines in 204 px); top 11 px below the collapsed row | 100% | pixel rows and columns |
| Hollow change mark | 1 px #D0B132 outline, 5 px wide; one box over 5 rows (85 px) | 100% | pixel columns |
| Striped blue mark, selection margin | 5 px wide; #0078D4 with dark diagonal stripes (#1C262D to #153853) about 7 px apart | 90% | pixel columns |
| Striped blue mark, scroll bar | about 6 px wide at the bar's left side, same colors, 39 px tall | 90% | pixel column |
| Zoom list | 60 px wide (as the box), 121 px tall; fill #2E2E2E; border #424242; 7 rows of 17 px; text 8 px from the left border | at 212% | pixel rows and columns |
| Zoom box while the list is open | fill #1F1F1F; border #707070; text selected, #006CBF fill | at 212% | pixel rows |
| Bottom bar | 17 px tall (#2E2E2E), then a 1 px #3D3D3D line; capitals 8 px tall | 100% | pixel column |
| Indentation and line ending menus | fill #2E2E2E; 1 px border #424242; 2 px inner padding; items 22 px tall; hovered item fill #3D3D3D, 1 px border #707070; label 35–36 px and check mark 11–12 px from the left border; label #FAFAFA; check #D6D6D6; shadow #151515 to #1D1D1D, about 5 px; widths 130 px (2 items, 50 px tall) and 121 px (3 items, 72 px tall) | — | pixel rows and columns |
| Save prompt | 336 × 292 px; title bar 30 px, #FFFFFF; body #242424; border #232323; list box 294 × 157 px, border #424242; buttons 80 × 24 px, 10 px apart, 20 px above the bottom; "Save" #333333 with #999999 border, others #3D3D3D; text #FAFAFA | — | pixel rows and columns |
| Navigator | 389 × 353 px; fill #1F1F1F; border #3D3D3D; shadow #111111 to #1C1C1C, about 5 px; rows 21 px apart; selected row #7160E8, 20 px tall | — | pixel rows and columns |
| Focused navigation bar box | fill #3D3D3D; dotted focus rectangle #9B9B9B; tooltip background #F1F2F7 | — | pixel rows |

## Edge cases

- Empty file: one line, numbered 1, with the caret at its start (inferred).
- A file whose last line has no line ending: not observed.
- Very long lines: the horizontal scroll bar's thumb shrinks; word wrap (Ctrl+E, Ctrl+W, public documentation) is out
  of scope.
- Very large files (100,000 lines): the line number margin widens to fit the largest number (inferred), and
  performance budgets apply (AGENTS.md rule 46).
- Editing inside a collapsed region (for example by Find and Replace): the region may lose its outlining (public
  documentation); typing with the caret on a collapsed row expands the region (operator, EDITOR-123).
- A block whose opening brace sits at the end of the declaration line: its guide follows EDITOR-022 (capture, fourth
  round).
- Collapsing a region while several carets are inside it: each hidden caret moves to the collapsed line's start, and
  carets that end up in the same place merge (inferred from EDITOR-095 and EDITOR-100).
- Insert Next Matching Caret in a very large file: the search for the next occurrence must not block typing or
  scrolling (AGENTS.md rule 24); Insert Carets at All Matching with tens of thousands of matches is bounded by the
  performance budgets (AGENTS.md rule 46).
- A `#region` whose name is longer than the view: the collapsed box shows as much as fits (inferred).
- Deleting a `#endregion` or `#endif` line: the region disappears; if it was collapsed it expands first, so no text
  stays hidden without a glyph (inferred).

## Out of scope

- Syntax highlighting and semantic coloring (later, AGENTS.md rule 4); the highlighted box around other occurrences of
  a word (seen on one word in a capture). Marks and colors of brackets that belong together are in
  [brackets.md](brackets.md).
- Reference hint rows above declarations, test status hints, quick action glyphs (a small screwdriver seen left of the
  text), completion lists, the file health indicator's contents and code cleanup.
- The navigation bar (DOCWELL-020). Splitting the editor is in [split-editor.md](split-editor.md),
  sticky scroll in [sticky-scroll.md](sticky-scroll.md), dragging selected text to another place in
  [text-drag.md](text-drag.md), showing white space and other characters that cannot be seen in
  [invisible-characters.md](invisible-characters.md), and the wavy lines under errors,
  warnings and messages in [diagnostics.md](diagnostics.md).
- The option that lets a single caret stand past a line's end everywhere (EDITOR-116 allows it only for column
  carets).
- Word wrap, the scroll bar's
  map mode, bookmarks and breakpoints; Hide Selection and Stop Hiding Current (user-defined
  regions); next and previous highlighted reference. Formatting code is in [formatting.md](formatting.md).
- Converting a file to another encoding (how files are read and written is in [file-encodings.md](file-encodings.md)).
- Rows higher than the text needs are in [line-spacing.md](line-spacing.md), overwriting and its item of the bottom bar in
  [overwrite-mode.md](overwrite-mode.md), and how much is selected in [selection-count.md](selection-count.md).

## Open questions

1. Does the bottom bar (its height, the zoom box, the text) scale with the zoom, as the margins do? *Answered
   (operator, 2026-12-17):* no; the bar and its items keep their size at every zoom, confirmed by a capture at 100%
   (EDITOR-041, EDITOR-043).
2. Which editor font and size are set? *Answered (operator, 2026-12-17):* Cascadia Mono, size 10, as the Fonts and
   Colors page shows (EDITOR-026). Why the measured pitch (7.6 px at 100%) is a little narrower than that font's
   advance at 10 points is not known; it needs no further capture.
3. Please capture the zoom box's list open, and say the smallest and largest zoom reachable with Ctrl + mouse wheel and
   how much one wheel notch changes it. *Answered (operator, 2026-12-17):* Rustide's zoom ranges from 20% to 400% and
   the wheel changes it by 10 percentage points (operator decision, EDITOR-044); the list holds 20, 50, 70, 100, 150,
   200 and 400 % and opens upward (capture, EDITOR-042).
4. Is change tracking on in the captures, and how do the marks of changed and of saved lines look? *Answered (capture of
   the options page, published screenshots, 2026-12-18):* it is on and compares with Git; the looks are in EDITOR-133
   and EDITOR-008. Still of use: a capture of changed lines after saving, of a deleted line before saving, and of a mark
   in the mode "File changes" after saving, at 100% zoom.
5. Please capture a block whose opening brace is at the end of the declaration line, to see where its guide starts.
   *Answered (capture, 2026-12-17):* the guide starts on the line after the declaration line, as EDITOR-022 says.
6. What happens when the user types on a collapsed row, or presses Delete or Backspace next to it? *Partly answered
   (operator, 2026-12-17):* typing expands the region and inserts the character; Backspace right after the "..." box
   deletes the hidden text; Delete removes only a line break (EDITOR-123). Still open: whether the caret stood before
   or after the box when Delete was pressed, and whether Backspace and Delete expand the region first.
7. How does the outlining margin look while the pointer is over a region? *Answered (operator, 2026-12-17):* it does
   not change; hovering only shows a preview tooltip of a collapsed region (EDITOR-015, EDITOR-018).
8. What replacement text does a collapsed class or method show? *Answered (capture, 2026-12-17):* its first line in
   its usual colors, then a small box holding "..." (EDITOR-016).
9. How far can the view scroll past the last line? *Answered (operator, 2026-12-17):* until the last line is the first
   line at the top of the view (EDITOR-029).
10. How does a selection spanning three lines look, focused and unfocused? *Answered (capture, 2026-12-17):* each
    line's fill ends one character cell past the line's end, not at the view's edge, and the fill turns gray when the
    editor loses focus (EDITOR-034).
11. What happens when the "SPC" and "LF" items are clicked? *Answered (capture, 2026-12-17):* each opens a small menu,
    "Spaces" and "Tabs", or "CRLF", "LF" and "CR", with the current one checked (EDITOR-118 to EDITOR-120). What
    choosing an item does to the text already in the file is question 33.
12. With the caret in the middle of an indented line, what do the first and second Home presses do? *Answered
    (operator, 2026-12-17):* the first goes to the line's first non-blank character, the second to the line's start
    (EDITOR-050).
13. Does undo take back typing word by word, or a whole run of typing at once? *Partly answered (operator,
    2026-12-17):* sometimes one word, sometimes several words (EDITOR-069). Still open: what ends an undo step. Please
    type five words without pausing, press Ctrl+Z once and say what was taken back; then type five words with a pause
    of about two seconds after each, and do the same.
    **Observed 2026-12-30** (captures in `plan/inspiration/observer-2026-12-30/`): the whole run, unless something else than
    typing came in between.
    - `one two three` typed without a pause goes with one Ctrl+Z, in a text file and in a C# comment
      (2026-12-30-04-38-38.png, 2026-12-30-04-38-39.png, 2026-12-30-04-40-00.png, 2026-12-30-04-40-01.png). With pauses of 2.2
      seconds between the words it is the same (2026-12-30-04-38-49.png, 2026-12-30-04-38-50.png).
    - Enter is a step of its own (2026-12-30-04-38-51.png), and so is **each** Backspace, also of two in a row; typing after
      them begins a new step (2026-12-30-04-39-04.png to 2026-12-30-04-39-13.png). Moving the caret to the left and back
      ends a step as well (2026-12-30-04-40-25.png, 2026-12-30-04-40-27.png).
    - **In C# code the completion list ends steps**, which explains the "sometimes one word": of `public int Count = 12 + 34;`
      the first Ctrl+Z took back all from `Count` on, and four more were needed for `public int`: probably the space, then
      the word that the space had completed, for each of the two (2026-12-30-04-40-06.png to 2026-12-30-04-40-12.png).
    - EDITOR-069 says so since 2026-12-30; before, a space, a sign or Enter after a word ended the step, so that one
      Ctrl+Z took back one word.
14. After copying a whole line with nothing selected (EDITOR-071), where does Ctrl+V put it when the caret is in the
    middle of another line? *Answered (operator, 2026-12-17):* above the caret's line (EDITOR-071).
15. After pressing Ctrl+M, is there any sign in the status bar that the editor waits for the second key? *Partly
    answered (operator, 2026-12-17):* yes (EDITOR-077). Still open: its text and look. Please capture the main
    window's status bar right after pressing Ctrl+M once.
16. Please capture the prompt shown when closing a document with unsaved changes. *Answered (capture, 2026-12-17):*
    EDITOR-121.
17. Please capture the window shown while Ctrl+Tab is held with several documents open. *Answered (capture,
    2026-12-17):* EDITOR-122. Where the window appears on the screen was not captured.
18. Please collapse a `#region` with a name, and one without, and capture both. *Answered (capture, 2026-12-17):* the
    box shows the name, or `#region` when there is none, at the column where the line's text starts (EDITOR-089).
19. With `#if`, `#elif`, `#else` and `#endif` in a file, does each branch get its own expander glyph, or only the `#if`
    line? *Answered (operator, 2026-12-17):* neither; the product shows no glyph on any line of the block (EDITOR-090).
    That contradicts the operator's earlier decision recorded in EDITOR-090: question 31.
20. Which mouse pointer shows over the line numbers and the selection margin? *Answered (operator, 2026-12-17):* an
    arrow pointing to the right (EDITOR-092).
21. Does Ctrl+Shift+Alt+, still select all matches? *Answered (operator, 2026-12-17):* no; only Shift+Alt+; does, and
    it is the only key the keyboard options list for the command (EDITOR-099).
22. After adding carets with Ctrl+Alt+click or Shift+Alt+., which caret stays when Esc is pressed, and does the view
    follow the caret added by Shift+Alt+. when the match is off screen? *Answered (operator, 2026-12-17):* the first
    caret stays, and the view does not follow (EDITOR-102, EDITOR-097). For column carets: question 34.
23. Is "Use box selection" (Tools > Options > Text Editor > Advanced) off in your installation, so Shift+Alt+arrows
    make column carets? *Answered (operator, 2026-12-17):* it is off, and Shift+Alt+arrows make a box-shaped
    selection; with the third round's captures this is the rectangle with one caret per line that EDITOR-103 already
    describes, so there is no contradiction (EDITOR-103).
24. With nothing selected, what do Ctrl+U and Ctrl+Shift+U change? *Answered (operator, 2026-12-17):* the character
    after the caret, after which the caret moves past it (EDITOR-109).
25. What should Ctrl+Alt+Up and Ctrl+Alt+Down do in the editor? *Answered (operator, 2026-12-17):* what the product
    does: move the focus to the navigation bar's project box (EDITOR-115). That Ctrl+Alt+Down is documented to open
    the list of open documents (EDITOR-084) is question 32.
26. In the Rustide capture with red marks, the guide beside the constructor's parameter list is marked too, but the
    product draws a guide in the same place in the side-by-side capture. What is wrong with that one: its position,
    that it is a separate guide from the body's, its dashes, or something else? *Answered (operator, 2026-12-17):*
    nothing; that guide is correct and stays as EDITOR-022 describes it.
27. The feedback names Ctrl+Shift+drag, alongside Alt+drag, as a way to make a rectangle (EDITOR-104). Should
    Ctrl+Shift+drag make a rectangle in Rustide, or was Shift+Alt+drag meant? *Answered (operator, 2026-12-17):*
    Shift+Alt+drag was meant; only Alt+drag and Shift+Alt+drag make the rectangle (EDITOR-104, EDITOR-063).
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
31. The product makes no collapsible region of an `#if` ... `#endif` block (question 19), while the operator's review
    of Rustide asked for expander glyphs on "#regions and other # preprocessors" (EDITOR-090). Should Rustide keep
    regions for conditional compilation blocks, and if so, one for the whole block or one per branch? (The captured
    block's branches held only blank lines; a capture of a block with several lines of code in each branch would show
    whether the product makes regions when the branches are not empty.)
32. The public documentation, DOCWELL-016 and EDITOR-084 have Ctrl+Alt+Down open the list of open documents; the answer
    to question 25 has Ctrl+Alt+Up and Ctrl+Alt+Down move the focus to the navigation bar's project box when pressed in
    the editor. Which key was pressed for the capture, and in the editor does Ctrl+Alt+Down open the document list,
    focus the navigation bar, or both? Should Rustide's Ctrl+Alt+Down in the editor follow the product?
33. When "Tabs" or "Spaces", or another kind of line ending, is chosen from the bottom bar's menus (EDITOR-118,
    EDITOR-119), does the product convert the text already in the file (the indentation of every line, or every line
    ending), and does the document then show as changed? Please choose "Tabs" in a file indented with spaces, with
    Edit > Advanced > View White Space on, and capture before and after; then do the same with "CRLF" in a file with
    "LF" line endings and say whether the tab shows "*".
34. With column carets made by Shift+Alt+Down or by a mouse drag, which caret stays when Esc is pressed: the one the
    rectangle grew from, or the one drawn in red, on the line where the movement ended (EDITOR-102, EDITOR-117)? Which
    line's number is drawn bright, and which caret's position does the bottom bar show?
35. With text selected, does typing `(`, `[`, `{` or a quote replace the selection, or put the pair around it? The
    product has an option for surrounding the selection; is it on by default? (EDITOR-124.) *Answered (operator,
    2026-12-18):* it wraps the selection.
36. After typing `(` and getting `()`, does one Ctrl+Z take back only the inserted `)`, or both characters? (EDITOR-128.)
    *Answered (operator, 2026-12-18):* only the `)`; see EDITOR-128 for the four steps after Enter between braces.
37. With the caret standing at the indentation of an empty line (EDITOR-130), what does Backspace do: move the caret to
    the line's start, back by one indent level, or delete the line break at once? (EDITOR-132.) *Answered (operator,
    2026-12-18):* it moves the caret to the start of the line.
38. What does Ctrl+Delete delete: the word alone, or the spaces after it too (EDITOR-065)?
    **Observed 2026-12-23** (Visual Studio 2022, a text file of our own; `|` is the caret): the spaces too. It deletes
    everything up to the place where the next word or sign begins.

    | Before | After | What went |
    |---|---|---|
    | `one \|two three` | `one \|three` | the word and the space after it |
    | `one t\|wo three` | `one t\|three` | the rest of the word and the space |
    | `one two\|    three four` | `one two\|three four` | all four spaces, and no word |
    | `one\| two three` | `one\|two three` | the one space, and no word |
    | `one \|two    three four` | `one \|three four` | the word and all four spaces |
    | `one \|two, three` | `one \|, three` | the word alone: a comma follows it |
    | `one \|two` at the end of the line | `one \|` | the word; the line break stays |
    | `one\|` at the end of the line, the next line being `   two three` | `one\|two three` | the line break and the next line's indentation |

    In a C# file the same: with the caret before `total` in `int total = 0;` it left `int = 0;`. Captures
    2026-12-23-23-04-14.png (before), 2026-12-23-23-04-31.png (first row), 2026-12-23-23-04-43.png (the first seven),
    2026-12-23-23-04-47.png (the last), 2026-12-23-23-05-13.png and 2026-12-23-23-05-15.png (C#).
    EDITOR-065 says so since 2026-12-24; before, it had Ctrl+Delete delete to the end of the word.
39. What does the bottom bar show when text is selected (EDITOR-046, and the item Selections named in EDITOR-048)?
    **Observed 2026-12-25:** no count, neither of characters nor of lines or carets, and no tooltip that says one.

    | State | What the bar shows |
    |---|---|
    | 5 characters selected; three lines selected; everything selected with Ctrl+A | only "Ln:" and "Ch:" of the end where the caret is |
    | a rectangle made with Shift+Alt and the arrow keys, also when it is no character wide | the same, then "BOX" |
    | several carets set by clicks with Ctrl+Alt, with and without selected text | "Ln:" and "Ch:" of the caret that was there first, then "MULTI" |

    "BOX" and "MULTI" stand between "Ch:" and the indentation item, as plain text without a border, about 26 and 31 px wide;
    the other items move to the left for them, and they go away with the rectangle or the carets. The position of a
    rectangle is that of its moving corner, the line where the movement ended (compare question 34). Captures
    2026-12-25-03-36-54.png (characters), 2026-12-25-03-36-58.png (lines), 2026-12-25-03-37-06.png (rectangle),
    2026-12-25-03-37-24.png and 2026-12-25-03-37-28.png (carets).
    The rectangle was one because the option for box selection of the advanced options seems to be on in the observed
    settings; without it Shift+Alt and the arrow keys set carets (public documentation,
    https://learn.microsoft.com/en-us/visualstudio/ide/finding-and-replacing-text), and "MULTI" is then to be expected
    (inferred). EDITOR-142 says what Rustide shows.
40. What does Ctrl+Backspace delete, at the same places as Ctrl+Delete in question 38 (EDITOR-065)?
    **Observed 2026-12-29** (a text file of our own; `|` is the caret; captures in
    `plan/inspiration/observer-2026-12-29/`): everything back to the place where the word or run of signs before the
    caret begins, **with the spaces between it and the caret**.

    | Before | After | What went |
    |---|---|---|
    | `one \|two three` | `\|two three` | the word before and the space |
    | `one t\|wo three` | `one \|wo three` | the part of the word before the caret |
    | `one\| two three` | `\| two three` | the word; the space after the caret stays |
    | `one two three\|` | `one two \|` | the last word |
    | `one two   \|` | `one \|` | the word and the spaces after it |
    | `one    \|two three` | `\|two three` | the word and all four spaces |
    | `one(\|two) three` | `one\|two) three` | the bracket alone |
    | `one(two)\| three` | `one(two\| three` | the bracket alone |
    | `one, \|two` | `one\|two` | the comma and the space |
    | three spaces, `\|one two` | `\|one two` | the indentation; the line break before it stays |
    | `\|one two three`, the line before being `one two three` | `one two \|one two three` | the line break **and the last word of the line before** |
    | `\|one two`, the line before being empty | the same, one line higher | the line break alone |

    - **At the start of a line** it was the same three times: after `one two three`, after `one(two) three`, and after a
      line with one word, which went whole.
    - **Ctrl+Delete beside brackets,** which question 38 had not tried: `one\|(two) three` became `one\|two) three`, and
      `one(\|two) three` became `one(\|) three`. A bracket alone, or a word alone, as question 38 has it for a comma.
    - Several brackets side by side, such as `()`, were not tried: they count as one run of signs, as other signs do
      (decision).
    - EDITOR-065 says so since 2026-12-30; before, it had "to the start of the word" and left open the spaces, signs and
      the start of a line.
      Captures 2026-12-29-23-08-08.png (before), 2026-12-29-23-08-37.png, 2026-12-29-23-08-38.png,
      2026-12-29-23-08-59.png (more lines), 2026-12-29-23-09-04.png, 2026-12-29-23-09-16.png and
      2026-12-29-23-09-27.png.
    - **Observed 2026-12-30: several brackets and signs side by side**, with the caret at the end of the line, pressed once and
      once more (captures in `plan/inspiration/observer-2026-12-30/`). In plain text and in a C# comment they are one run, as
      decided above. **In C# code each bracket and sign of the language goes by itself.**

      | Before | Plain text or comment, once | C# code, once | C# code, twice |
      |---|---|---|---|
      | `Run()\|` | `Run\|` | `Run(\|` | `Run\|` |
      | `list[0]\|` | `list[0\|` | `list[0\|` | `list[\|` |
      | `{}\|` | nothing left | `{\|` | nothing left |
      | `Run();\|` | `Run\|` | `Run()\|` | `Run(\|` |
      | `a += ++b\|` | not tried | `a += ++\|` | `a += \|` |

      So an operator of two signs such as `++` goes as one. EDITOR-065 says so since 2026-12-30. Captures
      2026-12-30-04-39-18.png and 2026-12-30-04-39-26.png (text), 2026-12-30-04-40-52.png, 2026-12-30-04-41-08.png and
      2026-12-30-04-41-25.png (C#, with comments). **Ctrl+Delete** does the same: before `()` and `();` it deleted only
      the `(` in C# code, and all of the signs in a comment (2026-12-30-04-42-15.png).
41. Is a `#region` collapsed when a file is opened, and what is remembered of regions (EDITOR-089)?
    **Observed 2026-12-30** (Visual Studio 2022, main window of 1920 × 1040 px at 100% display scale, dark theme, with
    the settings of the operator, whose page for this was not opened; a sample of our own; captures in
    `plan/inspiration/observer-2026-12-30-afternoon/`):
    - **Opened for the first time:** every `#region` is collapsed, a nested one too, which shows when the outer one is
      expanded. Everything else (types, members, comments, the usings) is expanded (2026-12-30-14-49-28.png,
      2026-12-30-14-49-39.png).
    - **The tab closed and the file opened again:** the expanded region is expanded, the others and the nested one are
      collapsed (2026-12-30-14-49-51.png). The caret is not remembered: it is in line 1.
    - **Lines inserted above it, saved, closed and opened again:** still expanded, at its new place
      (2026-12-30-14-50-15.png). **Renamed,** saved, closed and opened again: still expanded (2026-12-30-14-50-31.png).
      So neither the line nor the name decides.
    - **The file changed by another program while it was closed** (three lines above the regions, one line in another
      region): everything is collapsed again, as at the first time (2026-12-30-14-50-56.png).
    - **The program closed and started again** with the file open: the same regions are expanded and collapsed as
      before, and here the caret came back too, inside of an expanded one (2026-12-30-14-57-18.png before,
      2026-12-30-15-04-58.png after).
    - **A found word in a collapsed region:** typing the word changes nothing; Enter in the find box expands the region
      and selects the word. It stays expanded when the find box is closed and the caret goes elsewhere
      (2026-12-30-14-51-01.png, 2026-12-30-14-51-03.png, 2026-12-30-14-51-06.png).
    - **The caret sent into one:** Go To Definition expands the region that holds the definition, and it stays expanded
      (2026-12-30-14-51-18.png).
    - **An error in one** does not expand it, and the box of the region has no red line; only the counter in the bottom
      bar and the mark on the scroll bar tell of it (2026-12-30-14-50-56.png). Going to the next error by the arrow in
      the bottom bar expands the region.
    - Not tried: only closing the solution, without the program.
42. What do the arrows and the track of the scroll bars do in texts, lists and trees, and how fast (EDITOR-138,
    SETREE-014, SETREE-039)?
    **Observed 2026-12-30** (Visual Studio 2022, main window of 1920 × 1040 px at 100% display scale, dark theme; a
    sample of our own with a text of 900 lines, a line of 2,500 characters, a folder of 200 files and 203 errors; the
    button was held for a set time and the way counted afterwards, so times are good to about 50 ms; they may follow the
    operator's keyboard settings; captures in `plan/inspiration/observer-2026-12-30-afternoon/`):

    | | A click on an arrow | Way after holding 350, 600, 1,100, 2,100 ms | A click on the track |
    |---|---|---|---|
    | Text, up and down | 1 line | 4, 8, 19, 38 lines | all lines in view |
    | Text, to the side | 12 px, about 1.6 characters | 4, not tried, 18, not tried steps | the width in view |
    | Solution Explorer | 1 row of 19 px | 3, 6, 13, 33 rows | all whole rows in view |
    | Error List | 16 px, less than a row of 20 px | 3, not tried, 13, 33 steps | the height in view |
    | Output | 1 line | not counted | not tried |

    - **Holding an arrow:** the first step comes with the press, the next after about 250 ms, then about 20 a second in
      a text; the tree and the list were slower at first, about 12 to 15 a second, and as fast later. No growing speed
      was seen in the text (2026-12-30-15-14-31.png to 2026-12-30-15-14-40.png; tree 2026-12-30-15-13-53.png to
      2026-12-30-15-14-03.png; Error List 2026-12-30-15-15-47.png to 2026-12-30-15-15-55.png; to the side
      2026-12-30-15-16-59.png to 2026-12-30-15-17-08.png).
    - **Holding the track** goes on page by page at the same pace: 9 pages in 600 ms in the text, down and to the side,
      4 in the Error List (2026-12-30-15-14-43.png, 2026-12-30-15-17-12.png, 2026-12-30-15-15-58.png). In the tree it
      ended when the thumb had come under the pointer: 2 pages in 1,000 ms (2026-12-30-15-14-07.png).
    - **The pointer leaves the arrow with the button held:** the scrolling rests and goes on when it comes back; the
      arrow stays lit meanwhile (2026-12-30-15-15-06.png, 2026-12-30-15-15-08.png, 2026-12-30-15-15-10.png). The caret
      does not move.
    - **Look:** the arrow is a glyph #999999 on the track #2E2E2E. Under the pointer its square of 17 px fills with
      #999999 and the glyph becomes #1F1F1F; pressed it looks the same (2026-12-30-15-13-45.png,
      2026-12-30-15-14-02.png). The thumb, #4D4D4D, becomes #999999 under the pointer (2026-12-30-15-14-46.png). The
      arrows are not dimmed at an end.
    - **Which have arrows:** every bar that was seen: the text up, down and to the sides, Solution Explorer, Error List,
      Output in both directions, and the list of Git Changes, which has a bar and a border of its own
      (2026-12-30-15-17-31.png). None was without. In the text and in Output the bars stay, with arrows and without a
      thumb, when there is nothing to scroll; in the trees and lists they go.
    EDITOR-138, SCROLLBAR-001, SCROLLBAR-010 and SCROLLBAR-012 follow this since 2026-12-30. A page in a text stays one
    line less than the view, and lists scroll by whole rows (decision).
