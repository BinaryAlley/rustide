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
- **VARIABLES-003** (stage 2) — **Toolbar** (observed): at the left a search box, hint "Search (Ctrl+E)", with previous and
  next; "Search Depth:" with a number, 3 in our observation; a button that shows only pinned members and one that shows the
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
  parallel watches, object ids and disassembly are left out (decision). Shift+F10 and the menu key open it in Locals and
  Autos below the row that was selected last, as in the other lists (decision, 2026-12-25).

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
  word, here `basket.Label`, as the box of VARIABLES-041 has to find it too (decision). VARIABLES-134 has the details.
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

  The button is a blue circular arrow at the right end of the Value column. The kind and the compiler's message come from the
  language service, which reads each expression first ([reading-expressions.md](reading-expressions.md)), since the debugger tells neither (decision, 2026-12-28).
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
    button (`weight * 2` after the loop, 2026-12-25-03-17-25.png);
  - an expression whose evaluation took longer than the debugger allows, about 6 seconds, is evaluated again only by its button, or
    each pause would wait for it again (decision, 2026-12-28).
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
  in the same way as a question dialog (decision). When the value that is read again afterwards shows that nothing was set, the dialog says so (decision, 2026-12-28).
- **VARIABLES-093** — **A value that cannot be set** (observed). A double click on the value of a property without a setter
  only selects the row; no box opens. When a setter throws an exception, the product shows the old value again and says
  nothing. Rustide shows the exception's type and message in the dialog of VARIABLES-092 (decision; AGENTS.md rule 30).
- **VARIABLES-094** — **Context menu of Watch** (observed, 2026-12-25-03-15-44.png). It is the one of VARIABLES-032 with
  three rows more: Paste (Ctrl+V) after Copy, which adds the text of the clipboard as a watch (inferred); and, around
  Select All, Delete Watch before it and Clear All after it. Clear All removes all watches without asking (inferred).
  Copy, Edit Value and Add Watch act on the selected row. Edit Value shows no shortcut (observed), since F2 on a watch changes its name (VARIABLES-112). The toolbar is the same in both windows (observed).
- **VARIABLES-095** — **State and commands** (decision). The state lists the watches with their expression, value, type,
  whether the value is an error and whether it is out of date (dimmed). Commands add, change, move and remove a watch and
  evaluate one again, also headless and through MCP, with the permission of VARIABLES-052, because a watch can run code of
  the program.

These settle what the observations of 2026-12-28 answered (open questions 3 to 8). All of it is stage 2.

- **VARIABLES-110** — **Watch 1 to Watch 4** (observed) are four windows with a list of expressions each, below Debug > Windows >
  Watch: Watch 1 with Ctrl+D, W, and Watch 2 to 4 with Ctrl+Alt+W and the digit. Each keeps its own expressions. A window that opens for the first
  time becomes a tab of the group with Locals and Autos (decision; the product opened Watch 2 beside that group). Add Watch in the editor,
  in Locals and Autos and in Quick Watch adds to Watch 1; in a Watch it adds to the same window (decision).
- **VARIABLES-111** — **Without a session** the windows can be opened, and expressions can be added, changed, moved and removed; their values are empty until
  the program pauses (decision: the product shows no Watch then, which keeps the user from preparing one). While the program runs the
  last row is empty and nothing can be changed (observed, VARIABLES-089).
- **VARIABLES-112** — **Keys** (observed): F2 opens the text box of the name on a watch, and that of the value on a member below one, with everything selected.
  Del on a member does nothing. Esc in the text box leaves everything as it was; while the completion list is open, it closes only that list.
  Enter and a double click on a watch's name open its text box, and Right and Left open and close the row (decision).
- **VARIABLES-113** — **Paste** adds a watch for each line of the clipboard that is not empty, at the end and in their order, and selects the first of them
  (observed for two lines). Of a text with more than 100 such lines nothing is added, and the status bar says so (decision). The same holds when the window has no room for all of them
  or one of them is too long (VARIABLES-119).
  Rows that were copied with Copy in Locals, Autos or a Watch (VARIABLES-067) become watches of their names alone, without the values and the types
  (observed 2026-12-29, open question 10). Rustide marks such rows on the clipboard, so that a tab in any other text stays a space in its expression, and a
  value of any length is in the way of nothing (decision).
- **VARIABLES-114** — **Dropping** (observed): selected text of an editor, dropped on the list, is added at the end as VARIABLES-113 says, and the editor keeps
  the text, the selection and the focus. A row of Locals, Autos or another Watch adds its whole expression. VARIABLES-135 has the details.
- **VARIABLES-115** — **Expressions with effects.** Those with a call, an assignment, `++`, `--`, `await` or the creation of an object count as such; the
  language service tells it (EXPREAD-012); without that the frontend finds it out from the syntax, and an expression that it cannot read counts too (decision). They are evaluated once when they are added or changed, and after that only by
  the button (observed for calls and assignments). A call without a result shows a sentence in our own words that it ran and has no value, with the type `void`.
- **VARIABLES-116** — **In a new session** an expression with effects is not evaluated by itself: in place of a value it has a sentence in our own words that says so, no
  type, the icon of a method and the button (observed). The same holds for one that was added without a session (decision). No row is red at the first pause (decision: VARIABLES-063 stays;
  the product compared with the session before).
- **VARIABLES-117** — **Tooltips** (observed, in our own words): a dimmed row says that its value is of an earlier moment and that the button evaluates it again;
  the button says what it does and that it can change the program.
- **VARIABLES-118** — **Edit Value** is dimmed for what cannot be set as far as the syntax tells: everything but a name, a member and an element (observed for a
  calculation).
- **VARIABLES-119** — **Limits** (decision): 1,000 watches in a window and 4,096 characters in an expression. More are refused with the reason; what a stored
  state has beyond that is left out. An expression is one line; a line break in it becomes a space.
- **VARIABLES-120** — **Speed** (decision; AGENTS.md rule 24). Watches are evaluated only while their window is in view, one after the other, each with the limit of time
  of VARIABLES-050, and what is not needed any more is cancelled. One that runs already cannot be cancelled: its row says that it is being evaluated, and Continue, a step and Stop end it (decision, 2026-12-28). A window that comes into view is filled then. Until a value is there its row is dimmed. An expression with effects is evaluated
  at its first moment also when the window is hidden.
- **VARIABLES-121** — **Agents** (decision). Adding, changing and evaluating a watch need Run Programs, since the evaluation runs code of the program; moving and
  removing need Read Program Output, as reading the list does. An agent that lacks it reads `withheld`. The states are `debug.watch-1` to `debug.watch-4`, with the fields of VARIABLES-070 and for each watch
  `isError`, `isOutOfDate` and `hasEffects`.
  - What an agent asked for is checked once more when its turn comes (MCPOPTIONS-041): before a watch that it added, changed or evaluated runs, before a value is set, before the box of a value opens, and after
    the search of VARIABLES-134. When it may not go on, nothing of that happens, and the reason is told: in the row of the watch, and otherwise in the status bar. What has begun in the program goes on.
  - The end of the agent's connection alone changes nothing about that: what it asked for goes on while MCP and the permissions are on.
  - After that a watch is the user's, whoever added it: it is evaluated by itself at the next pause as any other, and never when that has effects.
- **VARIABLES-122** — **Copy** stays as VARIABLES-067 says, also in Watch, and copies a watch by its expression (decision; the product puts a mark and two tabs before each
  name, which only gets in the way where the text is pasted).
- **VARIABLES-124** — **The commands of the watches** (decision). They work without a window. `window` is `watch-1` to `watch-4`, or left out for the Watch that was used last, at
  first `watch-1`. The commands of VARIABLES-069 take these names too.

  | Id | Arguments | What it does | An agent needs |
  |---|---|---|---|
  | `view.watch-1` to `view.watch-4` | | shows the window | nothing |
  | `watch.add` | `expression`, `before`, `window` | adds a watch before the row `before`, or at the end, and selects it | Run Programs |
  | `watch.change` | `row`, `expression`, `window` | gives the watch another expression; an empty one removes it (VARIABLES-083) | Run Programs |
  | `watch.evaluate` | `row`, `window` | evaluates the watch again, as its button does; `window` can be `quick-watch` too | Run Programs |
  | `watch.move` | `row`, `before`, `window` | moves the watch before the row `before`, or to the end | Read Program Output |
  | `watch.remove` | `row`, `window` | removes the watch, or without `row` all that are selected (VARIABLES-084); Del | Read Program Output |
  | `watch.add-text` | `text`, `window` | adds the lines of `text` as watches, with the rules of `watch.paste`; what dropping does (VARIABLES-114) | Run Programs |
  | `watch.paste` | `window` | adds the lines of the clipboard as watches (VARIABLES-113); Ctrl+V | Run Programs, Read the Clipboard |
  | `watch.edit` | `row`, `text`, `window` | opens the text box of the watch `row`, or of the selected one, with `text` in it, or with its whole expression selected; F2 | Run Programs, Read Program Output |
  | `watch.apply-edit` | `window` | does what Enter does in the open text box (VARIABLES-131, VARIABLES-133). `window` can be any of the six windows or `quick-watch`, and is the one used last without it | Run Programs |
  | `watch.cancel-edit` | `window` | does what Esc does there, in the same windows | Read Program Output |
  | `watch.complete-word`, `watch.list-members` | `window` | ask for the completion list in the open box of an expression (VARIABLES-137), in a Watch or in `quick-watch`; Ctrl+Space, Ctrl+J | the user only |
  | `watch.clear` | `window` | Clear All: removes all watches of the window (VARIABLES-094) | Read Program Output |
  | `debug.quick-watch` | `expression` | opens Quick Watch with `expression` in its box, or without it with what VARIABLES-123 says; Ctrl+D, Q | Run Programs |
  | `quick-watch.set-expression` | `expression` | puts another text into the box of the dialog and evaluates nothing, as choosing an earlier expression does | Run Programs |
  | `quick-watch.evaluate` | | evaluates what is in the box, whatever that does: Enter in the box, and Reevaluate | Run Programs |
  | `quick-watch.add-watch` | | Add Watch: adds what is in the box to Watch 1 | Run Programs |
  | `quick-watch.close` | | closes the dialog: Close, and Esc | Read Program Output |

  - While the program runs, all of them but the first refuse and say so (VARIABLES-089). `watch.evaluate` also refuses without a pause, and while the watch is being evaluated on request.
  - The empty last row has the id `new`. It can be selected and its text box opened; it is neither copied nor removed, and Select All leaves it out.
  - The commands of the dialog refuse while it is not open, and so do those of the windows with `window` as `quick-watch` (VARIABLES-136).
  - A row that is no watch, but a member below one, is refused. A changed expression makes another watch of the row: its value, what was open below it and its `id` are gone.
- **VARIABLES-125** — **What is out of date, exactly** (decision). A value belongs to one moment: a pause, a current frame, and what the program holds then. When one of the three
  changes, every value is dimmed until it is evaluated for the new moment. Watches with effects, and those that took too long, stay dimmed and have their button. The watch whose own
  evaluation changed the program stays bright. Adding or changing a watch dims those with effects in the same window (VARIABLES-087).
  - Whether a wrong expression has effects is found out from its syntax (VARIABLES-115). When a watch with a message or an old value turns out to have effects, it keeps what it shows.
  - The last value stays (VARIABLES-087) when the compiler finds an expression wrong that had a value in this session, and when the debugger does not find something in it. Any other failure is shown in
    its place, and so is every one after the button.
  - An answer for a watch that was changed or removed meanwhile is dropped. A watch that was added but not yet evaluated when the program runs on counts as one that was added without a pause (VARIABLES-116).
- **VARIABLES-126** — **While a watch is evaluated** (decision) its value is "Evaluating..." when it has none yet, and in place of an old one after 300 ms, so that quick answers do not flicker.
  Those that the user asked for go first, also in a hidden window; then come those of the windows in view, top down.
- **VARIABLES-127** — **Without the language service** (EXPREAD-004) a watch that needs it says so and is evaluated as soon as it answers, one that was just added with its effects. A watch that was
  evaluated without it is read again then, so that it gets its icon.
- **VARIABLES-128** — **Members below a watch** (decision) are those of VARIABLES-061 and VARIABLES-062. They are asked for after the variables of the frame, one row after the other. Below a dimmed watch only what
  was fetched before can be opened. Rows are closed when the current frame is in another method (VARIABLES-063).
- **VARIABLES-129** — **What is kept** (decision): the expressions of the four windows in their order, in `watches.json` in the solution's state folder (SOLSTATE-011), after each change. Without a solution, and where
  nothing can be remembered, they last until a solution is opened or closed. What is added while the stored ones are still being read comes after them.
- **VARIABLES-130** — **Expressions as text** (decision). The 4,096 characters of VARIABLES-119 are counted as the language service counts them, in UTF-16 units. Spaces around an expression are left out. An empty one is refused.
  The names of watches show marks that turn the direction of writing as nothing (VARIABLES-067).
- **VARIABLES-131** — **The text box in a row** (decision). A window has at most one. It belongs to its row, not to the drawing of it: answers of the debugger that change the rows leave its text, its
  caret and the focus alone. It stays open when the focus goes elsewhere. It closes, and what was typed is gone, when another one is opened in the window, when its watch is removed or changed in
  another way, when the program runs on, and when the solution is opened or closed. Then the list has the focus again if the box had it.
  - Enter with the expression as it was closes the box and evaluates nothing, so that a look at the expression runs no code. Enter in an empty box of the empty row closes it. What is refused, such as
    an expression that is too long, leaves the box open, and the status bar says why.
  - The state has the empty row as `emptyRow` (`id`, `name`, `isSelected`; null while it is not there), not among `rows`, and the open box as `textBox` (`row`, `text`; null without one).
  - An agent that opens a box takes the focus from nobody. While a box is open that a person opened, an agent can neither open another one in that window nor apply or cancel it.
    A box that an agent opened belongs to the person as soon as the person gives it the focus or types in it.
- **VARIABLES-133** — **The text box of a value** (decision, 2026-12-29). It is the box of VARIABLES-131 in the Value column, in all six windows, and a window has one box, for a name or a value.
  - Whether something can be set is found out before the box opens (EXPREAD-012), so the box opens a moment after the double click; only the row is selected at once. When it cannot be set, no box opens and the
    status bar says why (VARIABLES-030, VARIABLES-093). A value of an earlier moment, an error, a value with more than 4,096 characters or with control characters, and a row for which the debugger names no
    expression open none either.
  - The box has the whole value, however the list cuts it off, in the way in which it is shown (VARIABLES-066). Enter with the value as it was closes it and sets nothing. An empty box is refused.
  - While a value is being set the box stays, and a second Enter is refused. One value is set at a time. Esc closes the box; what the program is at already is not taken back, and why it failed is said in the status bar then.
  - The box also closes when another call becomes the current one, and when its row goes. The dialog of VARIABLES-092 goes with the pause.
  - The row of the expression that was set is red in every window that shows it until the next pause or another call, also when the value is the one of the pause before.
  - The dialog has the buttons Edit Again, which opens the box again and is the default, and Keep Old Value, which Esc stands for: a question of Rustide has two answers (QUESTION-014). While another question is open the
    status bar says what is wrong, and the box is open again at once.
  - That nothing was set (VARIABLES-092) is told when the value that is read again is the old one, although what was typed has another. It is not told when that cannot be found out without running code of the program again.
  - The state `textBox` has the field `column` with `value` for such a box, and Locals and Autos have `textBox` too.
- **VARIABLES-132** — **Dragging a watch** (decision). It goes with what is open below it. A line between two watches shows where it lands; Esc gives the drag up, and so does the removal of the
  dragged watch. Members and the empty row cannot be moved; a member can be dropped on another Watch (VARIABLES-114). While the pointer moves within half a row of the upper or lower edge of the
  rows, or beyond it, the list scrolls by one row with each move, as the text of an editor does (TEXTDRAG-013).
- **VARIABLES-134** — **Add Watch in the editor, in detail** (decision, 2026-12-29). The command is `editor.add-watch`, without arguments and without a shortcut. It acts on the main selection or the main caret of the text that has
  the keyboard; the right click has put the caret at the pointer (EDCTX-003). An agent needs Run Programs, and it can take text only from a file that it may use.
  - Its row and that of Quick Watch stand between Breakpoint and Run To Cursor, with a separator below them, and are there only during a session. While the program runs, Add Watch is dimmed (VARIABLES-089).
  - A selection becomes one watch, also when it goes over several lines (VARIABLES-119).
  - Without a selection the syntax of the text decides what stands before the word, in the whole file and not only in the method of the current frame: of `basket.Get(1).Label` all of it on `Label`, and of
    `basket?.Label` too. The word is the one that the caret is in or right behind. Where the syntax knows no expression, such as on the name of a type or in a text without a language, it is the word alone, as in the product.
  - Where there is no word nothing is added, and the status bar says so.
- **VARIABLES-135** — **Dropping, in detail** (decision, 2026-12-29).
  - A Watch takes what is dropped on its rows or on the room below them, also when it is undocked. Where the desktop does not tell the places of windows (DOCK-070), a Watch that has a window of its own takes nothing from
    another window.
  - Everything goes to the end, wherever in the list it is dropped, and nothing leaves the place that it comes from. The small box with a plus beside the pointer says so (TEXTDRAG-011). No window comes to the front, and the
    focus stays.
  - While the program runs a Watch takes nothing, and the pointer shows that. When more is dropped than VARIABLES-113 and VARIABLES-119 allow, nothing is added, and the status bar says why.
  - A row that names no expression, such as a note, cannot be dragged. When the dragged row goes, the drag is over.

### Quick look

- **VARIABLES-040** (stage 2; stage 1 for the details of an exception) — **Quick Watch** (Ctrl+D, Q) is a dialog with a
  box for an expression, the list of this spec for its value, and the buttons Reevaluate, Add Watch and Close
  (observed). It starts with the selected expression or the one at the caret (inferred).
- **VARIABLES-123** (stage 2) — **Quick Watch in detail** (observed, 2026-12-28, except where marked). It is a dialog, 988 × 595 px, drawn by Rustide, and the rest of the window waits. "Expression:" has the box with an
  arrow at its right end; below it "Value:" has a list with one watch and the columns Name, Value and Type, without toolbar. At the right are Reevaluate (Alt+R) and Add Watch (Alt+W), one below the other, and
  Close is in the lower right corner.
  - It starts with the selected text, or else with the expression that ends with the word at the caret, such as `list.Length` on `Length` (decision, as VARIABLES-081; the product takes the word alone). On an operator the
    box is empty. What it starts with is evaluated at once, except for an expression with effects (decision), and stands selected in the box, which has the focus.
  - Enter evaluates, and the dialog stays open; Enter again evaluates again. Esc closes the completion list when it is open, and else the dialog (decision; the product closes the dialog at once).
  - Add Watch adds the expression to Watch 1 and brings that into view behind the dialog, which stays open. An expression with effects is not evaluated a second time for it (decision): it waits for its button.
  - The arrow opens the expressions evaluated before in this session, the newest first, each once, at most 20 (decision for the number).
  - Values can be opened and changed as in Watch. The dialog is there only while the program is paused; when it goes on or ends, the dialog closes (decision).
- **VARIABLES-136** (stage 2) — **Quick Watch, what is open and who has it** (decision, 2026-12-29). The dialog is state like the windows: it works without a window of its own.
  - Its list is one more of the lists of this spec, called `quick-watch` in the commands of VARIABLES-069, with the one watch and what is open below it. It has no empty row and no toolbar, nothing can be dropped on it, and
    it is not kept with the solution. Its columns keep the widths of the dialog (THEMEDARK-703) and leave the setting of the windows alone. The name of its row cannot be typed over there, only in the box above.
  - `debug.quick-watch` is available while the program is paused and refuses while the dialog is open. A text that cannot be an expression (VARIABLES-119) leaves the box empty, and the status bar says why.
  - What the box starts with is only looked at, as a watch of a window in view is (VARIABLES-116). With effects it stays without a value and has its button. Enter, Reevaluate and the button evaluate whatever that does. While one
    of them is evaluated on request, a second Enter is refused, so nothing runs twice. Typing evaluates nothing.
  - Another expression than the one in the list takes its place there, with what was open below it. An evaluation that has not run yet is given up then.
  - The earlier expressions are those that were to be evaluated in the box in this debugging session, the start texts among them. They are in memory only and go with the session. Choosing one puts it into the box and
    evaluates nothing, since it could change the program.
  - Add Watch, and Add Watch in the context menu of the list, evaluate an expression in Watch 1 only when it has no effects. The row in the dialog stays as it is, since nothing has run.
  - The dialog also closes when the solution is opened or closed. With it go what was typed, its undo steps, the watch and an open text box; a value that is being set stays so. The commands without `window` then act on the
    window that was used last before it.
  - An agent can read a dialog that a person has open, and open rows in it. It can neither change its text or a value, nor evaluate, add or close anything there. A dialog that an agent opened belongs to the person as soon as
    the person presses a key or a button in it.
  - The state is `debug.quick-watch`: `isOpen`, `expression`, `earlierExpressions`, `columns` and `columnWidths`, and the fields that the rows of `debug.watch-1` have. An agent without Read Program Output reads only
    `withheld`.
- **VARIABLES-137** (stage 2) — **The completion list in the boxes of expressions** (decision, 2026-12-29, except where marked). While a person types in the box of a watch's name or in "Expression:" of
  Quick Watch, the completion list of the editor opens below the box (observed). It works as in the last line of the Immediate window: IMMEDIATE-030 to IMMEDIATE-035 hold, with the text of the box as the
  input, except for what is said here.
  - No snippets are offered (the product offers some, observed): a statement is no expression. The box of a value has no list yet.
  - **Enter** takes a row that was chosen with the arrow keys or the mouse, and leaves the box open; without a chosen row it closes the list and does what Enter does in the box. **Tab** takes the outlined or
    the chosen row; without a list it does what it did. **Esc** closes only the list, or gives up the one that is awaited (VARIABLES-112, VARIABLES-123). **Up** and **Down** belong to the list while it is open.
  - Ctrl+Space and Ctrl+J ask for the list in the box as in the editor (`watch.complete-word`, `watch.list-members`). The list also closes when a text is pasted or a step is taken back, as in the Immediate window.
  - The list stands below the box where there is room for it in the window of the operating system, and else above it, at the first character of the word, or at the left edge of the box while that is scrolled away.
  - The states of the four windows and of Quick Watch have the field `completionList` as in IMMEDIATE-036, for a person only.
  - A click on a row of the list takes nothing away from the box: it stays open with the keyboard in it. The list closes with the box, when the box loses the keyboard, and when the program goes on or ends.
    Without a paused program there is no list, and typing goes on as before.
  - What is taken can be undone in the box as one step.
  - The list runs nothing and asks the debugger nothing, also behind a period.
  - **For agents** IMMEDIATE-027 holds here too: no state tells an agent that a person has such a list open or what is in it, whatever its permissions are; the commands of the list never act on it for an agent.
- **VARIABLES-138** (stage 2) — **An expression runs only where it was asked for** (decision, 2026-12-29). A watch that the user has asked for, with Enter, Reevaluate or the button of its row, belongs to the
  pause and the call that were current then. When another call is chosen before its evaluation has begun, one without effects is evaluated in the new call as every other watch; one with effects, or of which it is not
  known yet whether it has any, does not run there: it waits for its button again. What has begun goes on, and its value is not shown for the other call.
- **VARIABLES-139** (stage 2) — **Nothing is left out in silence** (decision, 2026-12-29). An expression that is too long is refused as a whole, whatever its characters are, also white space at its ends and lines of a pasted
  text; nothing of it is evaluated. When watches that were kept with the solution no longer fit beside those added meanwhile, the status bar says how many were left out. A value box that is still being opened in one window goes on when another is
  opened in a second window.
- **VARIABLES-041** (stage 1) — **With the pointer on a name** in the editor, while paused, a small box shows the row of
  this spec for it: triangle, icon, name and value (observed). The triangle opens the members below it (inferred). It
  takes the place of the usual tooltip (observed). Keeping it open with a pin is stage 3. VARIABLES-100 to
  VARIABLES-107 have the details.
- **VARIABLES-042** (stage 3) — Values behind the lines of the code are an option (OPTDEBUG-001). It was on in the
  observed settings, but no values were seen (open question 1).

### Safety and automation

- **VARIABLES-050** (stage 1) — **Showing a value can run code of the program** (properties, `ToString`). It follows the
  options of OPTDEBUG-001, has a limit of time, and never blocks the window (AGENTS.md rule 24).
- **VARIABLES-051** (stage 1) — **State**: the rows that are shown, with name, value, type, changed or not, long lists
  in parts ([../shell/reading-long-state.md](../shell/reading-long-state.md)); in stage 2 the watches.
- **VARIABLES-052** (stage 1) — Commands open a row, evaluate an expression and set a value, also headless and through
  MCP. Evaluating and setting need the permission of DEBUGRUN-073.

### Decisions for stage 1

These say what the requirements above leave open, for Locals and Autos, and what the pinned debugger cannot do (tried,
2026-12-24 and 2026-12-25).

- **VARIABLES-060** (stage 1) — **The current frame** is the newest one of the pause until the user chooses another, and
  the newest again at the next pause. Locals and Autos follow it (decision). What comes for an earlier pause or an earlier
  frame is dropped (AGENTS.md rule 25). The user chooses a frame in the Call Stack (DEBUGRUN-052); the list of the
  toolbar (DEBUGRUN-011) does not do it yet.
- **VARIABLES-061** (stage 1) — **When what is fetched** (decision). The variables of the current frame are fetched at
  each pause, also while no window shows them. The members of a value are fetched when its row is opened, and again at the
  next pause for a row that is still open. They come 100 at a time. While there are more, the last row below the value
  says how many of them are shown, and opening it fetches the next 100. A row that was opened so far is fetched so far
  again at the next pause. Nothing waits for an answer.
  - A part ends with the debugger's answer, also when that holds fewer members than were asked for: the rest is asked for when the user opens the
    last row, because each request can run code of the program (decision, 2026-12-25). An answer without members ends the list.
  - The members of open rows are asked for one row after the other, and what was asked is cancelled when another frame is chosen, and before Continue and a
    step (DEBUGRUN-027; decision, 2026-12-25). While the next members of a row are coming, its last row asks for no further ones and says why.
  - Of the variables of a frame at most 10,000 are kept, and at most 100 groups of them, each group once. The last row says that there are more, and it
    cannot be opened (decision, 2026-12-25).
- **VARIABLES-062** (stage 1) — **While something is fetched** (decision): the rows of the pause before stay in their
  place, dimmed, until the new ones are there, each opened value by itself. Without earlier rows there is one that says
  "Loading...". When the debugger refuses, or its answer is too long (DEBUGRUN-026), a row says why in its place; for all
  variables of the frame it is the text in place of rows, in Autos too, whether or not the file of the statement is open.
  - While the program is paused, a dimmed row, which is of the pause before because the present one has not come yet, can be neither opened nor closed: the
    command says that the variables are still being fetched (decision, 2026-12-25). While the program runs on after its variables were there, a row whose members are known
    can still be opened and closed.
  - Closing a row whose members the debugger refused asks for nothing; opening it again does (VARIABLES-071; decision, 2026-12-25).
  - When the debugger lists no frame for the paused thread, the text in place of rows says so (DEBUGRUN-056; decision, 2026-12-25).
- **VARIABLES-063** (stage 1) — **Which row is the same** from pause to pause (decision): the one with the same name below
  the same row, and of several with one name, such as variables of blocks beside each other, the one at the same place
  among them. That decides which rows stay open and selected, and what has changed (VARIABLES-006): the text of the value
  is another one than at the pause before. A row that was not known then is not red. All of it ends with the method: when
  the current frame is in another method or file, all rows are closed and none is red. When another frame of the same
  pause is chosen, none is red either, but in the same method the open rows stay open.
  - The pause before is compared by its newest call, whichever call was chosen in it since. When that was one of another method, none is red. When the
    program ran on before the variables of a newest call had come, the one before it counts, if it was of the same method (decision, 2026-12-25).
- **VARIABLES-064** (stage 1) — **What Autos takes** (decision): from the variables of Locals, in their order, those whose
  names stand in the statement that the current frame is at or in the one before it in the file, with `this` where that
  word stands there, and `$exception` always. A name behind a dot is that of a member and does not count. The braces of a
  block are no statements here. The text is that of the open document. While the file is not open as a text whose
  statements Rustide knows, Autos says so in place of rows. A field that is used without `this` is not listed.
- **VARIABLES-065** (stage 1) — **What the debugger does not tell** (tried), and Rustide therefore does not show (AGENTS.md
  rule 30): what a call returned in the last step (VARIABLES-010), which members are private and whether one is a property
  or a field (VARIABLES-004), "Non-Public members", the text of an object and the count of a collection (VARIABLES-005).
  An object shows its type in braces. Every variable of the frame has the icon of a variable, and every member that of a
  field. A member whose code fails or takes too long has the value `<error>`, in the words of the debugger. When all members
  of a part together take too long, it lists none of them and says so (VARIABLES-062); opening the row again tries again.
- **VARIABLES-066** (stage 1) — **Hexadecimal Display** (decision) shows whole numbers and the number of a character with
  `0x` and as many digits as the type has, such as `0x0000000c` for an `int` of 12, and a negative one as its bits. It
  holds for all windows and is kept as the setting `debug.hexadecimal-display`, off at first. Rustide converts the text;
  the debugger is asked nothing, so nothing turns red.
- **VARIABLES-067** (stage 1) — **Keys and mouse** (decision, as in other trees of Rustide): a click selects, with Ctrl and
  Shift several; a click on the triangle, a double click, Enter, Right and Left open and close a row. **Copy** puts a line
  for each selected row on the clipboard, in the order of the list, with name, value and type separated by tabs; **Copy
  Value** the values alone. Values are copied whole, also where the row cuts them off. In what Copy gives, a line break, a tab or another
  control character inside of a name, a value or a type is a space, so that a row is one line with three columns; Copy Value gives a single value as it is,
  and of several values each in one line (decision, 2026-12-25). Rows and states show such characters as spaces too, and marks that turn the direction of
  writing are left out of names and types there. **Collapse Parent** closes the row
  that the selected one is below, and selects it.
- **VARIABLES-068** (stage 1) — **What is kept** (decision): the columns of all variables windows as one setting,
  `debug.variables-columns`. Open rows and what is selected are not kept over a session. Both windows are closed at
  first, below the documents, and open in the arrangement of debugging sessions (DEBUGRUN-003).
- **VARIABLES-069** (stage 1) — **Commands** (decision). They work without a window. `window` is `locals` or `autos`, or
  left out for the one that a command named or a person used last, at first Locals.

  | Id | Arguments | What it does | An agent needs |
  |---|---|---|---|
  | `view.locals`, `view.autos` | | shows the window | nothing |
  | `variables.select-row` | `row`, `selection`, `window` | selects the row with this `id` of the state: `only`, `toggle` or `range` | Read Program Output |
  | `variables.toggle-row` | `row`, `window` | opens or closes the row, or fetches the next 100 | Read Program Output and Run Programs |
  | `variables.select-all` | `window` | selects all rows | Read Program Output |
  | `variables.collapse-parent` | `window` | Collapse Parent | Read Program Output |
  | `variables.copy`, `variables.copy-value` | `window` | Copy, Copy Value | Read Program Output |
  | `variables.edit-value` | `row`, `text`, `window` | Edit Value: opens the text box of the value of `row`, or of the selected row, with `text` in it, or with the whole value selected (VARIABLES-133); F2 on a row that is no watch | Read Program Output and Run Programs |
  | `variables.add-watch` | `row`, `window` | Add Watch: adds the expression of `row`, or of the selected row, and shows its Watch with the focus (VARIABLES-082, VARIABLES-110) | Read Program Output and Run Programs |
  | `variables.toggle-hexadecimal` | | turns Hexadecimal Display around | nothing |
  | `variables.move-column`, `variables.set-column-width` | as LISTCOL-011 | arrange the columns | nothing |

  The rows of the context menu and the controls of the toolbar that belong to later stages are there and not implemented
  (AGENTS.md rule 30).
- **VARIABLES-070** (stage 1) — **States** (decision): `debug.locals` and `debug.autos`, each a long one. Always: `isShown`,
  the `toolbar`, the `columns` and `columnWidths`, whether the headings are dimmed (`areHeadingsDimmed`, VARIABLES-089),
  and `isHexadecimal`. The rest is what a program holds and as sensitive as
  what it writes (DEBUGRUN-082): `rows`, each with `id`, `level`, `name`, `value`, `type`, `isChanged`, `isDimmed`,
  `isSelected`, and `isExpanded` when it can be opened; `rowCount`, `firstRow`, the `message` in place of rows,
  `isFetching` while the debugger is asked for something, and the `contextMenu` with `isContextMenuOpen`. An agent
  without **Read Program Output** gets `withheld` in place of all of these.
- **VARIABLES-071** (stage 1) — **Opening a row runs code of the program** (VARIABLES-050): the debugger runs its properties.
  That is why an agent needs Run Programs for it, next to the permission to read. The debugger has no switch for it, so
  the options for property evaluation and string conversion of OPTDEBUG-001 stay unavailable (tried).

### The value at the pointer

These say what VARIABLES-041 leaves open. All of it is decided (2026-12-25) where no source is named.

- **VARIABLES-100** (stage 1) — **When the box opens.** While the program is paused and the pointer has rested on a name
  as long as SYMINFO-001 says, the box with its value opens at the place of SYMINFO-020. The value comes first: only when
  there is none does the box about the symbol open (SYMINFO-001), and never both. The option of SYMINFO-030 is about the
  box of the symbol; the value shows also while it is off. SYMINFO-003 holds here too. Escape closes only the box. The name
  that the box is about is the last one of the expression: from `Label` in `basket.Label` to `basket` the value changes.
- **VARIABLES-101** (stage 1) — **Which names have a value.** The syntax tree of the text decides, not the letters at the
  pointer:
  - the name of a variable or a parameter, where it is declared and where it is used, and `this`;
  - the name of a member behind a dot or `?.`, together with all that stands before it: on `Label` in `basket.Label` it
    is `basket.Label`, on `basket` it is `basket` (VARIABLES-081). What stands before it has to be made of names, `this`,
    brackets around them and `!` alone; a call or an index has no value here;
  - a name that no variable or parameter around it has is that of a member of `this`.

  The names of types, namespaces, methods, attributes, labels and arguments, the members that an initializer or a pattern
  names, and names that a query declares have none, nor has text in comments and strings.
- **VARIABLES-102** (stage 1) — **Where they have a value.** Only in the file of the current frame, and in the method,
  accessor, local function or lambda that its statement is in. A name in a function inside of that one counts too, unless
  that inner function declares it itself. Elsewhere the same letters can mean another variable. When the frame has several
  variables of that name, such as those of blocks beside each other, there is no value, because the debugger does not say
  which one it is. A statement moves with the edits made since the pause.
- **VARIABLES-103** (stage 1) — **What is fetched for the box.** The box shows what Rustide has fetched for the current frame.
  A name whose row is there needs no request. When the variables of the pause are still coming, the box waits for them.
  - **Resting the pointer on a member that was not fetched fetches it**, as opening the row that it is in does in Locals,
    which can run properties (VARIABLES-071; decision, 2026-12-25: a user who points at `basket.Label` expects its value,
    and the option for property evaluation is on in the captures). What is before the last name is fetched on the way, one
    after the other. No row opens in Locals or Autos.
  - It begins when the pointer has rested as long as SYMINFO-001 says, never while it moves, and at most once in a pause for
    each row, also when the debugger refused. A request that was cancelled counts as none. Nothing is asked for a name that
    can have no value (VARIABLES-101, VARIABLES-102), or when the program is not paused.
  - One request at a time: what a slow property holds up is only the name that the pointer rests on now, never those that it
    has left. What was asked for is kept when it comes after the pointer has gone on, but no box opens then. Continue, steps
    and Stop go before it (DEBUGRUN-027).
  - When it takes longer than 300 ms, the box opens with "Loading..." until the value is there. When there is none, the box
    about the symbol comes in its place (VARIABLES-100), also when the debugger refused.
  - The command **Show Value** (`debug.show-value`) opens the box for the name at the caret, as `edit.quick-info` does for
    the symbol, while the program is paused, and fetches in the same way. As it was asked for, its box always opens, and
    says why when there is no value.
- **VARIABLES-104** (stage 1) — **What the box shows.** The row of the value with the triangle, the icon, the whole
  expression as its name, and the value, in the colors of Locals: red when it has changed, whole numbers in hexadecimal while
  that is on (VARIABLES-066). There are no headings and no column for the type. The triangle and a double click open and
  close a row, which has the rows below it that it has in Locals, with their parts of 100, "Loading..." and reasons
  (VARIABLES-061, VARIABLES-062). Which rows are open belongs to the box and is forgotten with it. The box is as wide as
  what it shows, at most as SYMINFO-022 says. When its rows need more height than there is below the name, or above it where
  there is more room, they scroll. Clicks select nothing, and there is no context menu.
- **VARIABLES-105** (stage 1) — **When it closes.** As SYMINFO-002 says, but a click in the box does not close it. It also
  closes when the program runs on or ends and when another frame becomes the current one. While OPTDEBUG-032 is on and a
  row in it is open, moving the pointer away does not close it; a click elsewhere, typing, scrolling and Escape do.
- **VARIABLES-106** (stage 1) — **Commands.** `debug.show-value` has the argument `path` as `edit.quick-info` has it, and an
  agent needs Read Program Output and Run Programs for it. `variables.toggle-row` (VARIABLES-069) takes `value` as its
  `window` for a row of the box. The commands that select and copy do not. `edit.close-quick-info` closes the box.
- **VARIABLES-107** (stage 1) — **State** `debug.value-at-pointer`, a long one: `isShown`, `rows`, `rowCount`, `firstRow`,
  `message` and `isFetching` as in VARIABLES-070. An agent without Read Program Output gets only `withheld`, because
  whether a name has a value is something that the program holds. `symbolInformation` (SYMINFO-032) stays `null` while the
  box shows a value.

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
- The Immediate window ([immediate.md](immediate.md)) and the Command Window.

## Open questions

1. How do values behind the lines look, and when are they shown?
   **Observed 2026-12-28:** none were seen, so their look and what a click does stay open. The option "Show variable
   values inline in editor while debugging" was on (2026-12-28-01-27-34.png). At a breakpoint, after steps over lines
   that change variables and on the second round of a loop, the only thing behind a line was the elapsed time of the
   step (2026-12-28-01-27-12.png). What else the product needs for them was not found.
   **Observed 2026-12-29: the value that a method returns is shown, no others were seen** (100% display scale, editor
   zoom 90%, dark theme; captures in `plan/inspiration/observer-2026-12-29/`).
   - **When:** the program is paused on the closing brace of a method that returns a value, after its `return` has run,
     reached by a step (2026-12-29-23-16-52.png) or by a breakpoint on the brace (2026-12-29-23-18-49.png). It is gone
     with the next step. The public documentation tells the same of return values:
     https://devblogs.microsoft.com/visualstudio/how-inline-return-values-simplify-debugging-in-visual-studio-2022/
   - **Look:** a box 20 px behind the brace, 16 px high, fill #2E2E2E, border 1 px #3A3A3A, in it an arrow that bends to
     the left and the value in gray text of the UI font, here `35`. The elapsed time of the step stands 27 px behind the
     box.
   - **A long text** begins with its quotation mark and is cut off after about 60 characters with "..."; the box was 358
     px wide.
   - **The pointer resting on it** brings the tooltip of a variable, which says that the method will return the value
     (2026-12-29-23-17-31.png). The pointer stays the one for text. **A click** only puts the caret behind the brace
     (2026-12-29-23-17-34.png).
   - **Nothing else came:** not behind lines whose variables had changed, in a method or in a loop, not for parameters,
     and not at an `if` before or after it was evaluated (2026-12-29-23-15-37.png, 2026-12-29-23-16-11.png,
     2026-12-29-23-18-34.png, 2026-12-29-23-18-37.png). The public documentation names conditions, loops and parameters
     as well; what they need was not found.
2. What do the windows show while the program runs?
   **Observed 2026-12-25:** the last rows, dimmed; see VARIABLES-089. Captures 2026-12-25-03-17-00.png and
   2026-12-25-03-17-02.png.
3. Which text do Copy and Hexadecimal Display of the product give (VARIABLES-066, VARIABLES-067)? *Settled by VARIABLES-122.*
   **Observed 2026-12-28,** pasted into an empty text file (captures of Watch: 2026-12-28-01-22-33.png,
   2026-12-28-01-23-26.png):
   - **Copy** gives a line for each selected row, each with a line end, also after the last. A line is: `-` for an open
     row, `+` for a closed one that can be opened, nothing for others; two tabs; the name; a tab; the value; a tab; the
     type. The names of members are not indented and stand alone, such as `Asked`, not `hold.Asked`. Text is as the list
     shows it, in quotation marks and with `\t` and `\r\n` written out. *Differs from VARIABLES-067,* which has neither
     the mark nor the two tabs before the name.
   - **Copy Value** gives a text **as it really is**: without quotation marks, with a real tab and a real line break. A
     character is `107 'k'`, as shown. Of several rows it gives each value in a line, a value of two lines in two,
     without a line end after the last. *Differs from VARIABLES-067* only if that keeps the quotation marks or puts a
     value of two lines into one.
   - **Hexadecimal Display** changes all windows at once and nothing turns red. Lowercase digits, as many as the type
     has: `int` 2 is `0x00000002`, `byte` 200 `0xc8`, `long` -5 `0xfffffffffffffffb`, `char` `0x006b 'k'` with the
     character kept. Counts change too: `Count = 0x00000002`, `{int[0x00000003]}`. A `double` stays `2.5`. Rows that are
     out of date (dimmed, with the button) stay decimal until they are evaluated again. Copy gives what is shown.
     *Agrees with VARIABLES-066* for numbers; that says nothing about counts in the text of a value, nor about the
     character behind the number.
4. Which keys and which mouse work in the list of Watch, beyond VARIABLES-080 to 085? *Settled by VARIABLES-112 to VARIABLES-114.*
   **Observed 2026-12-28:**
   - **Esc** while typing a new expression adds nothing and selects the empty row again; while changing one it leaves
     the old expression (2026-12-28-01-20-19.png, 2026-12-28-01-20-23.png). A new expression once needed Esc twice; the
     first press probably closed the completion list (assumed). This confirms what VARIABLES-080 and 083 infer.
   - **F2** opens the text box of the **name** on a watch and that of the **value** on a member below it, each with
     everything selected (2026-12-28-01-20-26.png, 2026-12-28-01-20-49.png). No requirement names F2.
   - **An emptied box** and Enter remove the watch; the row that takes its place is selected (2026-12-28-01-20-33.png).
     Agrees with VARIABLES-083 and 084.
   - **Del** on a member does nothing, and Delete Watch is dimmed in its menu (2026-12-28-01-20-46.png,
     2026-12-28-01-21-39.png). Of two watches selected with Ctrl, both go. Agrees with VARIABLES-084.
   - **Paste** (Ctrl+V or the menu) adds the text of the clipboard at the end; **a text of two lines adds two watches**,
     one for each line, and the first of them is selected (2026-12-28-01-23-49.png). VARIABLES-094 infers one.
   - **Clear All** asks nothing (2026-12-28-01-30-13.png). Agrees with VARIABLES-094.
   - **Dragging from the editor:** the selected text, dropped on the list, is added at the end; the text and its
     selection stay as they are in the editor, which keeps the focus (2026-12-28-01-21-09.png, 2026-12-28-01-21-11.png).
     **Dragging a row of Locals** onto a Watch adds its expression there (2026-12-28-01-29-48.png). No requirement names
     either.
   - **The completion list** has the usual filter row and the box with the signature beside it, and also offers snippets
     such as `for` (2026-12-28-01-19-45.png, 2026-12-28-01-19-52.png).
5. What does the product show for expressions with side effects (VARIABLES-023, VARIABLES-087)? *Settled by VARIABLES-115 to VARIABLES-118.*
   **Observed 2026-12-28:**
   - **When added,** a call without a result such as `hold.Add(7)` runs at once; its value is a sentence that it was
     evaluated and has no value, its type `void`. An assignment `total = 50` runs too and shows 50; `total * 2` in the
     list became 100 with it (2026-12-28-01-20-05.png). Both have the icon of a variable. After that they are dimmed as
     VARIABLES-087 says for calls.
   - **In the next session** such expressions are **not evaluated**: `hold.CountTwice()`, `hold.Add(7)` and `total = 50`
     had, in place of a value, a sentence that the expression has side effects and is not evaluated, no type, the icon
     of a method and the button. They were bright at the first pause and dimmed after the list was changed
     (2026-12-28-01-29-28.png, 2026-12-28-01-29-58.png). VARIABLES-090 says that the expressions are kept, not that
     these wait for the button.
   - **Tooltips:** a dimmed row says that its value is out of date and points to the button; the button says that the
     value may be wrong, why, and that it evaluates again (2026-12-28-01-23-49.png, 2026-12-28-01-24-05.png).
   - The first pause of a new session compares with the last values of the session before: `total * 2`, `round` and
     `total` were red, `far` was not (2026-12-28-01-29-28.png). *Differs from VARIABLES-063,* where a row not known
     before is not red. Rows that were open are closed, as VARIABLES-088 infers.
   - **Edit Value** is dimmed for a calculation such as `total * 2` (2026-12-28-01-23-53.png).
6. What can be done while the program runs and without a session? *Settled by VARIABLES-111.*
   **Observed 2026-12-28:** while it runs, the last row is empty, without "Add item to watch"; a double click and typing
   do nothing and a right click opens no menu; changed values stay red, dimmed (2026-12-28-01-28-06.png,
   2026-12-28-01-28-10.png). Agrees with VARIABLES-089, which does not name the menu. Without a session Ctrl+D, W does
   nothing, and no Watch is shown (2026-12-28-01-29-03.png), so watches cannot be prepared before a start.
7. How do Watch 1 to Watch 4 work together? *Settled by VARIABLES-110.*
   **Observed 2026-12-28:** Debug > Windows > Watch has Watch 1 (Ctrl+D, W), Watch 2, 3 and 4 (Ctrl+Alt+W, then the
   digit; 2026-12-28-01-25-54.png). Watch 2 opened at the left of the group that Watch 1 is in, beside it, not as a tab
   of it (2026-12-28-01-26-12.png). Each has its own expressions, and both were back in the next session
   (2026-12-28-01-29-28.png). Add Watch of the editor and of Quick Watch adds to **Watch 1**, also when an expression
   was typed in Watch 2 last (2026-12-28-01-27-00.png, 2026-12-28-01-25-01.png). Watch 3 and 4 were not opened.
8. How does Quick Watch work (VARIABLES-040, VARIABLES-041)? *Settled by VARIABLES-123.*
   **Observed 2026-12-28.** It is titled "QuickWatch", and the editor's menu has it below Add Watch.
   - **What it starts with:** the selected text, else **only the word** at the caret: `Length` in `list.Length`, which
     then gives an error (2026-12-28-01-25-19.png, 2026-12-28-01-25-29.png). On an operator the box is empty. *Differs
     from VARIABLES-040,* which infers the expression at the caret. The text is evaluated at once and stands selected in
     the box, which has the focus.
   - **Layout** (988 px wide, 2026-12-28-01-24-26.png): "Expression:" with a box and an arrow at its right end; below it
     "Value:" with a list of one watch (Name, Value, Type) without toolbar; at the right Reevaluate (Alt+R) and Add
     Watch (Alt+W) one below the other, and Close in the lower right corner. The title bar has help, maximize and close.
     It is a dialog: the rest of the window waits.
   - **Keys:** Enter evaluates and leaves the dialog open; Enter again evaluates again. The completion list comes while
     typing. **Esc closes the dialog, also while the completion list is open** (2026-12-28-01-24-32.png). The letters
     with Alt are read from the underlines, not tried.
   - **Add Watch** adds the expression to Watch 1 and brings that into view; the dialog stays open. A call in it is
     dimmed then, with its button, because the program's state may have changed (2026-12-28-01-25-01.png).
   - **The arrow** opens the expressions evaluated before, the newest first, also those of an earlier opening in the
     session (2026-12-28-01-25-03.png). No requirement names this.
9. Of which program are the values when several are debugged in one session? In Rustide too of the current one
   (`running-and-stepping.md`, DEBUGRUN-153).
   **Observed 2026-12-29**, with North stopped at a breakpoint and South stopped with it:
   - **Everything follows the current program** (`running-and-stepping.md`, question 19). Locals and Autos show the
     variables of its current frame (2026-12-29-13-01-46.png, 2026-12-29-13-02-04.png). A watch is evaluated anew when
     another program is chosen, and shows that program's value (2026-12-29-13-24-32.png).
   - **The Immediate window** evaluates there too: with South chosen, a name that only North has gives the compiler's
     error that it does not exist in this context (2026-12-29-13-02-18.png).
   - **The value at the pointer:** over a variable in North's source the tip has the value only while North is the
     current program (2026-12-29-13-04-56.png). While South is, the tip is the one of the time without a session, with
     the kind and the type of the variable (2026-12-29-13-04-36.png).
10. What stands in Watch when rows copied in Locals are pasted there? *Settled by VARIABLES-113.*
    **Observed 2026-12-29**, with two rows copied by Ctrl+C (name, value and type, question 3) and Ctrl+V on the
    selected empty row of Watch 1: **each row became a watch of its name alone**, with the value and type of the
    program; nothing of the copied value or type, and no tab, came into the name (2026-12-29-13-24-13.png). While the
    text box of the empty row was open, Ctrl+V showed no text in it (2026-12-29-13-23-49.png, once).
