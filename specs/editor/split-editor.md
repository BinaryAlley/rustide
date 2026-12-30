# Split editor

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: the operator's captures of 2026-12-22, read by an agent session; revised on 2026-12-23 by an agent session
from what the operator said about the zoom: each pane has its own (open question 4), a new pane starts at the level of
the pane it was split from, and the pane that remains keeps its level
Sources: three operator-provided captures of the text editor (not kept in the repository): the editor in one pane with the
split button, the pointer on that button with its tooltip, and the editor split in two panes;
https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio (page dated 2026-10-30,
"Split windows"); https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page
dated 2026-10-15, "Window: global shortcuts")

## Summary

A text editor can be split into two panes, one above the other or side by side, that show the same document. A user reaches for it to
read one place of a long file while writing at another: each pane scrolls on its own and has its own caret and its own
zoom, and what is typed in one pane shows in the other at once. The split is made with the button at the right end of the navigation bar
([../shell/document-well.md](../shell/document-well.md), DOCWELL-022) or with Window > Split, and taken back with
Window > Remove Split or by dragging the divider to an edge. The text editor itself is in
[text-editor.md](text-editor.md); colors are in [../theme/dark.md](../theme/dark.md).

Each requirement names its source: **capture**, **public documentation**, **operator** (what the operator said, with
the date), **inferred** (a reading of the evidence that a capture or the operator should confirm) or **decision**
(Rustide's own choice where the sources say nothing; the operator may change it). The captures show one moment each, so everything that moves, such as dragging, is inferred or
decided.

The split capture is 1580 × 965 px at 100% display scale. The document in it is the operator's; nothing of it is
repeated here.

## Requirements

### Splitting

- **SPLIT-001** — **The split button** at the right end of the navigation bar (DOCWELL-022) splits the editor (capture:
  its tooltip). The tooltip is written in Rustide's own words (AGENTS.md rule 15) and names both gestures: "Split the
  editor into an upper and a lower pane: drag down, or double-click for two equal halves." The button is there while
  the navigation bar is (DOCWELL-047) and the editor is one pane.
- **SPLIT-002** — **A double click** on the split button splits the editor in half (capture: the tooltip), into the
  same halves as Window > Split (SPLIT-004; decision, since the double click itself was not observed). *Revised
  (2026-12-23):* the halves were two panes of the same height in the room below the navigation bar.
- **SPLIT-003** — **Dragging the button down** splits the editor where the pointer is let go (capture: the tooltip says
  to drag down). As soon as the pointer has moved 4 px up or down with the button held, the editor is split and the
  divider follows the pointer until the button is released (inferred). Released where one of the panes has no height
  left (SPLIT-017), the editor is one pane again, as it was before the press (decision). A press that is released
  without a drag, and so a single click, does nothing (inferred: the tooltip names only the two gestures).
- **SPLIT-004** — **Window > Split** splits the active document's editor in half (public documentation; that it is in
  half is inferred from the button). The lower pane, with its bottom bar, gets half of the editor's height counted from
  the top of the navigation bar's row; the other half holds the navigation bar, the upper pane and the divider, so the
  upper pane is lower than the lower one by as much as those two take (observed, open question 10). With the navigation
  bar hidden only the divider counts. In an editor so low that nothing would be left for the upper pane, that pane has
  no height, and the divider can be dragged down from there. An editor that was not drawn yet, such as one of an agent
  without a window, gets two panes of the same height (decision). The command is `window.split-editor`, labelled
  "Split". It has no shortcut (the documentation lists none). The row is enabled while the active document is a text
  editor whose text is open and that is one pane. While the editor is split, the menu lists Remove Split (SPLIT-018) in
  its place (observed, open question 1). The row works with the navigation bar hidden too. *Revised (2026-12-23):* the
  two halves were those of the room below the navigation bar.
- **SPLIT-005** — **What a split makes.** The new pane is the upper one. It starts at the lines that the editor showed,
  with its caret at the start of the topmost of them, also when only a sliver of that line is in view (observed, open
  question 2); it is not scrolled sideways, so that its caret is in view (decision). The editor as it was becomes the
  lower pane: it keeps its scroll position, its carets and selections, and the keyboard focus (observed, open questions
  2 and 10). Only where the line of its caret would go out of view, because the pane is lower than the editor was, does
  it scroll, just far enough for that line to be its last one (observed). *Revised (2026-12-23):* the new pane
  started at the beginning of the document, with its caret at line 1, character 1.

### Layout

- **SPLIT-006** — **The parts**, top to bottom (capture): the navigation bar, once, for both panes; the upper pane's
  text with its own vertical scroll bar at the right; the upper pane's bottom bar; the divider; the lower pane's text
  with its own vertical scroll bar; the lower pane's bottom bar. Each pane's text area has all margins of the editor
  (line numbers, selection margin, outlining) and draws only the rows it shows.
- **SPLIT-007** — **Each pane has a whole bottom bar** (EDITOR-041 to EDITOR-048), across the editor's full width
  (capture): the zoom box, which is that pane's (SPLIT-022), the horizontal scroll bar where EDITOR-039 puts it for
  that pane, the position of that pane's caret, the indentation and the line ending. In the capture the upper bar says Ln: 1, Ch: 1 and the lower one
  Ln: 8, Ch: 1.
- **SPLIT-008** — **The divider** between the upper pane's bottom bar and the lower pane's text is 6 px high and runs
  across the editor's full width, the scroll bars' column included, in the frame background (capture; THEMEDARK-380).
  It is the same gap as the splitter between docked panes (DOCK-019).
- **SPLIT-009** — **While the editor is split, the split button is not shown.** The upper pane's vertical scroll bar
  begins in the navigation bar's row instead, at its right end, where the button was: after 1 px of the bar's
  background, 19 px wide, with its up arrow there (capture), which works as every arrow does (EDITOR-138) and gives
  the upper pane the focus (SPLIT-013). The scroll bar's thumb and marks stay beside the pane's text (decision), so
  the track begins at the top of that text and ends above the down arrow. With the navigation bar hidden nothing
  changes above the upper pane, and its scroll bar has both arrows beside the text.

### The two panes

- **SPLIT-010** — **One document.** Both panes show the same text. What is typed, pasted, undone or otherwise changed
  in one pane shows in the other at once (public documentation: the two sections are of one document, to view or edit
  two locations at the same time). There is one undo history, one unsaved-changes mark, one tab and one file (inferred).
- **SPLIT-011** — **Each pane scrolls on its own**, up and down and sideways (public documentation: "independently
  scrolling"). The wheel scrolls the pane under the pointer and leaves the focus where it is (inferred).
- **SPLIT-012** — **Each pane has its own carets and selections** (capture: the two bottom bars show different caret
  positions). The carets of the pane without the focus move along with the text when the other pane changes it, and
  the pane keeps showing the same lines when lines are added or removed above its first one (decision; AGENTS.md
  rule 25 for the carets).
- **SPLIT-013** — **One pane has the focus.** Typing and every editor command act on it, and the document's caret and
  selection as other features and automation see them are that pane's (inferred). Pressing a mouse button anywhere in
  a pane, its scroll bar and bottom bar included, gives it the focus first (inferred). The other pane is drawn as an
  editor is that does not have the keyboard focus, so without a caret (inferred; the capture's upper caret is
  scrolled out of view).
- **SPLIT-014** — **Going to the other pane.** `window.next-split-pane` ("Next Split Pane") and
  `window.previous-split-pane` ("Previous Split Pane") give the other pane the focus and put the keyboard focus in its
  text (public documentation: both commands; with two panes both go to the other one). The documentation's shortcuts,
  F6 and Shift+F6 in the General profile, build in Rustide (BUILD-002, from the operator's capture), so the two
  commands have no shortcut until the operator decides one (decision; open question 3).
- **SPLIT-015** — **What the panes share** (decision, unless marked otherwise): the navigation bar, which shows where
  the caret of the pane with the focus is (inferred from there being one bar); which regions are collapsed (open
  question 5); the change marks, the marks of features, the reference hints and the inheritance margin, which both
  panes draw for their own lines. What opens at the caret or at the pointer belongs to the pane with the focus: the
  completion list, the box about a symbol, the context menu, the list of the inheritance margin and the box in the
  upper right corner (Quick Find). The context menu and the list of the inheritance margin close when their pane loses
  the focus, as by a command of an agent, and the keyboard, which they had, is then in the text (decision, as the list
  of a zoom box does; see the edge cases). A click in the other pane while one of them is open closes it and does in the
  same click what it does otherwise: it gives that pane the focus and puts the caret there (observed for the context
  menu, open question 13; decision for the list).
  *Revised (operator, 2026-12-23):* the zoom is not among what the panes share any more. It was one for both panes
  here, so that both zoom boxes showed the same value and either changed both; now each pane has its own
  (SPLIT-022).
- **SPLIT-022** — **Each pane has its own zoom** (operator, 2026-12-23, answering open question 4). The zoom of
  EDITOR-043 belongs to a pane, not to the editor: each pane draws its text, its rows and its left margins at its own
  level, and zooming one pane leaves the other one as it is.
  - **The zoom box** of a pane's bottom bar (SPLIT-007) shows that pane's level. A level typed into it, or chosen
    from its list (EDITOR-042), is that pane's alone.
  - **Ctrl with the wheel** (EDITOR-044) zooms the pane under the pointer, whether it has the focus or not, and
    leaves the focus where it is, as the wheel alone does (SPLIT-011).
  - **A zoom command** acts on the pane with the focus (SPLIT-013): Zoom In and Zoom Out (EDITOR-078), the commands
    of the zoom list and `editor.set-zoom` (EDITOR-042).
  - **The box in the upper right corner**, which has the zoom of the text it lies over (QUICKFIND-039), has that of
    the pane with the focus, the pane it is in (SPLIT-015) (inferred).
- **SPLIT-023** — **The zoom of a new pane** (operator, 2026-12-23). When the editor is split, the new upper pane
  (SPLIT-005) starts at the level of the pane it was split from: the editor as it was, which keeps that level as the
  lower pane. So a split changes the size of nothing on the screen: the new pane does not start at the level of a newly
  opened document, which is the one that the user set last in any editor (EDITOR-139).
- **SPLIT-024** — **The zoom after the split is removed** (operator, 2026-12-23). The pane that stays (SPLIT-017,
  SPLIT-018) keeps the level it had, as it keeps its carets, selections and scroll position, and the other pane's
  level is forgotten with them.

### Moving the divider and removing the split

- **SPLIT-016** — **Dragging the divider** moves it, and the panes take the room above and below it (observed, open
  question 14). Over the divider the pointer is the up-and-down resize shape (observed, open question 8). Each step
  of the drag runs `window.move-split`. The divider follows the pointer all the way, from the top of the room below the
  navigation bar to the bottom of the editor, however low the editor is, and never jumps (observed, open questions 12
  and 14; that it stops below the navigation bar instead of lying over it is a decision). A pane has no least height:
  one that gets lower loses its text first and then its bottom bar. A pane that is squeezed keeps the line of its caret
  in view, if it was in view: it scrolls so that this line stays its last one. The other pane keeps its first line
  (observed). Esc during the drag ends it as a release there does (DOCK-059). A press that is released without a drag
  does nothing (observed, open question 11). *Revised (2026-12-23):* neither pane got lower than 48 px.
- **SPLIT-017** — **A drag that ends at an edge removes the split** (observed, open question 14): released where one of
  the panes has no height left. The pane with the focus stays, at either edge, as with Remove Split (SPLIT-018), with
  its caret and its lines; where it is the one that was squeezed away, the line of its caret is the editor's first one
  then, which follows from SPLIT-016. Released anywhere else, the split stays as it was dropped, however little of a pane
  is left. *Revised (2026-12-23):* the split went as soon as a pane would have been lower than 48 px, and the pane at
  the other edge stayed.
- **SPLIT-018** — **Window > Remove Split** makes the editor one pane again (public documentation). The command is
  `window.remove-split`, labelled "Remove Split", listed while the active document's editor is split (SPLIT-004). The
  pane with the focus stays, with its carets, selections and scroll position; the other pane's are forgotten
  (observed, open question 6). Nothing of the text or the undo history changes.
- **SPLIT-019** — **The split belongs to the open document.** Each document is split or not on its own; switching tabs
  keeps it. Closing the document forgets the split, and a document opens as one pane (decision). The split is not
  stored with the window layout.

### Automation

- **SPLIT-020** — **Commands** (AGENTS.md rules 22 and 61). Every gesture above runs one of these, and each works
  headless and through MCP. All take an optional `path`, the document to act on, the active one when left out. None
  needs a permission: they change what is shown only, and each can be taken back (ADR 0006).

  | Command | Label | Arguments | Does |
  |---|---|---|---|
  | `window.split-editor` | Split | `share`, optional | splits the editor; the upper pane gets `share` of the height, the halves of SPLIT-004 when left out |
  | `window.remove-split` | Remove Split | `keep`, optional | makes it one pane; `upper` or `lower` stays, the pane with the focus when left out |
  | `window.move-split` | Move Split | `share` | moves the divider so that the upper pane gets `share` of the height |
  | `window.next-split-pane` | Next Split Pane | | gives the other pane the focus |
  | `window.previous-split-pane` | Previous Split Pane | | gives the other pane the focus |

  `share` is a number above 0 and below 1: the upper pane's part of the height both panes have together. A command
  fails with a sentence saying why, and changes nothing, when the document is not an open text, when `share` or `keep`
  is not as above, when the editor is already split (`window.split-editor`) or when it is not split (the other four).
- **SPLIT-021** — **State** (AGENTS.md rule 61). The document's state has `split`: `null` while the editor is one pane,
  otherwise `upperShare`, `focusedPane` (`upper` or `lower`) and `panes`, the upper one first, each with `pane`,
  `isFocused`, `firstVisibleLine`, `scrollLeft`, `caret` (`line` and `character`, counted from 1), `selections`
  (written as the document's `selections` are) and `primarySelection`. The document's other fields about the caret and the
  view (`selection`, `selections`, `caret`, `firstVisibleLine`, `scrollLeft`) are those of the pane with the focus. *Revised
  (2026-12-23):* each pane has its zoom too (SPLIT-025).
- **SPLIT-025** — **State of the zoom** (AGENTS.md rule 61; it follows from SPLIT-022). Each pane in `panes`
  (SPLIT-021) has `zoomPercent`, its level in percent. The document's `zoomPercent` (EDITOR-085) is that of the pane
  with the focus, like the document's other fields about the view. The zoom commands have the arguments they had,
  none of which names a pane: an agent zooms the other pane by giving it the focus first (SPLIT-014), as it does to
  type there.

### Side by side

The operator asked for this on 2026-12-30: today's button makes an upper and a lower pane, and the horizontal scroll bar
shall have the same button to make a left and a right one. No capture shows such a split, so all details are decisions,
taken from the rules above by turning them a quarter clockwise. What is not said here is as it is for an upper and a lower
pane.

- **SPLIT-026** — **Two directions** (operator, 2026-12-30). An editor is split either `stacked`, into an upper and a lower
  pane, or `side-by-side`, into a left and a right pane. SPLIT-005 to SPLIT-025 hold for both, with left for upper and
  right for lower, except where SPLIT-028 to SPLIT-033 say otherwise.
- **SPLIT-027** — **The button for a left and a right pane** (operator, 2026-12-30: the same icon on the horizontal bar;
  decision for the place). It is at the right end of the bottom bar, in the row of the horizontal scroll bar and right of
  everything else there, under the vertical scroll bar and as wide as that. It has the glyph of the split button, turned by
  a quarter, and looks as that button does. It is there while the editor is one pane, also when all lines fit and there is
  no horizontal scroll bar (EDITOR-136), and also where that has a row of its own (EDITOR-039), so that nothing comes and
  goes while the user types. It does not depend on the navigation bar. An editor that cannot be split has none: a peek view
  (PEEK-025), a side of a comparison, a preview and a text inside the tab of another feature. Its tooltip is "Split the
  editor into a left and a right pane: drag to the left, or double-click for two equal halves."
- **SPLIT-028** — **What the button does.** A double click makes two panes of the same width: both sides have the same bars,
  and the navigation bar takes nothing from either. Dragged by 4 px to the left or the right, the button splits the editor,
  and the divider follows the pointer until the button is released. A drag that ends where one of the panes has no width left
  leaves one pane, and a press without a drag does nothing, as in SPLIT-003.
- **SPLIT-029** — **What a split side by side makes.** The new pane is the right one, the one at the button, as the upper one
  is with the other button: so a drag from the right edge lets the new pane grow and never squeezes the editor to nothing
  first. It starts as SPLIT-005 says: at the lines that the editor showed, with its caret at the start of the topmost one and
  not scrolled sideways, at the zoom of the editor (SPLIT-023). The editor as it was becomes the left pane, with its scroll
  position, its carets, its peek view (PEEK-024) and the keyboard focus. Only where the column of its caret would go out of
  view does it scroll to the right, as SPLIT-031 says.
- **SPLIT-030** — **Layout.** The navigation bar is there once, across both panes. Below it are the left pane, the divider and
  the right pane, each pane over the full height with its margins, its vertical scroll bar with both arrows, its
  horizontal scroll bar and its bottom bar. The divider is 6 px wide and as high as the panes, bottom bars included, in the
  frame background. The place of the split button in the navigation bar stays empty, so that the boxes there do not move.
- **SPLIT-031** — **The divider** is dragged sideways, with the left-and-right resize shape over it, all the way from the left
  edge to the right edge of the editor. A pane that gets narrower keeps the column of its caret in view, if it was in view:
  it scrolls to the right so that this column is its last one. When it gets wider again it scrolls back, as far as it
  had been scrolled for that reason and as the caret allows, unless it was scrolled in another way meanwhile. Otherwise a drag
  to and fro would leave the beginnings of the lines out of view. The same holds for the pane that stays when the split
  is removed.
- **SPLIT-032** — **A drag that ends at the left or the right edge removes the split**, and the pane with the focus stays, as
  in SPLIT-017.
- **SPLIT-033** — **One split at a time.** An editor has at most two panes. While it is split either way neither button is
  shown, and `window.split-editor` fails whatever direction it is given. Remove Split makes it one pane again; then
  it can be split the other way.
- **SPLIT-034** — **Window menu.** Below "Split" stands "Split Side by Side", with the turned glyph. It splits the active
  editor in two halves of the same width and can be chosen when "Split" can. While the editor is split, either way, "Remove Split"
  stands in the place of both.
- **SPLIT-035** — **Commands.** `window.split-editor` has the optional argument `direction`: `stacked`, which it is when left
  out, or `side-by-side`. `share` is the part that the upper or the left pane gets of the height or the width that both
  panes have together, here and in `window.move-split`. `keep` of `window.remove-split`, and `pane` of `editor.move-selection`
  (TEXTDRAG-040), are `left` or `right` in an editor that is split side by side; there `upper` and `lower` are refused, and
  the other way round. Who calls the commands without `direction` gets what they gave before.
- **SPLIT-036** — **State.** `split` has `direction`, `stacked` or `side-by-side`. Side by side it has `leftShare` in the place
  of `upperShare`, the panes are called `left` and `right` in `focusedPane`, in `panes`, which has the left one first, and
  in the `pane` of a peek view (PEEK-026).
- **SPLIT-037** — **A narrow bottom bar.** In a pane, or an editor, that is too narrow for everything in the bottom bar, whole
  items are left out and nothing overlaps. In this order they go: how much is selected (SELCOUNT-003), that typing
  overwrites (OVERWRITE-030), the file health indicator, the line endings, the indentation, the zoom box. What comes and
  goes gives way first, so that selecting hides nothing else; then what both panes tell alike. The caret position stays to the last, and is cut
  off at its right end where even that has no room. It counts as wide as in EDITOR-039, or wider in a document so long that
  its own position is, so that typing makes no item come or go. The split button always stays. The horizontal scroll bar moves to its own
  row before any of this, unless the setting keeps it in the bar (EDITOR-039).
- **SPLIT-038** — **What stays within its pane.** The peek view, the sticky lines, the box in the upper right corner (Quick
  Find), which gets narrower with its pane, and the margins are drawn inside their pane only. The completion list and the list
  of the clipboard history begin at the word as before, and move to the left as far as it takes to end at the right edge of
  the pane's text, but not beyond its left edge: a list that is wider than the pane sticks out over the other one, moved
  only as far as the window needs. Other boxes at the caret or the pointer are kept in the window, as with an upper and a
  lower pane.
- **SPLIT-039** — **Speed.** For each frame, a split side by side costs what a stacked one does: each pane lays out and paints
  the rows and columns in its own view, and nothing in it depends on the length of the document. A keystroke changes the
  one text once; the other pane only follows it (SPLIT-012).

## Measurements

| Item | Value | How measured |
|---|---|---|
| Navigation bar's right end, one pane | boxes end, 2 px of bar background (#424242), then the 18 px split button (#2E2E2E); the 19 px scroll bar below starts 1 px left of the button | pixel row, one-pane capture |
| Navigation bar's right end, split | boxes end at x 1534, 1 px of bar background at x 1535, the scroll bar at x 1536–1554 (19 px, #2E2E2E), well border at x 1555 | pixel row, split capture |
| Upper scroll bar's up arrow, split | y 38–42 in the navigation bar's row (y 32–53), 6 px below the row's top, #999999 | pixel column, split capture |
| Caret mark of the upper pane (caret on line 1) | y 47–48, 2 px, #DCDCDC, 15 px below the scroll bar's top | pixel column, split capture |
| Upper pane | text y 54–512, bottom bar y 513–529 | pixel columns, split capture |
| Divider | y 530–535 (6 px), x 7–1554 (the full inner width), #1F1F1F | pixel row and columns, split capture |
| Lower pane | text from y 536, scroll bar from y 536 with its up arrow at y 542–546, bottom bar y 906–922 | pixel columns, split capture |
| Caret positions | upper bar "Ln: 1 Ch: 1", lower bar "Ln: 8 Ch: 1" | read from the split capture |
| Distance that makes a press a drag | 4 px | decision, the distance Rustide's other drags start at |

The panes in the capture are 476 px and 387 px high, bottom bars included, so the divider had been dragged or the
split made by dragging; the capture does not show a split in half.

## Edge cases

- **A document that is loading or failed to load** cannot be split: the commands fail and say so.
- **A text with one line, or an empty one,** splits like any other: both panes show the same line.
- **The navigation bar hidden** (the setting, or a language without one): there is no split button, Window > Split
  works, and the divider and the commands behave the same.
- **An editor with room for only a few lines** splits like any other, and its divider follows the pointer as everywhere
  else (observed, open question 12). A pane without room for its bottom bar shows the upper part of it.
- **Undo and Redo in one pane of a change made in the other** put the caret of the pane with the focus at the change,
  as they do in an editor that is one pane (inferred from the one undo history, SPLIT-010); the other pane's caret
  moves along with the text.
- **Text typed exactly where the other pane's caret stands** goes after that caret, which stays where it is (decision).
- **The other pane's caret inside text that is replaced** (a change from the disk, a replace in files, an undo): it
  moves to where the replaced text began; one beyond the new end of the text moves to the end.
- **A drag in the text of one pane** that reaches beyond its text area scrolls that pane and never selects in the
  other one.
- **Go To Definition, Go To Line, a navigation list's row and every other jump** move the caret of the pane with the
  focus and scroll only that pane.
- **Saving, closing and changes of the file outside** act on the one document; a change taken from the disk shows in
  both panes.
- **Ctrl with the wheel** over a pane zooms that pane and scrolls neither (SPLIT-022). Until 2026-12-23 it zoomed
  both. Movements of a touchpad that are less than a notch (EDITOR-044) add up for the pane they are made over, and
  never across the two panes (decision).
- **A press in a pane's zoom box** gives that pane the focus first (SPLIT-013), so a level typed there or chosen from
  its list always goes to the pane the box is in. That holds also when the other pane gets the focus meanwhile, as by
  a command of an agent (decision): the open list of a zoom box closes when its pane loses the focus, also when that
  pane goes with the split, and the keyboard, which the list had, is then in the text; and a level typed into a box
  that still has the keyboard when Enter is pressed zooms the pane of that box.
- **A level that is refused** (EDITOR-042: outside 20 to 400, or no whole number) changes the zoom of neither pane.
- **A peek view in a split editor whose panes have different zooms** (PEEK-020): its room is as many rows as the view
  takes at the zoom of the pane that shows it (PEEK-004). The other pane has no room for it (PEEK-021). When the split is removed and the other pane stays,
  the room becomes as many rows as the view takes at that pane's zoom.
- **A press on the split button or on the divider** leaves the keyboard focus where it is, as a press on a toolbar
  button does (observed for the divider, open question 11): typing goes on in the pane that has the focus. Without a drag
  it changes nothing, also where a pane has next to no height, as after `window.move-split` with a small `share`.

## Out of scope

- More than two panes, and Window > New Window (a second tab for the same document).
- The box about the symbol under the pointer (SYMINFO) over the pane without the focus: it shows over the pane with
  the focus only, until that pane is clicked.
- Keeping the split when a solution is closed and opened again.
- A double click on the divider, and other ways to remove the split that no source shows.
- The rest of the Window menu.

## Open questions

The answers marked **Observed 2026-12-23** were seen in Visual Studio 2022 on Windows, in a window of 1920 × 1040 px
(maximized) at 100% display scale unless a smaller window is named, with a sample solution of our own and a C# file of
344 lines. The editor stood at a zoom of 90% (the operator's own value, left as it was) and showed a row of reference
hints above every member, so a line with its hint took 27 px. In the maximized window the navigation bar's row lies at
y 93 to 114 of the captures, the text begins at y 115 and the editor ends at y 983. The captures named are kept in
`plan/inspiration/observer-2026-12-23/`.

1. Does the Window menu list Split and Remove Split at the same time, one of them disabled, or one in place of the
   other? A capture of the menu in both states would settle it, and the rows' place in the menu.
   **Observed 2026-12-23:** One in place of the other. The row is the second of the menu, below "New Window" and above
   a separator that is followed by "Float", "Dock" and "Auto Hide". While the editor is one pane it reads "Split" (the
   p is the access key); while it is split, the same row with the same icon reads "Remove Split". Neither has a
   shortcut beside it. Captures 2026-12-23-17-33-51.png (one pane) and 2026-12-23-17-47-54.png (split). This matches
   the decision in SPLIT-004.
2. Where does the new upper pane start: at the top of the document, as its caret at line 1 suggests, or at the lines
   the editor showed?
   **Observed 2026-12-23:** At the lines the editor showed, not at the top of the document. After Window > Split in an
   editor whose topmost line was line 134, cut off by the upper edge (caret on line 150), the new upper pane showed
   the text from line 135 on, and its position box said Ln: 134, Ch: 1: its caret is at the start of the topmost
   line of the view, also when only a sliver of that line is in view. The same in three more tries: topmost line 36,
   box Ln: 36, Ch: 1; topmost line 39, box Ln: 39, Ch: 1; topmost line 32 with one row of pixels in view, box Ln: 32,
   Ch: 1. The new pane's text stood 12 to 24 px higher than the editor's had: it lays out its rows of reference
   hints afresh, and they are drawn a moment later (inferred). Captures 2026-12-23-17-36-44.png (before, with the
   menu open), 2026-12-23-17-37-08.png and 2026-12-23-17-46-16.png.
   *Differs from SPLIT-005*, which starts the new pane at the beginning of the document with its caret at line 1,
   character 1. (The operator's capture, with Ln: 1, Ch: 1 in the upper bar, fits both if that editor stood at the
   start of its file.)
   The lower pane, the editor as it was, kept its first line too (2026-12-23-17-46-16.png), with one exception: where
   its caret's line would no longer be in view, because the pane is lower than the editor was, it scrolled just far
   enough for that line to be its last one (caret on line 150, which had been in the middle of the editor: the lower
   pane scrolled by 16 px and showed lines 135 to 150; in a low window, caret on line 40: lines 38 to 40 instead of
   36 to 40). SPLIT-005 says only that it keeps its scroll position.
3. Which keys go to the other pane in the operator's profile, where F6 and Shift+F6 build?
   **Observed 2026-12-23:** Not found. F6 in a split editor started a build of the solution, as the spec says: the
   status bar said that a build had started and the Output window slid into view with the focus. No row of the Window
   menu goes to the other pane. The keyboard page of the options was not opened, so the question stays open; a click
   into the other pane is the way that was seen to work (answer 13).
   Looked at again later the same day: the Window menu of a split editor has no such row (2026-12-23-23-03-01.png), and
   the keyboard page was left closed again.
4. Is the zoom one for both panes, or one per pane as the two zoom boxes could mean? *Answered (operator,
   2026-12-23):* one per pane (SPLIT-022).
5. Are collapsed regions one state for both panes, or one per pane?
   **Observed 2026-12-23:** One per pane. In a split editor with nothing collapsed, collapsing the second method in the
   lower pane left it expanded in the upper one, and collapsing the first method in the upper pane then left it expanded
   in the lower one. Captures 2026-12-23-23-01-34.png and 2026-12-23-23-01-37.png. When the split was removed, the
   remaining pane kept its own collapsed regions and the other pane's were gone (2026-12-23-23-01-50.png). A new pane
   begins with the regions collapsed that are collapsed in the editor it is split from (2026-12-23-23-02-15.png).
   *Differs from SPLIT-015*, in which the panes share which regions are collapsed.
6. Which pane stays after Window > Remove Split: the one with the focus, or always the same one?
   **Observed 2026-12-23:** The one with the focus. With the focus in the upper pane (first line 113, caret Ln: 120,
   Ch: 5; the lower pane at line 250), Remove Split left one pane with first line 113 and the caret at Ln: 120, Ch: 5.
   Captures 2026-12-23-17-51-47.png (before) and 2026-12-23-17-51-58.png (after). With the focus in the lower pane
   (first line 33, caret Ln: 40, Ch: 5; the upper pane's caret at Ln: 32, Ch: 1), it left first line 33 and the caret
   at Ln: 40, Ch: 5. Captures 2026-12-23-17-46-16.png (before; the divider was dragged upward in between) and
   2026-12-23-17-48-09.png (after). This matches the decision in SPLIT-018.
7. What does a double click on the divider do, and does the split button come back anywhere while the editor is
   split?
   **Observed 2026-12-23:** A double click on the divider removes the split. The pane with the focus stays, as with
   Remove Split (answer 6): with the focus in the upper pane (caret Ln: 1, Ch: 1) that pane was left, with its caret and
   its collapsed regions (2026-12-23-23-01-37.png before, 2026-12-23-23-01-50.png after); with the focus in the lower
   pane (caret Ln: 17, Ch: 39) the lower one was left with its caret (2026-12-23-23-02-15.png before,
   2026-12-23-23-02-18.png after). The spec names no double click on the divider (it is out of scope there).
   While the editor is split, no split button is shown anywhere: the upper pane's scroll bar takes its place in the
   navigation bar's row, and the lower pane has none. It is back as soon as the split is removed. This matches
   SPLIT-009.
8. The pointer shape over the split button and over the divider.
   **Observed 2026-12-23, for the divider:** The up-and-down resize shape, over a band 6 px high: y 533 to 538 where
   the upper pane's bottom bar ends at y 532 and the lower pane's text begins at y 539 (5 rows of #1F1F1F and one of
   #1E1E1E in the capture). Directly above it, over the upper pane's bottom bar, the pointer is the arrow; directly
   below it, over the lower pane's text, the text shape. In a window only 325 px high the band was the lower 5 px
   (y 176 to 180) of a divider drawn 6 px high, and the arrow reached one row into it.
   This matches SPLIT-016 and SPLIT-008. The split button was not looked at.
   **Observed 2026-12-23, for the split button:** The plain arrow, over the whole button and the scroll bar below it (x
   1436 to 1460 and y 90 to 120 were gone over pixel by pixel), although the button can be dragged down. The button
   brightens under the pointer (from #2E2E2E to #3D3D3D, its glyph from #D6D6D6 to #FAFAFA), and its tooltip shows after less than a second, below and right of the pointer.
   Capture 2026-12-23-23-00-43.png. A single click on the button did nothing (2026-12-23-23-02-02.png), which matches
   SPLIT-003.
9. With different zooms in the two panes, how high is the empty room of a peek view in the pane that does not show
   the view? *Answered 2026-12-29:* it has none (PEEK-021).
10. After Window > Split, which pane has the caret and the keyboard focus, and where does the divider stand?
    **Observed 2026-12-23:** The lower pane, the editor as it was. Its position box kept the caret (Ln: 150, Ch: 5),
    its caret was drawn, and the Down key pressed next moved that caret (Ln: 151) while the upper box stayed at
    Ln: 134, Ch: 1. This matches SPLIT-005.
    The divider is not put in the middle of the room below the navigation bar. The lower pane, with its bottom bar,
    got exactly half of the editor's height counted from the top of the navigation bar's row; the other half holds
    the navigation bar's row (22 px), the upper pane and the divider (6 px), so the upper pane is 28 px lower than the
    lower one (27 px where the height is odd). Measured three times: editor 891 px high, lower pane 445 px, upper
    pane 418 px (maximized window); 174 px, 87 px and 59 px (window 325 px high); 80 px, 40 px and 12 px (window
    231 px high). Captures
    2026-12-23-17-37-08.png, 2026-12-23-17-48-36.png and 2026-12-23-17-50-32.png.
    *Differs from SPLIT-004* in what the two halves are: it takes them from SPLIT-002, where both panes get the same
    height. The double click on the split button itself (SPLIT-002) was not tried.
    **Observed 2026-12-23, the double click on the split button:** The same as Window > Split, to the pixel: in the
    maximized window the upper pane with its bar took y 115 to 532 (418 px), the divider y 533 to 538, and the lower
    pane with its bar y 539 to 983 (445 px). The lower pane kept the caret (Ln: 16, Ch: 5) and the keyboard focus, and
    the upper pane's caret stood at Ln: 1, Ch: 1, the first line in view. In a second try the Down key, pressed three
    times, moved the lower caret from Ln: 17 to Ln: 20 and left the upper one where it was. Captures
    2026-12-23-23-01-18.png and 2026-12-23-23-02-59.png. *Differs from SPLIT-002*, where both panes get the
    same height; here the upper one is 27 px lower.
11. What does a press and release on the divider do when the pointer does not move?
    **Observed 2026-12-23:** Nothing. Captures taken before the press, while the button was held for 0.7 s and after
    the release are the same pixel for pixel, but for the caret's blinking; the divider gets no highlight while
    pressed. The pointer kept the resize shape throughout. The keyboard focus stayed in the pane that had it: the Down
    key afterwards moved that pane's caret. Seen in the maximized window and in windows 325 px and 231 px high.
    Captures 2026-12-23-17-38-35.png, 2026-12-23-17-38-37.png and 2026-12-23-17-38-38.png. This matches the edge case
    "A press on the split button or on the divider" and SPLIT-003's reading that a press without a drag does nothing.
12. A window so low that the editor has room for only a few lines: can the editor be split, and what does the divider
    do there?
    **Observed 2026-12-23:** It can always be split, and the divider behaves there as everywhere else.
    - Window 325 px high, the editor's text 135 px (5 lines with their hints): Window > Split was enabled and split
      it as in answer 10: upper pane 42 px of text and its bar of 17 px, divider, lower pane 70 px of text and its
      bar. Capture 2026-12-23-17-48-36.png.
    - Window 231 px high, the editor's text 41 px (one line and a half): Window > Split split it all the same. The
      upper pane then had no text at all, only the upper 12 px of its bottom bar, cut off; the lower pane had 23 px
      of text. Capture 2026-12-23-17-50-32.png.
    - A drag of the divider moved it exactly as far as the pointer moved, and it stayed there on release: 22 px down,
      then 60 px up, which left the upper pane 4 px of text above its bar; in the lowest window 15 px down. It never
      jumped to the middle and nothing stopped it. Captures 2026-12-23-17-49-43.png, 2026-12-23-17-49-46.png and
      2026-12-23-17-50-55.png.
    - A mere press did nothing (answer 11).
    *Differs from SPLIT-016*, which keeps each pane at a least height of 48 px during a drag, *and from the edge case
    "An editor too low for two panes of the least height"*, in which a drag puts the divider in the middle: the
    product has no least height (see also answer 14).
13. A context menu is open in one pane: what does a key that would move the focus, or any other shortcut, do, and
    what does a click in the other pane do?
    **Observed 2026-12-23:** While the context menu is open, the keys go to the menu and no shortcut runs, so the
    focus cannot be moved to the other pane by the keyboard. F6, which in this profile builds (answer 3), did
    nothing: the menu stayed open and no build started. Ctrl+G did nothing either (no Go To Line box), and Esc then
    closed the menu. The menu is as tall as it needs and lies over both panes and the divider where it does not fit
    in one. A click in the text of the other pane closed the menu and in the same click put that pane's caret where
    the pointer was and gave it the focus. Captures 2026-12-23-17-40-07.png (menu opened in the lower pane),
    2026-12-23-17-40-15.png (after F6), 2026-12-23-17-40-42.png (after the click in the upper pane) and
    2026-12-23-17-40-59.png (after Ctrl+G with a menu of the upper pane).
    SPLIT-015 says the menu belongs to the pane with the focus; what happens to it when a command moves the focus
    meanwhile, as an agent's command can, has no counterpart in the product for a person.
14. Dragging the divider to the top edge and to the bottom edge: how far does it go, when is the split removed, which
    pane stays, and with which scroll position and caret?
    **Observed 2026-12-23:**
    - **No least height.** The divider follows the pointer all the way, and the panes are resized while the button
      is held. A pane that gets lower loses its text first and then its bottom bar from the top. Released with 16 px
      of text left in the upper pane, with only its bottom bar left, and with only 5 px of that bar left, the split
      stayed as it was dropped each time. Captures 2026-12-23-17-46-22.png, 2026-12-23-17-46-56.png and
      2026-12-23-17-47-24.png.
    - **A pane that is squeezed keeps its caret in view**: it scrolls so that the caret's line stays its last line
      (upper pane with the caret on line 39 and the divider dragged up: lines 34 to 39; lower pane with the caret on
      line 248 and the divider dragged down: lines 243 to 248). The other pane keeps its first line and shows more
      lines at the end where the divider frees them. Captures 2026-12-23-17-42-34.png and 2026-12-23-17-44-21.png.
    - **At the top** the divider goes on above the text: with the pointer in the navigation bar's row, the divider
      and the lower pane lay over that row (divider at y 98 to 102, pointer at y 100). Capture
      2026-12-23-17-42-39.png. **At the bottom** it stops at the editor's lower edge (y 978 to 983) while the pointer
      is further down. Capture 2026-12-23-17-44-32.png.
    - **The split is removed** when the button is released there, where one pane has no height left. The split
      button is back in the navigation bar's row afterwards.
    - **The pane that had the focus stays, at either edge**, the same as with Remove Split (answer 6):

      | Focus in | Dragged to | What was left |
      |---|---|---|
      | upper pane (first line 33, caret Ln: 39, Ch: 33) | top | caret Ln: 39, Ch: 33; first line 39 |
      | lower pane (first line 242, caret Ln: 248, Ch: 33) | top | caret Ln: 248, Ch: 33; first line 242 |
      | lower pane (caret Ln: 248, Ch: 33) | bottom | caret Ln: 248, Ch: 33; first line 248 |
      | upper pane (first line 33, caret Ln: 40, Ch: 5) | bottom | caret Ln: 40, Ch: 5; first line 33 |

      Where the pane with the focus is the one that was squeezed away (rows 1 and 3), the line of its caret is the
      first line of the editor afterwards, which follows from the squeezing above; where it is the other pane, its
      lines and its caret are as they were. The other pane's caret and place are gone.
      Captures 2026-12-23-17-42-01.png and 2026-12-23-17-42-40.png (row 1), 2026-12-23-17-43-40.png and
      2026-12-23-17-43-55.png (row 2), 2026-12-23-17-44-18.png and 2026-12-23-17-44-35.png (row 3),
      2026-12-23-17-45-33.png and 2026-12-23-17-45-42.png (row 4).
    *Differs from SPLIT-017*, in which a drag to the top always leaves the lower pane and a drag to the bottom the
    upper one, and in which the split goes as soon as a pane would be lower than the least height; *and from
    SPLIT-016* (the least height, as in answer 12).
15. Is there a split side by side with a button at the horizontal scroll bar in the product, and if so, where is the button,
    which side is the new pane, and what does the navigation bar show at its right end? Not observed; SPLIT-027 to
    SPLIT-030 are decisions.
16. Which items does the bottom bar of a narrow editor leave out first? Not observed; SPLIT-037 is a decision.
