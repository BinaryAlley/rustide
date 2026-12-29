# Navigation history

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: three operator-provided captures of the product's toolbar (not kept in the repository): the toolbar's left end
at rest, the same with the pointer over Navigate Backward and its tooltip open, and the same with Navigate Backward's
drop-down list open;
https://learn.microsoft.com/en-us/visualstudio/ide/navigating-code (page dated 2026-10-08: the two commands, their
keys, "the last 20 locations");
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-move-around-in-the-visual-studio-ide (page dated
2026-10-15: back and forward through files like a browser's history; both commands are also on the View menu);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page dated
2026-10-15: Ctrl+- and Ctrl+Shift+- under the global View shortcuts);
https://learn.microsoft.com/en-us/archive/blogs/zainnab/navigate-backward-and-navigate-forward (2010, an older version
of the product: which actions record a location, and, in a reply by the article's author, that closing a file removes
its locations)

## Summary

The navigation history remembers the places in the code where the user has been working: the place left and the
place reached each time the caret jumps far, or another document is opened or brought to the front. **Navigate
Backward** (Ctrl+-) returns to the previous place, even in another document, and **Navigate Forward** (Ctrl+Shift+-)
goes the other way again, like a web browser's back and forward buttons. A user reaches for them after jumping
somewhere to look at something (another file, the top of the file, a line far away) and wanting to get back. The two
commands are the first two buttons of the main toolbar (MAINWIN-013), and Navigate Backward has a drop-down list of
the remembered places, from which the user can jump several steps back at once. Both are also on the View menu
(MENUBAR-024, rows 27 and 28).

Each requirement names its source: **capture**, **public documentation**, **operator**, or **inferred** (a reading of
the evidence that a capture or the operator should confirm). The 2010 article describes an older version of the
product; its rules are taken as still valid where nothing newer contradicts them, which is itself inferred.

The captures are crops of the main window at the scale of the whole-window capture in
[main-window.md](main-window.md) (100% display scaling, inferred there): the toolbar grip's dots are 2 px apart and
17 px tall, and the menu font's capital letters are 9 px tall, as in that capture. Positions below are main window
coordinates (x from the window's left edge, y from the top of the menu row, as in MAINWIN-003), recovered from the
grip, which sits at x 12–16, y 37–53 there. The file names, line text and repository name in the list capture are
the operator's and are not repeated here; Customer.cs, Order.cs and the like stand in for them.

General toolbar button states (pointer over a button, a drop-down open, split buttons, tooltips) were seen on these
buttons first and are specified for every toolbar button in [main-window.md](main-window.md) (MAINWIN-039 to
MAINWIN-043). Colors are in [../theme/dark.md](../theme/dark.md) (THEMEDARK-103 to THEMEDARK-107).

## Requirements

### Toolbar buttons

- **NAVHIST-001** — The main toolbar's first group, right after the grip, holds two buttons: **Navigate Backward**
  with a drop-down part, then **Navigate Forward** without one; a separator follows them (capture; MAINWIN-013).
  Navigate Backward is a split button (MAINWIN-040): a 22 px glyph part and, to its right, a narrower part with the
  small downward arrow. Navigate Forward is an ordinary 22 px button directly after it (capture).
- **NAVHIST-002** — **Navigate Backward glyph**: a thin blue ring, about 13 px across, with an arrow inside it
  pointing left: a short horizontal shaft through the ring's middle and an open arrowhead of two short diagonal
  strokes at its left end. The ring's inside is tinted faintly with the same blue, so the disc reads a little bluer
  than the toolbar around it (capture; colors THEMEDARK-106). **Navigate Forward glyph**: the same drawing mirrored,
  the arrow pointing right (capture). Both are 16 px glyphs, centered in their part of the button (capture). Rustide
  draws its own glyphs for this metaphor (AGENTS.md rule 16); see Icons.
- **NAVHIST-003** — **States.** Navigate Backward is enabled when there is a place to go back to (NAVHIST-030), and
  Navigate Forward when there is a place to go forward to; otherwise each is disabled (capture: Navigate Forward
  disabled while Backward is enabled, both in the toolbar and in the View menu capture of MENUBAR-024; the rule is
  inferred). A disabled button draws its whole glyph, ring, tint and arrow, in dark grays and does not react to the
  pointer (capture for the colors, THEMEDARK-107; not reacting is inferred). The drop-down part of Navigate Backward
  is enabled and disabled together with its glyph part (inferred).
- **NAVHIST-004** — **Pointer over a button** (capture, pointer over the glyph part of Navigate Backward): the whole
  split button, both parts, gets the hover fill and a 1 px border, with a 1 px divider line between the two parts
  (MAINWIN-040, THEMEDARK-103). The glyph's blue reads slightly lighter on the hover fill (THEMEDARK-106). With the
  pointer over the drop-down part, the button looks the same (inferred).
- **NAVHIST-005** — Clicking the glyph part of Navigate Backward, or the Navigate Forward button, runs that command
  (NAVHIST-030, NAVHIST-031). Clicking the drop-down part opens the history list (NAVHIST-010) (inferred from the
  split button).
- **NAVHIST-006** — **Tooltips.** Resting the pointer on Navigate Backward shows the tooltip "Navigate Backward
  (Ctrl+-)" (capture); on Navigate Forward, "Navigate Forward (Ctrl+Shift+-)" (inferred from the same pattern and the
  View menu's shortcut column). The tooltip is the command's label followed by its current shortcut in parentheses,
  like the Solution Explorer toolbar's tooltips (SETOOL-005); these labels are short UI labels and may match the
  product (AGENTS.md rule 15). The tooltip of the drop-down part is the same as the glyph part's (inferred). The
  tooltip's look is MAINWIN-042.

### History list

- **NAVHIST-010** — Clicking Navigate Backward's drop-down part opens a list of remembered places under the button
  (capture). The button takes the open drop-down style while the list is open (MAINWIN-041). The list is the same
  control as the menu strip's drop-down menus and the context menus (CTXMENU-001 to CTXMENU-008, MENUBAR measurements):
  1 px border, menu fill, 4 px shadow along its right and bottom edges, 22 px rows, 2 px padding above the first row
  and below the last, labels starting 35 px from the left border, as wide as its widest row needs (capture: all of
  these match). Its top border runs along the button's bottom edge, and its left border is 1 px right of the button's
  left edge (capture).
- **NAVHIST-011** — The list shows the whole history, newest place first. The current place (NAVHIST-021) carries a
  check mark in the icon column: a small light gray tick, 8 × 8 px, in the menu's label color (capture). Above it come
  the places Navigate Forward would visit, the farthest first, so the row right above the checked one is where one
  Navigate Forward goes; below it come the places Navigate Backward would visit, the most recent first, so the row
  right below the checked one is where one Navigate Backward goes and the last row is the oldest place (capture
  2026-12-18-12-51-18, taken by the operator after two Navigate Backward: the check is on the third row, with two rows
  above it). When nothing is ahead, the checked row is the first (capture). No row has an icon (capture).
- **NAVHIST-012** — **Row text** (capture, 16 rows): for a place in a document, the document's name as its tab shows
  it, without the unsaved-changes "*" (DOCWELL-009, inferred), then ": ", then a detail. The detail is the text of the
  place's line from the place to the line's end, with white space trimmed from both ends, for example
  `Customer.cs: _orders = new();` for a caret placed on the field name of a line `private readonly List<Order> _orders
  = new();` (inferred: every captured detail with code is a line's end part, cut on the left at a name, never in the
  middle of a word). When that text is empty, as on an empty line or with the place at the line's end, the detail is
  "Line: " and the line's number, counted from 1, for example `Customer.cs: Line: 20` (capture for the form; the
  condition is inferred). A detail longer than 80 characters is cut there and ends with "..." (inferred; the longest
  captured detail is about 60 characters and is not cut). For a place in a tool window (NAVHIST-024) the row is just
  the tool window's title (capture: a source control tool window's title, the window's name, " - " and the
  repository's name).
- **NAVHIST-013** — Choosing a row goes straight to that place, like pressing Navigate Backward as many times as the
  row is below the checked row, or Navigate Forward as many times as it is above it; the places passed over stay in
  the history on their side (inferred). Choosing the checked row returns the caret to the current place (inferred). The list closes when a row is chosen, on
  Esc, and on a click outside it (inferred, as for menus). The pointer over a row highlights it as in a menu
  (THEMEDARK-048), and Up, Down and Enter move the highlight and choose, as in menus (inferred).

### Keyboard and menu

- **NAVHIST-015** — Ctrl+- (Control with the minus key of the main keyboard row) runs Navigate Backward, and
  Ctrl+Shift+- runs Navigate Forward (public documentation, capture of the tooltip, MENUBAR-024). Both keys work
  wherever the keyboard focus is in the main window, also in a tool window (public documentation: global shortcuts).
  Ctrl with the minus key of the numeric keypad is not bound (inferred).
- **NAVHIST-016** — The View menu holds both commands with these shortcuts and the same glyphs, after Full Screen and
  All Windows (MENUBAR-024, rows 27 and 28; public documentation). Their rows are enabled and disabled as the toolbar
  buttons are (NAVHIST-003, inferred; the View menu capture shows Navigate Forward disabled).

### What records a place

A **place** is a document and a caret position in it (line and column), or a tool window that takes part
(NAVHIST-024). The history is a list of places with one of them current.

- **NAVHIST-020** — A **jump** records places. A jump is any of the following (public documentation unless marked):
  - a single caret movement that ends 11 or more lines away from the line where the caret was: a click in the text, a
    Page Up or Page Down, Ctrl+Home, Ctrl+End, Ctrl+Page Up or Ctrl+Page Down (EDITOR-052 to EDITOR-054), and later
    Go To Line (the documentation names a click and Go To Line, and says "a single command" that moves "more than
    several lines away"; the list of keys is inferred from that). Moves of fewer lines, and a run of arrow key presses
    however far it goes, are not jumps (inferred from "a single command");
  - opening a document, or activating another open document, even when nothing is then edited or scrolled in it
    (operator, 2026-12-18): clicking its tab, Ctrl+Tab and the other
    document switching keys (EDITOR-082 to EDITOR-084), the tab list (DOCWELL-016), File > Open > File...
    (EDITOR-079), or opening a file from Solution Explorer. The place left in the old document and the place reached
    in the new one are both recorded (public documentation: "Opening a file drops a go-back marker wherever the cursor
    was on the old file and drops another on the opened file"; activating an already open document counts, operator);
  - an edit (typing, deleting, pasting) at a place 11 or more lines away from the current place in the same document,
    or in another document than the current place's: the place of the edit is recorded (public documentation: "if you
    edit in a particular location that is not adjacent to the last place you edited", and Backspace after moving to a
    new location; the 11-line distance is inferred from the click rule);
  - each later feature that moves the caret to a found or chosen place: Find, Go To Definition, Find All References,
    choosing an entry in the Error List, and so on (public documentation names a search; the others are inferred).
    Those features record places through this history and are specified with them.
- **NAVHIST-021** — On a jump from place A to place B (inferred, so that Navigate Backward returns exactly to where
  the user left):
  1. If the caret has moved since the current place was recorded, A replaces the current place when both are in the
     same document and fewer than 11 lines apart; otherwise A is added after it as a place of its own.
  2. Every place Navigate Forward could still reach is dropped.
  3. B is added and becomes the current place.

  A place equal to the current one (same document, same line) is not added again (inferred). Two different places in
  the same document are two rows (capture). A tool window place left by a jump is updated to the tool window's
  current selection rather than added again, so opening a file from a tool window gives exactly the two places of
  NAVHIST-024 (inferred). The place of an edit is where the caret stands after it (inferred).
- **NAVHIST-022** — Navigating with Navigate Backward, Navigate Forward or the list records nothing; it only moves
  through the places already recorded (inferred).
- **NAVHIST-023** — A place follows the edits made to its document: text inserted or deleted above it moves it, so it
  stays on the same code (inferred; AGENTS.md rule 25). When the text around a place is deleted, the place moves to
  where the deletion was (inferred). Only the main caret counts when there are several carets (inferred). A change that a
  feature makes without the user going anywhere, such as Replace All, moves the places but records none (decision).
- **NAVHIST-024** — Activating a tool window (clicking into it, or its keyboard shortcut) records a place for it,
  as activating a document's tab does (operator, 2026-12-18; captures: a source control tool window appears as every
  other row, between rows for documents). Solution Explorer takes part like any other tool window. The place
  remembers what was selected in the tool window, such as Solution Explorer's selected node; going back to it
  activates the tool window again and selects that item again if it still exists (operator: the place is "the panel
  itself with the selected file"). Its row shows the tool window's title (capture). Opening a file from a tool window,
  as from Solution Explorer or the source control window, records two places: the tool window with the item selected
  there, then the opened document at its caret's line (operator). A file that is only shown in the preview tab because it
  is selected (SETOOL-014) is no place: the focus stays in the tree, which is the place that is recorded (decision). Rustide's other
  current tool windows do not take part until their specs say so.

### Moving backward and forward

- **NAVHIST-030** — **Navigate Backward** makes the previous place current and goes to it: if the caret has moved
  since the current place was recorded, the current place is first updated to the caret's position, so that Navigate
  Forward returns there (inferred). Going to a place in a document brings that document to the front (showing its
  tab if overflow hid it, as choosing it from the tab list does, DOCWELL-033), gives it the keyboard focus, puts a
  single caret at the place with no selection, expands a collapsed region that hides it, and scrolls the view only
  when the place is outside it, so that the place's line is in view (inferred). The command is disabled when the
  current place is the oldest one, or the history is empty (inferred).
- **NAVHIST-031** — **Navigate Forward** makes the next place current and goes to it in the same way, including
  first updating the current place to the caret's position when the caret has moved (inferred). It is disabled
  when the current place is the newest one (inferred; capture: disabled after the user had only moved on, never back).
- **NAVHIST-033** — With no place to go to, Navigate Backward and Navigate Forward are simply disabled, as in the
  product (operator, 2026-12-18): their buttons and View menu rows are drawn disabled, and their shortcuts and the
  mouse side buttons do nothing, with no message anywhere (not in the status bar either). Only an agent running the
  command through automation gets a result saying it did not run (AGENTS.md rule 30), so it is not taken for success.
- **NAVHIST-032** — Navigating is not an edit: it does not change the text, is not on the undo stack and does not mark
  a document as changed (inferred).

### Limits, closed documents and the solution

- **NAVHIST-035** — The history has no limit on its number of places (operator, 2026-12-18: a place is small, and
  thousands of them cost nothing; Rustide departs here from the product's documented 20). Recording, going back and
  forward, and closing a document stay as cheap with thousands of places as with a few (NAVHIST-042). The list
  (NAVHIST-010) is never taller than the screen below the button allows: past that it scrolls like a long menu, with
  the checked row in view when it opens, and only its visible rows are drawn (inferred).
- **NAVHIST-036** — Closing a document removes all of its places from the history (public documentation, the 2010
  article's author: "all the go back markers in a file are removed when the file is closed"). If the current place was
  one of them, the newest remaining place before it becomes current, or, when none is left before it, the oldest
  remaining one (inferred). Two places left next to each other that are equal (NAVHIST-021) become one (inferred).
  Bringing the next document to the front after a close is not a jump (inferred).
- **NAVHIST-037** — Closing the solution or opening another one empties the history (inferred). The history is not
  kept from one run of Rustide to the next (inferred). With an empty history both buttons are disabled (inferred).
- **NAVHIST-038** — A document that is renamed or moved keeps its places (inferred).

- **NAVHIST-039** — The mouse's back and forward side buttons run Navigate Backward and Navigate Forward, anywhere in
  the main window (operator, 2026-12-18).

### The last edit

Go To Last Edit Location is a row of Edit > Go To (MENUBAR-031, observed with its shortcut). The public documentation does
not say more about it, so what follows are decisions of 2026-12-29.

- **NAVHIST-043** — `edit.go-to-last-edit-location` (Ctrl+Shift+Backspace) brings the document that was edited last to the
  front and puts the caret where it stood after that edit, shown as NAVHIST-030 shows a place. An edit is what NAVHIST-020
  calls one: a change made in the active document. A change that a feature makes elsewhere is none.
- **NAVHIST-044** — The place follows later changes of the text and a new name of the document, as other places do
  (NAVHIST-023, NAVHIST-038). It is forgotten when the document or the solution closes (NAVHIST-036, NAVHIST-037). Without
  one the command is disabled.
- **NAVHIST-045** — Going there is a jump: Navigate Backward returns to where the user was. The place stays the last edit,
  so that the command can be used again. The state of NAVHIST-041 has it as `lastEdit`, with the path and the line, or null.

### Automation

- **NAVHIST-040** — Navigate Backward, Navigate Forward and going to a given row of the list are commands that also
  work headless and through MCP, with the same effects as the buttons and keys; opening and closing the list is a
  command too (AGENTS.md rules 22, 61 and 62; not an observation). The commands' ids are Rustide's own.
- **NAVHIST-041** — The history can be read as state: its places in order, each with its document (or tool window),
  line, column and row text (NAVHIST-012), which one is current, and whether Navigate Backward and Navigate Forward
  are enabled (AGENTS.md rule 61; not an observation).
- **NAVHIST-042** — Recording a place costs no more than storing it: it never waits on the language host, files or
  anything outside the frontend, and does not slow typing or caret movement (AGENTS.md rules 24 and 46; not an
  observation). The row text (NAVHIST-012) is read from the document when the list opens (inferred).

## Icons

Rustide draws its own glyphs (AGENTS.md rule 16). The metaphor and colors may match; the drawing must be our own and
SHOULD differ in its details.

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Navigate Backward | A thin blue ring about 13 px across with a faint blue tint inside, and a left-pointing arrow: a 7 px horizontal shaft and an open arrowhead of two 1 px diagonals, 7 px tall. | A blue ring with a left-pointing arrow, our own proportions, for example a solid triangular arrowhead and a shorter shaft, keeping the faint blue tint inside the ring. 16 px box at 100%, exported at every supported scale. |
| Navigate Forward | The same, mirrored. | Our Navigate Backward glyph mirrored. |
| Disabled state | The same drawing in dark grays (THEMEDARK-107). | Drawn by Rustide from the enabled glyph in the disabled colors, or exported as its own image, as the toolbar's other disabled glyphs are. |
| History list check mark | A small light gray tick, 8 × 8 px. | The menu control's own check mark, if it has one; otherwise our own tick. |

The View menu rows (MENUBAR-024, rows 27 and 28) use the same glyphs.

## Measurements

Main window coordinates (see Summary). Sizes are image pixels at 100% display scaling (inferred). Colors are
single-pixel samples (System.Drawing GetPixel) of the PNG captures; text uses subpixel antialiasing, so text colors
are the brightest (or, on a light fill, darkest) sample.

| Item | Value | How measured |
|---|---|---|
| Toolbar row | y 34–57 (24 px), as MAINWIN-003 | hover and open button boxes span it exactly |
| Grip | dots at x 12, 14, 16 | pixel columns |
| Navigate Backward split button | x 20–54 (35 px) × 24 px, 3 px after the grip's last dot column | hover box border |
| Glyph part | x 20–42 including the left border (22 px inside) | hover box, divider |
| Divider between the parts | 1 px at x 43, from 1 px below the top border to 1 px above the bottom border | pixel column |
| Drop-down part | x 44–54 including the right border (10 px inside) | hover box, divider |
| Drop-down arrow | 6 × 3 px at x 46–51, y 45–47: rows of 6, 4 and 2 px, the outer pixels of the top two rows half-tone | pixel rows |
| Navigate Backward ring | x 25–37, y 39–51 (13 × 13 px), about 1 px stroke, antialiased | pixel extents |
| Backward arrow | shaft y 45, x 28–34 (7 px); arrowhead tip at x 28, its two strokes rising and falling 3 px to x 31 | pixel extents |
| Navigate Forward button | x 55–76 (22 px), right after the split button, no drop-down part | glyph center x 65 |
| Navigate Forward ring | x 59–71, y 39–51 | pixel extents |
| Separator after the group | 1 px at x 80, 20 px tall (y 36–55), #3D3D3D | pixel column |
| Hover state | fill #3D3D3D, border #707070 1 px, divider #666666 | pixel sample |
| Open drop-down state | fill #2E2E2E, border #707070 on top, left and right; no divider; bottom edge is the list's top border | pixel sample |
| Glyph blue | brightest #51B4FF at rest on #1F1F1F, #69BEFF on the hover fill, #5DB9FF on the open fill | pixel sample, fully covered shaft pixels |
| Ring's inner tint | #242E35 on #1F1F1F, #414A50 on #3D3D3D, #323B42 on #2E2E2E (about 10% of the glyph blue, inferred from the three) | pixel sample |
| Disabled glyph | ring and arrow brightest #3E3E3E, inner tint #222222, on #1F1F1F | pixel sample |
| Tooltip | x 25–182, y 62–86 in window terms (158 × 25 px including a 1 px border): its top 4 px below the toolbar row, its left edge 5 px right of the button's | pixel row and column |
| Tooltip colors | fill #F1F2F7, border #767676, text darkest sample #575757 | pixel sample |
| Tooltip text | ink 7 px from the left inner edge and 7 px from the right; capitals 9 px tall, their tops 7 px below the inner top edge | glyph extents |
| History list | x 21–643 (623 px for these rows), y 57–414 (358 px) including the border; 16 rows | pixel row and column |
| List padding | 2 px above the first row and below the last | rows × 22 = 352 of 356 inner px |
| List row height | 22 px | text row pitch |
| List border, fill | #424242, #2E2E2E (THEMEDARK-021, THEMEDARK-020) | pixel sample |
| List shadow | bottom #151515, #171717, #1A1A1A, #1D1D1D outward; right #191919, #1B1B1B, then a lighter area | pixel row and column |
| Check mark | 8 × 8 px, x 32–39, 11 px right of the list's left border, centered on the row; #D6D6D6 | pixel extents |
| Row label | starts 35 px right of the list's left border; #D6D6D6 brightest | glyph extents, pixel sample |
| List right padding | 59 px from the end of the widest row's text to the right border (the menu's empty shortcut column, 38 px, plus its 20 px right padding, MENUBAR measurements) | glyph extents |
| History limit | none | operator, 2026-12-18 (the product keeps 20, per its public documentation) |
| Jump distance | 11 lines or more | public documentation (2010 article) |

## Edge cases

- **Empty history** (just started, nothing opened): both buttons and both View menu rows are disabled (inferred).
- **One place only** (one document opened, nothing else), or the oldest place current after going back: Navigate
  Backward and its drop-down part are disabled, so the list cannot be opened (NAVHIST-003, inferred).
- **The place's line no longer exists** because its text was deleted: the place sits where the deletion was
  (NAVHIST-023).
- **The place is inside a collapsed region**: the region is expanded when going there (NAVHIST-030).
- **Navigate Backward while the history list, a menu or the completion list is open**: the open list or menu closes
  first, as for any other command (inferred).
- **A document with unsaved changes is closed with Don't Save**: its places are removed with it (NAVHIST-036).
- **Several document groups or floating documents**: not observed; going to a place brings its document to the front
  in whatever group holds it (inferred).

## Out of scope

- The browser-style Backward and Forward commands of Alt+Left and Alt+Right that the documentation lists as working
  differently from these two in the text editor (EDITOR-115 binds nothing new to those keys), and the separate
  backward and forward commands of profiling and team tool windows.
- Back, Forward and Home of the Solution Explorer toolbar, which move through its searches
  (SETOOL-015 to SETOOL-020, SESEARCH-090 to SESEARCH-099).
- Incremental search, Find, Go To Line, Go To Definition, Find All References and the Error List: each records places
  through this history (NAVHIST-020) and is specified with its feature.
- Keeping the history across runs of Rustide.
- The rest of the toolbar's buttons.

## Open questions

1. *Answered (operator, 2026-12-18, capture after two Navigate Backward):* the list shows the forward places above
   the checked row (NAVHIST-011).
2. *Withdrawn:* the adjacent rows were two different places; NAVHIST-021 keeps them (operator could not see a
   question there).
3. *Answered (operator, 2026-12-18):* activated tool windows are recorded too, with their selected item; opening a
   file from one records the tool window, then the file (NAVHIST-024).
4. *Answered (operator, 2026-12-18):* the mouse side buttons run the commands (NAVHIST-039).
