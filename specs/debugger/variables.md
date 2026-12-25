# Variables: Locals, Autos, Watch

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent sessions, 2026-12-19 and 2026-12-25 (VARIABLES-080 on), with small console programs of our own for .NET 8
Sources: the observation, and [../options/pages/debugging.md](../options/pages/debugging.md) for the options

## Summary

While the program is paused, three windows of the same shape show values: Locals all variables of the current frame,
Autos those used around the next statement, and Watch the expressions the user entered. The same values show in the
editor with the pointer on a name. Stages, words and the marks of sources are those of
[running-and-stepping.md](running-and-stepping.md).

## Requirements

### The windows

- **VARIABLES-001** (stage 1; Watch stage 2) — **Autos** (Ctrl+D, A), **Locals** (Ctrl+D, L) and **Watch 1** to **Watch
  4** are tool windows with the same toolbar and list (observed for Autos, Locals and Watch 1), built as one (AGENTS.md
  rule 59).
- **VARIABLES-002** (stage 1) — **Columns** are Name, Value and Type (observed); their widths can be changed (inferred).
  In the observed windows Name had a third of the width, Value half and Type the rest.
- **VARIABLES-003** (stage 2) — **Toolbar** (observed): a search box, hint "Search (Ctrl+E)", with previous and next;
  "Search Depth:" with a number, 3 in our observation; a button that shows only pinned members and one that shows the
  names of pinned members in values.
- **VARIABLES-004** (stage 1) — **Rows** (observed): a small triangle if there is something inside, an icon for the kind
  (variable, property, field, with a lock if it is private), the name, the value, the type. Opening a row shows its
  members; in types that are not the user's, "Static members" and "Non-Public members" are rows of their own at the end
  (observed). Members are fetched when the row is opened (decision).
- **VARIABLES-005** (stage 1) — **Values** are as the debugger gives them: numbers plain, text in quotation marks,
  `null`, an object as its type in braces or as its own text if it has one, such as `{Fruit { Name = pear, Price = 4
  }}`, a collection as "Count = 3" (observed).
- **VARIABLES-006** (stage 1) — **What changed** since the last pause has its value in red (observed; THEMEDARK-311).
- **VARIABLES-007** (stage 1) — **While the program runs** the old rows stay, dimmed, until it pauses again (inferred).
  Without a session Locals and Autos are empty (inferred).
- **VARIABLES-008** (stage 1) — Open rows stay open from pause to pause while the same method is shown (inferred).

### Locals and Autos

- **VARIABLES-010** (stage 1) — **Locals** lists, in this order (observed): `$exception` if the program paused at one;
  what a call returned in the last step, as "Shop.Cart.PriceOf returned" with an icon of its own; `this`; then
  parameters and variables. Variables that have no value yet are listed too, with their default (observed).
- **VARIABLES-011** (stage 1) — **Autos** lists the variables of the next statement and the one before it (observed: the
  one variable of the next statement; the rest is inferred).

### Watch

- **VARIABLES-020** (stage 2) — The last row reads "Add item to watch" in italics (observed). A double click on it, or
  typing in it, opens a text box; Enter adds the expression and goes on to the next row (observed).
- **VARIABLES-021** (stage 2) — **An expression that cannot be evaluated** has a red mark with a cross and the
  compiler's message as its value, and a button that evaluates it again (observed).
- **VARIABLES-022** (stage 2) — Del removes the selected ones (observed). They are kept for the solution, over a restart
  (inferred).
- **VARIABLES-023** (stage 2) — An expression that would change the program is not evaluated again by itself at each
  pause; it is dimmed and has the button of VARIABLES-021 (inferred).

### Changing and copying

- **VARIABLES-030** (stage 2) — **Edit Value**, or a double click on a value, opens a text box; Enter sets the value in
  the program, Esc leaves it (observed for the menu row; the rest is inferred). A value that cannot be set says why
  (decision).
- **VARIABLES-031** (stage 2) — **View** at the right of a value, a magnifier with a list, shows text and collections in
  a window of their own (observed for the button).
- **VARIABLES-032** (stage 1, or the stage in parentheses) — **Context menu** (observed; "—" marks a separator): Copy
  (Ctrl+C); — Edit Value (2), Copy Value, Add Watch (2), Select All (Ctrl+A); — Insert Conditional Breakpoint (3),
  Insert Tracepoint (3), Break When Value Changes (3); — Pin Member as Favorite, Show Only Pinned Members, Show Pinned
  Member Names in Values (3); — Hexadecimal Display; — Collapse Parent; — Go To Source Code (2). Rows for an assistant,
  parallel watches, object ids and disassembly are left out (decision).

### Watch and changing values in detail

Observed 2026-12-25 with a console program of our own; the captures named are kept in
`plan/inspiration/observer-2026-12-25/`. All of it is stage 2.

- **VARIABLES-080** — **Adding by typing** (observed). When Watch 1 gets the focus and has no expression yet, the empty
  row "Add item to watch" is selected, and the first character typed opens its text box and stands in it. While typing,
  the completion list of the editor opens below the row, with the variables, types and members that are known at the next
  statement (2026-12-25-03-13-32.png). Enter adds the expression at the end and selects the empty row again, so that
  several can be typed one after the other. Esc leaves the box and adds nothing (inferred).
- **VARIABLES-081** — **Add Watch in the editor's context menu** (observed) is there during a session, directly above
  Quick Watch. It adds the selected text exactly as it is selected, brings Watch 1 into view, gives it the focus and
  selects the new row. Without a selection the product adds only the word at the pointer: on `Label` in `basket.Label` it
  added `Label`, which could not be evaluated (2026-12-25-03-16-16.png). Rustide adds the expression that ends with that
  word, here `basket.Label`, as the box of VARIABLES-041 has to find it too (decision).
- **VARIABLES-082** — **Add Watch in Locals, Autos and Watch** (observed for Locals) does the same with the selected row. For
  a member below an open row it adds the whole expression, such as `basket.Label` (2026-12-25-03-16-32.png).
- **VARIABLES-083** — **Changing an expression** (observed). A double click on the name of a watch opens a text box with the
  whole expression selected; Enter evaluates the new one, and the row keeps its place. Esc leaves the old one (inferred).
  An emptied box removes the row (decision). The name of a member below a watch cannot be changed (decision).
- **VARIABLES-084** — **Removing** (observed). Del removes the selected watches, several at once when several are selected;
  the row that takes the place of the removed one, or else the last watch, is selected (the last watch was selected after
  the last one was removed; the rest is inferred). Only a watch can be removed, not a member below it (inferred).
- **VARIABLES-085** — **Order** (observed). The watches stand in the order in which they were added. Dragging a row to
  another place in the list does not move it: the product adds a copy of it at the end (2026-12-25-03-15-23.png). Rustide
  moves a watch that is dragged within its window to the place where it is dropped (decision: that is what the hand
  expects, and a second row with the same expression is of no use). The same expression may be added twice (observed).
- **VARIABLES-086** — **What a row shows** (observed, 2026-12-25-03-13-46.png):

  | Expression | Icon | Value |
  |---|---|---|
  | a variable, or a calculation such as `weight * 2` | the variable's icon | the value, and its type |
  | a property such as `basket.Label` | the property's icon | the value, and its type |
  | a call such as `basket.CountTwice()` | the method's icon, a cube | the result, and its type; the button that evaluates again |
  | a name that is not known here, or text that is no expression | a red disk with a white cross | the compiler's message with its number; no type; the button |

  The button is a blue circular arrow at the right end of the Value column.
- **VARIABLES-087** — **What is evaluated again, and when** (observed; it makes VARIABLES-023 exact). Variables, properties
  and calculations are evaluated at every pause and when the current frame changes. A call is evaluated when it is added;
  after that, any change in the program's state (a pause, a value that was set) and also a further watch that is added
  leaves the old result there, **with name, value and type dimmed**, until its button is pressed. After the button the
  row is bright and has no button until the next such change. A row that shows an error is treated the same way:
  - its message stays, dimmed, although the expression would be valid by now: `basket.CountTwice()`, evaluated first
    in a method without `basket`, kept its error when a frame with `basket` was chosen (2026-12-25-03-18-33.png), while
    `basket`, `total` and `weight * 2` in the same list had got their values. Rustide evaluates a row that shows an error
    again at every pause and change of frame when it contains no call or assignment, as the product did there, and when
    it contains one only by its button (decision);
  - an expression that had a value and whose variable is not in scope any more keeps its **last value**, dimmed, with the
    button (`weight * 2` after the loop, 2026-12-25-03-17-25.png).
- **VARIABLES-088** — **From pause to pause** (observed). Open rows stay open, also in Watch, and changed values are red
  (2026-12-25-03-14-07.png). This confirms VARIABLES-008. In a new session the rows are closed (inferred).
- **VARIABLES-089** — **While the program runs** (observed, 2026-12-25-03-17-00.png and 2026-12-25-03-17-02.png). Watch and
  Locals keep their rows, open ones included, with the last values. Rows, column headings, Search Depth and the other
  buttons are dimmed; only the search box is not. Nothing can be edited or added then (decision). This confirms
  VARIABLES-007 and answers open question 2. The window shows the values of the pause in which it was last in view; that
  is no behavior to copy, all windows are filled at the pause or when they come into view.
- **VARIABLES-090** — **After the session and in the next one** (observed). The windows of variables belong to the session's
  arrangement and go away with it. In the next session of the same solution Watch 1 has the same expressions in the same
  order, those with errors too (2026-12-25-03-18-16.png). They are kept with the solution's state on this computer, not
  in a file of the project (decision; [../shell/solution-folder-state.md](../shell/solution-folder-state.md)).
- **VARIABLES-091** — **Editing a value** (observed in Watch and Locals; Autos by VARIABLES-001). A double
  click on the value opens a text box with the whole value selected. Enter sets it: the row shows the new value in red as
  a changed one, and the other rows are evaluated again as VARIABLES-087 says. Esc leaves the old value. What is typed is
  an expression, not only a literal: `basket.Count + 1` set `total` to 4 (2026-12-25-03-39-29.png).
- **VARIABLES-092** — **A value that is wrong** (observed). `abc` for an `int` was refused with a dialog that has the red
  error mark, the compiler's message ("error CS0103: ...") and OK (2026-12-25-03-14-30.png), and so
  was `12` for a `string` in Locals (2026-12-25-03-39-34.png). After OK the text box is
  open again, with the old value selected, and Esc closes it; the variable has kept its value. Rustide shows the message
  in the same way as a question dialog (decision).
- **VARIABLES-093** — **A value that cannot be set** (observed). A double click on the value of a property without a setter
  only selects the row; no box opens. When a setter throws an exception, the product shows the old value again and says
  nothing. Rustide shows the exception's type and message in the dialog of VARIABLES-092 (decision; AGENTS.md rule 30).
- **VARIABLES-094** — **Context menu of Watch** (observed, 2026-12-25-03-15-44.png). It is the one of VARIABLES-032 with
  three rows more: Paste (Ctrl+V) after Copy, which adds the text of the clipboard as a watch (inferred); and, around
  Select All, Delete Watch before it and Clear All after it. Clear All removes all watches without asking (inferred).
  Copy, Edit Value and Add Watch act on the selected row. The toolbar is the same in both windows (observed).
- **VARIABLES-095** — **State and commands** (decision). The state lists the watches with their expression, value, type,
  whether the value is an error and whether it is out of date (dimmed). Commands add, change, move and remove a watch and
  evaluate one again, also headless and through MCP, with the permission of VARIABLES-052, because a watch can run code of
  the program.
### Quick look

- **VARIABLES-040** (stage 2; stage 1 for the details of an exception) — **Quick Watch** (Ctrl+D, Q) is a dialog with a
  box for an expression, the list of this spec for its value, and the buttons Reevaluate, Add Watch and Close
  (observed). It starts with the selected expression or the one at the caret (inferred).
- **VARIABLES-041** (stage 1) — **With the pointer on a name** in the editor, while paused, a small box shows the row of
  this spec for it: triangle, icon, name and value (observed). The triangle opens the members below it (inferred). It
  takes the place of the usual tooltip (observed). Keeping it open with a pin is stage 3.
- **VARIABLES-042** (stage 3) — Values behind the lines of the code are an option (OPTDEBUG-001). It was on in the
  observed settings, but no values were seen (open question 1).

### Safety and automation

- **VARIABLES-050** (stage 1) — **Showing a value can run code of the program** (properties, `ToString`). It follows the
  options of OPTDEBUG-001, has a limit of time, and never blocks the window (AGENTS.md rule 24).
- **VARIABLES-051** (stage 1) — **State**: the rows that are shown, with name, value, type, changed or not, long lists
  in parts ([../shell/reading-long-state.md](../shell/reading-long-state.md)); in stage 2 the watches.
- **VARIABLES-052** (stage 1) — Commands open a row, evaluate an expression and set a value, also headless and through
  MCP. Evaluating and setting need the permission of DEBUGRUN-073.

## Measurements

Sizes are screen pixels at 100%, measured on captures.

| Item | Value | How measured |
|---|---|---|
| Rows | 17 px, with a black line of 1 px between them and between the columns | row pitch |
| Selected row | fill #7160E8 | most common pixels |
| Indentation | 17 px for each level | capture |
| Toolbar | search box 222 px wide, row 24 px | capture |
| Quick Watch | 988 × 595 px; buttons 100 × 26 px | capture |
| Box in the editor | 250 × 22 px for a short value, directly below the name | capture |

## Edge cases

- **Very long texts and collections**: the value is cut off in the row, and members are fetched in parts of at most 100
  rows (decision).
- **Evaluating takes too long**: the value says so, and the button of VARIABLES-021 tries again (decision).
- **Optimized code**: variables the compiler removed say that they are not available (inferred).

## Out of scope

- Special views per type written by extensions.
- The Immediate Window and the Command Window.

## Open questions

1. How do values behind the lines look, and when are they shown?
2. What do the windows show while the program runs?
   **Observed 2026-12-25:** the last rows, dimmed; see VARIABLES-089. Captures 2026-12-25-03-17-00.png and
   2026-12-25-03-17-02.png.
