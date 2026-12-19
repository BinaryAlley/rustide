# Variables: Locals, Autos, Watch

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-19, with a small console program of our own for .NET 8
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
