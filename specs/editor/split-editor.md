# Split editor

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: the operator's captures of 2026-12-22, read by an agent session; revised on 2026-12-23 by an agent session
from the operator's answer to open question 4, that each pane has its own zoom
Sources: three operator-provided captures of the text editor (not kept in the repository): the editor in one pane with the
split button, the pointer on that button with its tooltip, and the editor split in two panes;
https://learn.microsoft.com/en-us/visualstudio/ide/customizing-window-layouts-in-visual-studio (page dated 2026-10-30,
"Split windows"); https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page
dated 2026-10-15, "Window: global shortcuts")

## Summary

A text editor can be split into two panes, one above the other, that show the same document. A user reaches for it to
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
- **SPLIT-002** — **A double click** on the split button splits the editor in half (capture: the tooltip): both panes
  get the same height (decision on what the halves are: the room below the navigation bar without the divider, each
  half with its own bottom bar).
- **SPLIT-003** — **Dragging the button down** splits the editor where the pointer is let go (capture: the tooltip says
  to drag down). As soon as the pointer has moved 4 px up or down with the button held, the editor is split and the
  divider follows the pointer until the button is released (inferred). Released where one of the panes would be lower
  than the least height (SPLIT-016), the editor is one pane again, as it was before the press (decision). A press that
  is released without a drag, and so a single click, does nothing (inferred: the tooltip names only the two gestures).
- **SPLIT-004** — **Window > Split** splits the active document's editor in half (public documentation; that it is in
  half is inferred from the button). The command is `window.split-editor`, labelled "Split". It has no shortcut (the
  documentation lists none). The row is enabled while the active document is a text editor whose text is open and that
  is one pane. While the editor is split, the menu lists Remove Split (SPLIT-018) in its place (decision: the
  documentation names both rows and does not say whether both are listed at once; open question 1). The row works
  with the navigation bar hidden too.
- **SPLIT-005** — **What a split makes.** The new pane is the upper one. It starts at the beginning of the document,
  with its caret at line 1, character 1 (capture: the upper pane's bottom bar says Ln: 1, Ch: 1 while the lower one
  holds the caret the editor had; that it also starts scrolled to the top is inferred, open question 2). The editor as
  it was becomes the lower pane: it keeps its scroll position, its carets and selections, and the keyboard focus
  (inferred from the same capture, in which the lower pane shows the lines the unsplit editor showed and has the
  focus).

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
  background, 19 px wide, with its up arrow there (capture). In Rustide that place shows the scroll bar's track; the
  arrow is drawn once the editor's scroll bars draw theirs (EDITOR-036), and the scroll bar's thumb and marks stay
  beside the pane's text (decision, 5 px less of track than captured). With the navigation bar hidden nothing changes
  above the upper pane.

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
  completion list, the box about a symbol, the context menu and the box in the upper right corner (Quick Find).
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
- **SPLIT-023** — **The zoom of a new pane** (decision; the operator did not say, open question 9). When the editor is
  split, the new upper pane (SPLIT-005) starts at the level of the pane it was split from: the editor as it was,
  which keeps that level as the lower pane. The reason: a split then changes the size of nothing on the screen, and
  someone who enlarged the text to read it gets a second pane they can read as well. The other choice, 100% as in a
  newly opened document (EDITOR-043), would shrink or enlarge half of the editor at the moment of the split.
- **SPLIT-024** — **The zoom after the split is removed** (decision; the operator did not say, open question 10). The
  pane that stays (SPLIT-017, SPLIT-018) keeps its level, as it keeps its carets, selections and scroll position, and
  the other pane's level is forgotten with them. The reason: the text that stays on the screen stays as large as it
  is, and the level follows the rule of everything else that a pane has of its own.

### Moving the divider and removing the split

- **SPLIT-016** — **Dragging the divider** moves it, and the panes take the room above and below it (inferred). Over the
  divider the pointer is the up-and-down resize shape (inferred, as over a splitter between docked panes). Each step
  of the drag runs `window.move-split`. Neither pane gets lower than the least height of a pane, 48 px (decision):
  between the least heights the divider follows the pointer, beyond them it stays. Esc during the drag ends it as a
  release there does (DOCK-059).
- **SPLIT-017** — **A drag that ends at an edge removes the split** (decision): released where the upper pane would be
  lower than the least height, the lower pane stays and fills the editor; released where the lower pane would be, the
  upper pane stays.
- **SPLIT-018** — **Window > Remove Split** makes the editor one pane again (public documentation). The command is
  `window.remove-split`, labelled "Remove Split", listed while the active document's editor is split (SPLIT-004). The
  pane with the focus stays, with its carets, selections and scroll position; the other pane's are forgotten
  (decision; open question 6). Nothing of the text or the undo history changes.
- **SPLIT-019** — **The split belongs to the open document.** Each document is split or not on its own; switching tabs
  keeps it. Closing the document forgets the split, and a document opens as one pane (decision). The split is not
  stored with the window layout.

### Automation

- **SPLIT-020** — **Commands** (AGENTS.md rules 22 and 61). Every gesture above runs one of these, and each works
  headless and through MCP. All take an optional `path`, the document to act on, the active one when left out. None
  needs a permission: they change what is shown only, and each can be taken back (ADR 0006).

  | Command | Label | Arguments | Does |
  |---|---|---|---|
  | `window.split-editor` | Split | `share`, optional | splits the editor; the upper pane gets `share` of the height, half when left out |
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
  view (`selection`, `selections`, `caret`, `firstVisibleLine`) are those of the pane with the focus. *Revised
  (2026-12-23):* each pane has its zoom too (SPLIT-025).
- **SPLIT-025** — **State of the zoom** (AGENTS.md rule 61; it follows from SPLIT-022). Each pane in `panes`
  (SPLIT-021) has `zoomPercent`, its level in percent. The document's `zoomPercent` (EDITOR-085) is that of the pane
  with the focus, like the document's other fields about the view. The zoom commands have the arguments they had,
  none of which names a pane: an agent zooms the other pane by giving it the focus first (SPLIT-014), as it does to
  type there.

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
| Least height of a pane | 48 px | decision, not measured |
| Distance that makes a press a drag | 4 px | decision, the distance Rustide's other drags start at |

The panes in the capture are 476 px and 387 px high, bottom bars included, so the divider had been dragged or the
split made by dragging; the capture does not show a split in half.

## Edge cases

- **A document that is loading or failed to load** cannot be split: the commands fail and say so.
- **A text with one line, or an empty one,** splits like any other: both panes show the same line.
- **The navigation bar hidden** (the setting, or a language without one): there is no split button, Window > Split
  works, and the divider and the commands behave the same.
- **An editor too low for two panes of the least height:** the split is made all the same, and each pane is as high as
  its part of the room; the least height only limits a drag, which there puts the divider in the middle.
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
  its list always goes to the pane the box is in.
- **A level that is refused** (EDITOR-042: outside 20 to 400, or no whole number) changes the zoom of neither pane.
- **A peek view in a split editor whose panes have different zooms** (PEEK-020): its room is as many rows as the view
  takes at the zoom of the pane that shows it (PEEK-004). The other pane shows the same rows empty (PEEK-021), as
  high as its own zoom makes them (decision; open question 11). When the split is removed and the other pane stays,
  the room becomes as many rows as the view takes at that pane's zoom.
- **A press on the split button or on the divider** leaves the keyboard focus where it is, as a press on a toolbar
  button does (decision): typing goes on in the pane that has the focus.

## Out of scope

- Splitting side by side, more than two panes, and Window > New Window (a second tab for the same document).
- The up and down arrows of the editor's scroll bars (EDITOR-036), and with them the arrow in the navigation bar's
  row (SPLIT-009).
- The box about the symbol under the pointer (SYMINFO) over the pane without the focus: it shows over the pane with
  the focus only, until that pane is clicked.
- Keeping the split when a solution is closed and opened again.
- A double click on the divider, and other ways to remove the split that no source shows.
- The rest of the Window menu.

## Open questions

1. Does the Window menu list Split and Remove Split at the same time, one of them disabled, or one in place of the
   other? A capture of the menu in both states would settle it, and the rows' place in the menu.
2. Where does the new upper pane start: at the top of the document, as its caret at line 1 suggests, or at the lines
   the editor showed?
3. Which keys go to the other pane in the operator's profile, where F6 and Shift+F6 build?
4. Is the zoom one for both panes, or one per pane as the two zoom boxes could mean? *Answered (operator,
   2026-12-23):* one per pane (SPLIT-022).
5. Are collapsed regions one state for both panes, or one per pane?
6. Which pane stays after Window > Remove Split: the one with the focus, or always the same one?
7. What does a double click on the divider do, and does the split button come back anywhere while the editor is
   split?
8. The pointer shape over the split button and over the divider.
9. Which zoom does the new upper pane start with when the editor is split: that of the editor as it was, as here
   (SPLIT-023), or 100%?
10. Which zoom remains when the split is removed: that of the pane that stays, as here (SPLIT-024), or the one the
    editor had before it was split?
11. With different zooms in the two panes, how high is the empty room of a peek view in the pane that does not show
    the view: the same rows, as here, or the same height in pixels, which would take rows of its own for each pane?
