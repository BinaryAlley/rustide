# Breakpoints

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-19, with a small console program of our own for .NET 8
Sources: the observation; the operator's captures of 2026-12-24 (called "operator's capture" below); and ADR 0006 for what
agents may do

## Summary

A breakpoint pauses the program before a statement runs. The user sets it with a click in the margin or a key, can give
it a condition or a message, and finds all of them in the Breakpoints window. Stages, words and the marks of sources are
those of [running-and-stepping.md](running-and-stepping.md).

## Requirements

### Setting and removing

- **BREAKPOINT-001** (stage 1) — **The breakpoint margin** is the strip of 16 px at the left edge of the editor. With
  the pointer over it a light gray dot shows at the line under the pointer (observed). A click sets a breakpoint there
  (observed); a click on one removes it (inferred).
- **BREAKPOINT-002** (stage 1) — **Toggle Breakpoint** (F9) does the same for the line of the caret (observed). With the
  caret in one of several statements of a line it sets it at that statement (inferred).
- **BREAKPOINT-003** (stage 1) — **Where it goes**: at the first statement that begins on the line; on a line without
  code at the next one below it, or nowhere if there is none (inferred). BREAKPOINT-016 says what counts as a statement.
- **BREAKPOINT-004** (stage 1) — It can be set and changed before, during and after a session (observed before and
  after), moves with the text (observed), and is kept for the solution over a restart, in the user's own file and not in
  the repository (inferred; decision for the place).
- **BREAKPOINT-005** (stage 1) — **Delete All Breakpoints** (Ctrl+Shift+F9) asks first, with Yes as the default and No
  (observed), unless the option is off (OPTDEBUG-001). **Disable All Breakpoints** becomes Enable All Breakpoints when
  all are disabled (inferred).
- **BREAKPOINT-006** (stage 2) — **Undo** of the editor does not touch breakpoints (inferred); the Breakpoints window
  has an undo of its own (observed for its buttons).
- **BREAKPOINT-016** (stage 1) — **What a breakpoint can stand at** (decision, except where marked): each place at which a
  program can pause.
  - A statement, from its first letter to its semicolon. Of one that holds others only its head: `if (…)`, `while (…)`,
    `for (…)`, `foreach (…)`, `switch (…)`, `using (…)`, `lock (…)`, and of `do` the `while (…);` at its end.
  - The opening and the closing brace of a block (operator's capture: a dot at the opening brace of a method).
  - The expression behind `=>`, a field that gets a value, the value of a property, and the head of a constructor.
  - Not a declaration without a value, a comment, a `using` directive, or the head of a method: from there it goes down to
    the opening brace.

  On a line inside a statement that began further up, the breakpoint goes to that statement. The frontend finds the
  statements itself, on a background thread, so a click never waits for the language host. In a file of a language that
  does not say where its statements are, no breakpoint can be set, and the status bar says so.
- **BREAKPOINT-017** (stage 1) — **What is kept** (decision): for each of the last 100 solutions, the file, the place of the
  statement, whether the breakpoint is on, its labels and its group, and the groups, in the file `breakpoints.json` beside
  the user's settings. A breakpoint set
  while no solution is open goes along with the next one that is opened, and is not kept without one. When the solution
  closes, its breakpoints go with it, and opening it again brings them back. A breakpoint stands where its text was when it
  was last changed, saved or closed.
  - **What is kept cannot be read** (decision, 2026-12-25). "Not known" is never "none": what the file has stays as it is, the
    status bar says once that the breakpoints could not be read, and what is set meanwhile is added to them as soon as the file
    can be read. The same holds for what is set before they have been read. Closing the solution, opening another one and the
    exit do not wait for that.
  - **Unsaved edits** (decision, 2026-12-25). When Rustide exits or the solution closes, what is kept is where the statement
    stands in the file on the disk: edits that are not saved are taken back first. The documents close with their solution
    (RECENTSLN-008), but one that Rustide was started with can be changed before its solution opens (SOLSTATE-029): the
    breakpoints then show where their text is now, and saving it puts the lines right.
- **BREAKPOINT-018** (stage 1) — **Edits** (decision). A breakpoint moves with the text before it, grows with text typed
  inside its statement, and stays at the text that replaces its statement. When its statement is deleted and nothing takes
  its place, it goes. Closing a document without saving moves its breakpoints back to where they are in the file. The debugged
  program is still the one that was started, so an edit during a session tells the debugger nothing: a breakpoint keeps the
  line it has in the program, and one that is set after an edit is told at the line which its statement had at the start.
- **BREAKPOINT-019** (stage 1) — **One line, one pause** (decision). The debugger takes only a line and pauses at its first
  statement. Several breakpoints of one line are told as one, and the program pauses for all of them there.

### Look

- **BREAKPOINT-010** (stage 1) — **A breakpoint** is a red dot in the margin and a dark red fill behind exactly its
  statement, whose text turns white (observed). With the caret in its line the fill is a little lighter and has a thin
  border (observed).
- **BREAKPOINT-011** (stage 1) — **Disabled**: a red ring without fill, and around the statement only a thin gray
  border; the text keeps its colors (observed).
- **BREAKPOINT-012** (stage 2) — **With a condition** the dot has a black plus sign (observed); **with an action** it is
  a diamond instead of a dot (observed together with a condition, with the plus sign).
- **BREAKPOINT-013** (stage 1) — **Not bound**: during a session a breakpoint that no loaded code belongs to is drawn as
  a ring with a small warning mark (operator's capture), and its tooltip says why (inferred). The bar of BREAKPOINT-015
  shows there too (operator's capture), with the reason as a line under the place (decision). Its statement has only the
  thin gray border of a disabled one (decision; the capture shows no red fill).
- **BREAKPOINT-014** (stage 1) — The scroll bar shows a small dark red mark for each (observed).
- **BREAKPOINT-015** (stage 1) — **With the pointer on the dot**, after the usual delay, a small bar with the links
  Settings and Disable shows below it, and under that the place, such as "Location: Program.cs, line 10 character 5
  ('Shop.Program.Main(string[] args)')", with the member that holds it (operator's capture). The link under the pointer is
  underlined (operator's capture). The link Settings opens the box of BREAKPOINT-030. On a disabled breakpoint the other link
  reads Enable (decision). The bar stays while the pointer is on the dot or on the bar, and goes with the next key, press
  or scroll (decision).

### Menu

- **BREAKPOINT-020** (stage 1, or as in the table) — **Context menu of the dot** (observed; "—" marks a separator before
  the row):

  | Row | Icon | Shortcut | Stage |
  |---|---|---|---|
  | Delete Breakpoint | dot with a small red cross | | 1 |
  | Disable Breakpoint; Enable Breakpoint if disabled | ring and dot | Ctrl+F9 | 1 |
  | — Conditions... | | Alt+F9, C | 2 |
  | Actions... | | | 2 |
  | Edit labels... | | Alt+F9, L | 1 |
  | — Add to Breakpoint Group ▸, with the row New breakpoint group... (operator's capture) and those of BREAKPOINT-068 | | | 1 |
  | — Export... | arrow | | 1 |

  A right click on the margin beside a line without a breakpoint opens the menu of BREAKPOINT-100.

### Settings of a breakpoint

- **BREAKPOINT-030** (stage 2) — Settings, Conditions and Actions open **Breakpoint Settings** inside the editor, below
  the breakpoint's line, over the whole width, like an embedded definition (observed for Conditions). The text below
  moves down. At the top right is a tab "Breakpoint Settings" with a close button (observed). The fill is dark blue with
  a blue line above and below while it has the focus, and gray otherwise (observed).
- **BREAKPOINT-031** (stage 2) — **It holds**, from top to bottom (observed):
  - "Location:" with a link naming file, line and character, and whether the source must match;
  - the check box Conditions, with a row per condition: kind, comparison and text. Add Condition adds one;
  - the check box Actions, with a message for the Output window and the check box Continue code execution, which is on
    at first;
  - the check box Disable breakpoint once hit;
  - the check box Only enable when the following breakpoint is hit, with a list of the others;
  - the button Close, in the accent color (Ctrl+Enter by its tooltip).
- **BREAKPOINT-032** (stage 2) — **Kinds of conditions**: an expression of the program that is true (observed:
  "Conditional Expression", "Is true") or that has changed (documentation); the hit count, equal to, a multiple of, or at
  least a number (documentation); and a filter for threads or processes, stage 3 (documentation). All must hold.
  BREAKPOINT-081 says when they do.
- **BREAKPOINT-033** (stage 2) — **Saving**: a click elsewhere takes over the text, which then shows as a link with a
  cross that removes it (observed); Enter does so too (inferred). A click on the link edits it again, and Cancel beside
  the box drops the change (observed for the button). There is no other step to save (observed).
- **BREAKPOINT-034** (stage 2) — **The message** may hold `{expression}`, whose value is put in, and names such as
  `$FUNCTION` (observed in the hint). It goes to Output, source Debug (inferred). BREAKPOINT-084 says what it holds.
- **BREAKPOINT-035** (stage 2) — A condition that cannot be evaluated pauses the program and says what is wrong
  (documentation; BREAKPOINT-083). In the settings it is marked as a wrong field (decision).
- **BREAKPOINT-036** (stage 2) — The settings stay open when a session starts (observed). Esc closes them (observed 2026-12-25;
  BREAKPOINT-096).

### The box Breakpoint Settings

- **BREAKPOINT-090** (stage 2) — **Place and size** (operator's captures of 2026-12-24, except where marked). The box stands
  between the breakpoint's line and the next one, from the left edge of the text to the vertical scroll bar. It is as high as
  its content: a row more when a condition is added, a row less when one goes. Its room is as many whole rows of the text as
  it takes to hold that (decision, as PEEK-004). It keeps its height in pixels when the text is zoomed or its rows get another
  height, stays below its line when lines are inserted or deleted above it, and follows its breakpoint to another line
  (decision). Opening it scrolls no further than it takes to show it (decision). Each document has at most one; opening one
  for another breakpoint of the document closes the first, and so does a peek view, as the box closes a peek view (decision;
  PEEK-018). It closes when its breakpoint is removed or its document closes (decision). The button Close has the accent
  color: fill #403582, no border, its text as in other buttons (operator's capture 2026-12-24-18-49-00).
- **BREAKPOINT-091** (stage 2) — **Strip and tab** (operator's captures). Above the box is a strip in the color of the text's
  background, with the tab "Breakpoint Settings" and its cross at the right end, as the file's tab of a peek view (PEEK-009).
  The cross closes the box, with the tooltip "Close" (decision). A line in the blue of the peek view closes the box at the top
  and at the bottom.
- **BREAKPOINT-092** (stage 2) — **Rows of conditions** (operator's captures and observation of 2026-12-25, except where marked).
  A row has a list for the kind, a list for the comparison, and the text. While it is edited the text is in a box with an
  example, and the link Cancel stands behind it. Once it is taken over, the lists have no fill, the text is a link with a cross
  behind it, and "Saved" stands there for a moment, which is two seconds (decision). A second row begins with "And". An
  expression stands above a hit count (decision). One row is edited at a time: until its text is taken over, **Add condition**
  is dimmed, and it is not there once there is an expression and a hit count (decision; BREAKPOINT-080). The check box
  Conditions is checked while there is a row. Checking it adds a row to edit; clearing it removes all conditions (decision).
  When a row is taken over whose text did not change, nothing changes (decision).
- **BREAKPOINT-093** (stage 2) — **Lists** (observation of 2026-12-25, except where marked). Kinds: Conditional Expression, Hit
  Count, and Filter, which is red (stage 3). A kind that another row has is left out (decision). Comparisons: "Is true" and
  "When changed" for an expression; "=", "Is a multiple of" and ">=" for a hit count. Another comparison of a condition that is
  taken over is saved at once. Another kind makes the row one that is edited, with an empty text, and the old condition stays
  until the new one is taken over (decision). The empty box shows "Example: x == 5" or "Example: 5".
- **BREAKPOINT-094** (stage 2) — **Actions** (operator's captures, except where marked). Checking Actions shows two rows: "Show a
  message in the Output Window:" with a text box, whose example is a message with `$FUNCTION` and an expression in braces, a
  sign that tells in its tooltip what a message can hold, and the link Cancel; and the check box Continue code execution, which
  is on at first. The text is taken over and shown as that of a condition. Clearing Actions removes the message (decision).
- **BREAKPOINT-095** (stage 2) — **Only enable when the following breakpoint is hit** (operator's capture, except where marked).
  Checking it shows a list behind it, empty at first. The list has the other breakpoints, each with its file, line and
  character, in the order of file and place; one that waits for this breakpoint, also through others, is left out (decision).
  Choosing one saves it at once. Clearing the check box lets the breakpoint wait for none (decision).
- **BREAKPOINT-096** (stage 2) — **Keys** (observation of 2026-12-25 for Enter and Esc; the tooltip of Close for Ctrl+Enter;
  decision for the rest). The box takes the keyboard when it opens: the text to edit has it when there is one, otherwise the
  first check box. Tab and Shift+Tab go around all its controls. Space and Enter press the one that has the focus; in a text box
  Enter takes the text over. Esc in a text box drops what is edited there: a new condition goes, and a changed one is as before.
  Esc anywhere else closes the box, and Esc in an open list closes the list. Ctrl+Enter closes the box from everywhere in it. A
  press in the text gives the keyboard back to the document, and leaves the box open. When the box closes while it has the
  keyboard, the document's text gets it.
- **BREAKPOINT-097** (stage 2) — **Shortcuts while the box has the keyboard** (decision). What is typed goes into the text box
  alone. A shortcut that acts on the document's text, its caret or its breakpoints does nothing: those of the editor, of
  Quick Find, of breakpoints and of running the tests at the caret. All others work as everywhere, such as those for
  windows, for saving and for the debugged program. Undo, Cut, Copy, Paste and Select All act on the text box.
- **BREAKPOINT-098** (stage 2) — **Closing with a text that is not taken over** (decision). An empty text is dropped. Any other is
  taken over first. When it makes no sense, the box stays open, the text box gets a border in the color of wrong input, and
  the reason stands below the row, in the words of the command (BREAKPOINT-087). A text that loses the focus is taken over in the same way
  (BREAKPOINT-033); an empty one stays as it is then. Esc drops it, so a wrong text never holds the box open for good.
  The same holds when something else is about to take the place of the box (decision, 2026-12-25): its text is taken over first,
  and when that makes no sense, a peek view does not open and the reason shows. A document that closes and the exit take a text
  over too, but drop one that makes no sense without a question, as any other entry that is not finished.
- **BREAKPOINT-099** (stage 2) — **Location** (operator's captures, except where marked). The link reads such as "Program.cs, Line:
  55, Character: 5, Must match source"; the last part is there while the option OPTDEBUG-025 is on (decision). A click shows
  the statement and puts the caret there (decision; the captures do not show what it does).
- **BREAKPOINT-100** (stage 2) — **Menu of the empty margin** (operator's capture 2026-12-24-18-50-20). A right click in the margin
  beside a line without a breakpoint opens a menu with four rows, each with its glyph (BREAKPOINT-101): Insert Conditional
  Breakpoint, Insert Tracepoint, Insert Temporary Breakpoint and Insert Dependent Breakpoint. Their commands are
  `debug.insert-conditional-breakpoint`, `debug.insert-tracepoint`, `debug.insert-temporary-breakpoint` and
  `debug.insert-dependent-breakpoint`, with `file` and `line` as BREAKPOINT-053 says. Each sets a breakpoint as
  `debug.set-breakpoint` does. The first opens the box with a condition to edit, the second with a message to edit, and the
  fourth with the list of BREAKPOINT-095. The third switches Disable breakpoint once hit on and opens nothing (operator's
  capture 2026-12-24-18-51-20). When the box is closed without a condition, a message or a breakpoint to wait for, a plain
  breakpoint stays (decision). Where a breakpoint stands already at the statement, that one is changed (decision).
- **BREAKPOINT-101** (stage 2) — **Glyphs** (operator's captures, except where marked). A breakpoint with a message is a diamond,
  every other one a dot. On it stands a plus sign with a condition, an arrow that points up to the right when it waits for
  another breakpoint, and the hand of a clock in a ring when it is switched off once hit; with several of these the first in
  this order (decision). Disabled, the same shape is a ring without fill with the same sign in its color (decision). One that is
  not bound shows its shape and the warning mark alone (decision). The Breakpoints window has the same glyphs.
- **BREAKPOINT-102** (stage 2) — **Commands of the box** (decision). `debug.breakpoint-settings`, `debug.breakpoint-conditions` and
  `debug.breakpoint-actions` take `file`, `line` and `character` as BREAKPOINT-105 says, open the document if need be, put the
  caret at the breakpoint and open its box: the first as it is, the others with a condition or the message to edit, unless the
  breakpoint has one. Without arguments the first acts on the selected breakpoint of the Breakpoints window while that has the
  keyboard, and otherwise all act at the caret. `debug.close-breakpoint-settings` (Ctrl+Enter in the box) closes the box of
  `file`, or of the active document, as BREAKPOINT-098 says. `debug.choose-breakpoint-condition` chooses in the lists of a row:
  `row` is the kind that it has, `expression` or `hitCount`; with `kind` it gets another one, and with `comparison`, which is
  `isTrue`, `hasChanged`, `equal`, `multiple` or `atLeast`, another comparison. Everything that the box saves goes through the commands of
  BREAKPOINT-087, so whatever a person does there can be done with these alone. Only a text that is taken over because the box
  goes (BREAKPOINT-098) is saved without one, in the same way, since an ending Rustide runs no command.
- **BREAKPOINT-103** (stage 2) — **The state** `debug.breakpoint-settings` (decision) has `boxes`, the open ones: `file`, `line`,
  `character` and `location`; `rows`, how many rows of the document the box takes; `hasKeyboard`; `conditions`, each with
  `kind`, `comparison`, `text` and `isEditing`; `canAddCondition`; `message`, null or with `text`, `continue` and `isEditing`;
  `isDisabledOnceHit`; `isWaiting`, whether the check box of BREAKPOINT-095 is checked, with `waitsFor`, null or the `file`,
  `line` and `character` of the other breakpoint, and `canWaitForCount`, how many the list has. What is edited has `problem` while
  its text makes no sense.
- **BREAKPOINT-104** (stage 2) — **Agents and the box** (decision; BREAKPOINT-055, BREAKPOINT-088, ADR 0006). An agent opens, reads
  and closes only the box of a file that it may use. Of any other it learns nothing: the state leaves the box out, and a
  command says what it says without one. What the breakpoint waits for is left out, and its check box is clear, when the other
  breakpoint is in a file that the agent may not use, and such breakpoints are neither listed nor counted. Opening a box and
  the commands of BREAKPOINT-100 need no permission. `debug.choose-breakpoint-condition` always needs **Run Programs**. The text boxes
  are changed by the user alone, so no command of an agent puts text there that the user would then save. Closing takes over
  what the user has typed on behalf of whoever closes: without **Run Programs** an agent cannot close a box with such a text. When an agent takes the focus out of the
  box, by opening a file for example, the text of the user is taken over on behalf of the user (decision, 2026-12-25): it is what the user wrote, and would be at any other loss of the focus.
- **BREAKPOINT-105** (stage 2) — **One of several on a line** (decision). The commands of BREAKPOINT-087 and those that open the box
  also take `character`, the place in the line at which the breakpoint begins, as BREAKPOINT-074 has it. With it they act on
  that breakpoint alone. Without it those of BREAKPOINT-087 act on all that begin on the line, as before, and those that open the box on
  the one at the caret, or else the first. `debug.set-breakpoint-dependency` takes `awaitedCharacter` in the same way.
- **BREAKPOINT-106** (stage 2) — **The submenu Breakpoint of the editor's context menu** (operator's capture
  2026-12-30-11-24-30, except where marked; EDCTX-010). For the line of the main caret it has five rows, each with its
  glyph: Insert Breakpoint (`debug.set-breakpoint`), and the four rows of BREAKPOINT-100. Insert Temporary Breakpoint has
  the shortcut Shift+Alt+F9, T and Insert Dependent Breakpoint Shift+Alt+F9, D, which work in the text editor at the caret
  as well; the menu of the margin shows them too, as they are those of the commands (decision). On a line where a
  breakpoint begins the submenu has the rows of BREAKPOINT-020 in their place (decision). It is dimmed (NOTDONE-007) where
  no breakpoint can be: in a file whose language does not say where a program can pause, in a document without a file, on a
  side of a comparison whose lines are not those of the file (COMPARE-036), and for an agent in a file that is closed to
  it (BREAKPOINT-055; decision). On the side of a comparison that is the open document it has the same rows as in the
  editor of the file (observed 2026-12-30).

### What the settings do

"(documentation)" marks what Microsoft's public pages on breakpoints and on tracepoints
(<https://learn.microsoft.com/en-us/visualstudio/debugger/using-breakpoints> and `/using-tracepoints`, read on 2026-12-24) say.

- **BREAKPOINT-080** (stage 2) — **What a breakpoint holds** besides its place and whether it is on (decision, after
  BREAKPOINT-031): at most one expression, which must be true or must have changed; at most one condition on the hit count,
  with a number from one on; a message, with whether the program goes on after it, which it does at first; whether it is
  switched off once hit; and at most one other breakpoint that it waits for. All of it is kept in the file of BREAKPOINT-017.
  An expression and a message have at most 4,096 characters and no line end or other control character. What the file holds
  and breaks these rules is left out, and the breakpoint stays without it.
- **BREAKPOINT-081** (stage 2) — **When a breakpoint is hit** (decision, except where marked). It is hit when the program
  reaches it and its expression holds; without an expression, each time the program reaches it. Each hit is counted, and the
  condition on the hit count looks at that number, the present hit included. An expression that must have changed holds the
  first time that it is evaluated in a session (documentation, for managed code), and then each time its value is written
  differently from the time before. When all conditions hold, the breakpoint **takes effect**: it writes its message, and
  pauses the program unless it has a message after which the program goes on.
  - Nothing of this is lost when Continue, a step or Run To Cursor comes so soon after the pause that Rustide has not looked at the breakpoints there
    yet. The program then runs on as soon as it has: the session stays paused until then, a second such command is refused as in DEBUGRUN-075, and Stop
    ends the session at once. In a session without breakpoints nothing waits (decision, 2026-12-25).
- **BREAKPOINT-082** (stage 2) — **While Rustide decides** (decision) the session stays as it was: running, with no change
  of the state, the document or the window in front.
  - A place where several breakpoints are pauses when one of them does. A pause for another reason, such as an exception or
    the end of a step, stays one; breakpoints at the place where a step ends are hit there too, unless the step has only come
    back to the caller, which is then in the middle of its statement.
  - A step that comes past a breakpoint that does not pause goes on to its own end. When Rustide cannot tell how far the step
    had come, the program pauses at the breakpoint.
  - Break All while Rustide decides pauses the program where it is, once the expression that is being evaluated has ended. Stop
    ends the session at once.
- **BREAKPOINT-083** (stage 2) — **Evaluating** (decision). Expressions run code of the program. The debugger gives up each
  one after a few seconds, so none holds the program up for ever. One that fails, is given up, or is to be true and is
  neither true nor false pauses the program (documentation, for a condition that is not valid). The status bar then says
  that a condition or a message could not be evaluated and that the output "Debug" tells why, without the expression, and the
  output "Debug" has the reason of the debugger, once: what the debugger writes about it on the error stream besides is left out. A program that writes
  such words itself keeps its text (decision, 2026-12-25).
  - A condition or an expression in a message that must not go to the debugger (DEBUGRUN-151) counts as one that fails, also
    when it was read from the file of BREAKPOINT-017: the program pauses where it is first needed, and the output "Debug" has
    our own reason. The debugger is told such a breakpoint without its condition, so that it stops there and Rustide
    decides; the breakpoint is never treated as one that has no condition (decision, 2026-12-28).
- **BREAKPOINT-084** (stage 2) — **What a message holds** (documentation for the names and the braces; decision for the
  rest). `{expression}` becomes the value as the debugger writes it; `{{` and `}}` are a brace. `$FUNCTION` is the function,
  `$CALLER` the one that called it, `$CALLSTACK` the functions from the newest on, with " < " between them, `$TID` and `$TNAME`
  the number and the name of the thread, `$PID` and `$PNAME` those of the process. `$ADDRESS` and `$TICK` are documented too, but
  the debugger does not tell them, so a message with one is refused. Any other `$` stays as it is. A brace without its
  partner and empty braces are refused. The message is one line in the output "Debug".
- **BREAKPOINT-085** (stage 2) — **Disable once hit** (documentation): the breakpoint is switched off when it takes effect. It
  stays in the list, and works again once it is switched on.
- **BREAKPOINT-086** (stage 2) — **Waiting for another breakpoint** (documentation, except where marked). The breakpoint does
  nothing until the other one has taken effect in the session, and from then on to the end of the session works as usual.
  In the next session it waits again (decision). When the other one is deleted, it waits no longer. Until then its binding is
  `pending` (decision). A breakpoint cannot wait for itself, also not through others (decision).
- **BREAKPOINT-087** (stage 2) — **Commands** (decision). Each takes `file` and `line` as BREAKPOINT-053 says, or neither, and
  changes the breakpoints that begin on the line. Each sets all that it is about, so with none of its other arguments it
  clears it.
  - `debug.set-breakpoint-conditions`: `expression` with `when`, which is `isTrue` (without it) or `hasChanged`; and `hits`,
    which is `equal`, `multiple` or `atLeast`, with `count`.
  - `debug.set-breakpoint-action`: `message`, and `continue`, which is `true` (without it) or `false`.
  - `debug.set-breakpoint-once-hit`: `on`, which is `true` or `false` (without it).
  - `debug.set-breakpoint-dependency`: `awaitedFile` and `awaitedLine`, where the first breakpoint of the line is meant.

  BREAKPOINT-105 says how they act on one of several breakpoints of a line.

  What makes no sense is refused with the reason, and nothing changes then. No message repeats an expression or names a file.
- **BREAKPOINT-088** (stage 2) — **What agents may do** (decision; BREAKPOINT-052, ADR 0006). An agent needs **Run Programs** for
  the conditions and the action, also to clear them; for the other two commands when the breakpoint has an expression or a
  message; and to switch such a breakpoint on, with whatever command. Switching off and removing run nothing and need no
  permission. An agent may use both breakpoints of a dependency only in files that it may use (BREAKPOINT-055).
  - Only what a command really switches on counts: a breakpoint that is on already needs nothing, also in a group (decision, 2026-12-25).
  - When a breakpoint waits for one that the agent may not use, `debug.set-breakpoint-dependency` is refused for it, also to clear it, so that a setting
    of the user is not lost unseen. A circle through such a breakpoint is refused in the same words, which name nothing: "Only the user can change what this
    breakpoint waits for." That something is there may be told, what it is may not (decision, 2026-12-25).
  - A permission that a command always needs is asked for before anything else (ADR 0006, MCPOPTIONS-040), as for the conditions and the action. Where the need
    depends on the breakpoint or on what a file says, the refusal about a file comes first, and the one about a hidden breakpoint comes last (decision, 2026-12-25).
- **BREAKPOINT-089** (stage 2) — **State** (decision). An entry of `debug.breakpoints` has, only where the breakpoint has them,
  `expression` with `when`, `hitCondition` with `hits` and `count`, `message` with `continue`, `isDisabledOnceHit`, and `waitsFor`
  with file and line. When an agent may not use the file of the awaited breakpoint, `waitsFor` is left out.

### The Breakpoints window

- **BREAKPOINT-040** (stage 1) — **Breakpoints** (Ctrl+D, B; `view.breakpoints`) is a tool window that lists all
  breakpoints of the open solution, one in a row: a check box that switches it on and off, its glyph as in the margin, and
  its place, such as "Program.cs, line 10 character 5" (observed). Its tab stands below the documents, behind that of the
  Task List (operator's capture). It is closed at first (decision). BREAKPOINT-060 says which columns follow.
- **BREAKPOINT-041** (stage 1; what is marked "red" is in the not-implemented red) — **Toolbar**, from left to right
  (operator's captures; "—" marks a separator before the control):

  | Control | Command | Shortcut | Enabled |
  |---|---|---|---|
  | New ▾, a text without an icon: Breakpoint group..., Function Breakpoint... (red), Data Breakpoint... (red) | `debug.new-breakpoint-group`, `debug.new-function-breakpoint`, `debug.new-data-breakpoint` | Ctrl+G; Ctrl+K, B; none | always |
  | — Delete | `breakpoints.delete` | Alt+F9, D | with a selected row |
  | — Delete All | `breakpoints.delete-shown` | | with a breakpoint shown |
  | Disable All; Enable All when all that are shown are disabled | `breakpoints.disable-shown`, `breakpoints.enable-shown` | | with a breakpoint shown |
  | — Undo, Redo (red) | `breakpoints.undo`, `breakpoints.redo` | | |
  | — Go To Source Code | `breakpoints.go-to-source` | Alt+F9, S | with a selected breakpoint |
  | Go To Disassembly (red) | `breakpoints.go-to-disassembly` | Alt+F9, A | |
  | — Show Columns ▾, a text without an icon (BREAKPOINT-061) | | | always |
  | — Export | `breakpoints.export-shown` | | with a breakpoint shown |
  | Import | `breakpoints.import` | | with a solution open |
  | at the right end the search box, "Search (Ctrl+E)" | `breakpoints.search` | Ctrl+E goes to it | always |

  Each button has a tooltip with its name in our words and its shortcut.
- **BREAKPOINT-042** (stage 1) — A double click or Enter shows the statement in the editor; on the row of a group it opens
  or closes the group (decision). Del removes what is selected (inferred), Space switches the selected rows (BREAKPOINT-074),
  Right and Left open and close a group, and Ctrl+A selects all rows (decision).
- **BREAKPOINT-060** (stage 1) — **Columns**, from left to right (operator's captures; the texts observed): Name; Labels,
  with a comma between two; Condition, such as "when 'round == 3' is true" or "when 'total' has changed" (the second is a
  decision), which is empty without an expression; and Hit Count, "break always" or, with a condition on it, "break at hit 3",
  "break at every multiple of 3 hits" or "break from hit 3 on" (decision), during a session with the number of hits, as in
  "break always (currently 1)". File, with
  the whole path, is hidden at first. The user arranges the columns as [../shell/list-columns.md](../shell/list-columns.md)
  says, except that Name is always shown and always first, because the tree is in it (decision).
- **BREAKPOINT-061** (stage 1) — **Show Columns ▾** lists (operator's capture) Name with a check mark and dimmed,
  Condition, Labels, Hit Count, Filter, When Hit, Language, Function, File, Address, Data and Process. A row shows or
  hides its column. Filter, When Hit, Language, Function, Address, Data and Process say what Rustide does not know of a
  breakpoint yet; their rows are red and do nothing.
- **BREAKPOINT-062** (stage 1) — **Menu of a row** (operator's captures; "—" marks a separator before the row). It acts on
  the selected rows; a right click on a row that is not selected selects it alone. Shift+F10 and the menu key open it below the
  row that was selected last, as in the other lists, and do nothing while no row is selected (decision, 2026-12-25).

  | Row | Command | Shortcut |
  |---|---|---|
  | Delete | `breakpoints.delete` | Alt+F9, D |
  | — Go To Source Code | `breakpoints.go-to-source` | Alt+F9, S |
  | Go To Disassembly (red) | `breakpoints.go-to-disassembly` | Alt+F9, A |
  | — Settings... (BREAKPOINT-102) | `debug.breakpoint-settings` | F2 |
  | Edit labels... | `breakpoints.edit-labels` | Alt+F9, L |
  | — Export selected... | `breakpoints.export-selected` | |
  | — Sort by ▸ (BREAKPOINT-063) | `breakpoints.sort` | |
  | Add to Breakpoint Group ▸ (BREAKPOINT-068) | | |

- **BREAKPOINT-063** (stage 1) — **Sorting.** Sort by ▸ holds Disable sorting; Name, Condition, Label and Hit Count; and
  Sort Ascending and Sort Descending, with check marks at what holds (operator's capture). At first the list is sorted by
  name, ascending (operator's capture). By name means by the name of the file, then by its path, then by the place in it,
  so that line 9 comes before line 10; equal ones of another column follow in that order too (decision). Without a sorting
  the breakpoints stand in the order in which they were set, and the two directions are dimmed (decision). A click on a
  heading sorts by it as in the other lists. The sorting is not kept over a restart (decision).
- **BREAKPOINT-064** (stage 1) — **Search.** The list shows the breakpoints that have the text in one of the columns shown,
  whatever its capitals, and the groups that hold such a one or have the text in their name, with all that is shown of them
  open (decision). It searches while the user types. Esc empties the box, and leaves it when it is empty (decision). When
  nothing is found the list says so in place of rows. Delete All, Disable All, Enable All and Export act on what the search
  leaves, as their observed names say ("matching the current search").
- **BREAKPOINT-065** (stage 1) — **Delete All** in the window asks as BREAKPOINT-005 says, with a text that names what the
  search leaves if there is a search, and leaves the groups (decision). Deleting selected rows does not ask (inferred).
  Deleting a group deletes no breakpoint: those in it stand outside of any group then (decision, so that nothing the user
  does not see is lost in a closed group).
- **BREAKPOINT-066** (stage 1) — **Groups** (operator's captures). A group has a row with an arrow that opens and closes it,
  a check box, a glyph of two dots and its name; its breakpoints stand below it, one level further in. The groups stand by
  name, and among the rows that are sorted by name in their place, otherwise behind the others (decision). The check box is
  checked when all of its breakpoints are on, unchecked when none is or it has none, and filled when some are; a click
  switches all of them on, or off when all are on (decision). A breakpoint is in one group or in none (decision). A group
  may be empty. Which groups are closed is remembered with the solution (SOLSTATE-043; revised 2026-12-30).
- **BREAKPOINT-067** (stage 1) — **The dialog New Breakpoint Group** (operator's capture), drawn in Rustide's theme: "Name:"
  with a text box that has the focus, the check box "Only enable when the following breakpoint is hit:", which is red until
  a group can wait for a breakpoint, and OK and Cancel. OK is dimmed while the name cannot be used. A name is one line of 1 to 100 characters
  without the spaces around it. A name that a group has already, whatever its capitals, means that group, so nothing new is
  made and nobody is told that there was one (decision; an agent must not learn of a group outside its folders).
- **BREAKPOINT-068** (stage 1) — **Add to Breakpoint Group ▸** holds New breakpoint group... (operator's capture), which
  opens the dialog and puts the selected breakpoints into the group; below a separator a row for each group, with a check
  mark at the one that all selected breakpoints are in; and, when one of them is in a group, No group (decision).
- **BREAKPOINT-069** (stage 1) — **Edit labels...** opens the dialog Edit breakpoint labels (observed 2026-12-29, open
  question 4), drawn in Rustide's theme (THEMEDARK-663). From the top: "New label:" with an empty text box that has the
  focus and the button Add at its right; "Existing labels:" with a list of every label that a breakpoint has, by name, each
  with a check box; OK and Cancel.
  - **The check boxes** (observed for one breakpoint; decision for several): checked for a label that all selected
    breakpoints have, filled for one that some of them have, unchecked for the others. A click on the check box, or Space on
    the row that the arrow keys chose, takes a checked label away and gives any other one to all of them.
  - **Add** puts the text into the list as the last label, checked, and empties the box (observed), which has the keyboard then,
    because Add is dimmed (decision, 2026-12-30). A label that is in the
    list already, whatever its capitals, is checked there. A comma stands between two labels (decision). Add is dimmed
    while the box has no text that can be a label (observed for the empty box).
  - **OK**, and Enter in the box, give a text in the box as Add does, and then every selected breakpoint the checked labels.
    They take the unchecked ones from it, and leave a filled one as it is. Nothing changes before (all observed for one
    breakpoint). OK is dimmed while the text in the box cannot be used.
  - A label is 1 to 100 characters without a comma or a line break; a breakpoint has at most 20, each once, whatever its
    capitals. A label that no breakpoint has any more is not in the list (decision).
  - An agent finds in the list the labels of the breakpoints that it is given and those that were added in the dialog
    (BREAKPOINT-076); for another one it is told that there is no such label.
- **BREAKPOINT-070** (stage 1) — **Many breakpoints** (decision). With 10,000 breakpoints the list scrolls as with ten:
  only the rows in view are drawn, and every change of many at once costs one pass over them. Typing in a document with
  breakpoints marks the breakpoints of that document again and those of no other, during a debugging session as well as
  without one, so that 20 open documents with 500 breakpoints each keep typing within 16 ms (AGENTS.md rule 46; decision,
  2026-12-25).

### Export and import

- **BREAKPOINT-071** (stage 1) — **Export** asks with the dialog of the operating system for the file to write, whose name
  is at first that of the solution with the ending `.breakpoints.json` (decision). It writes the breakpoints that the search
  leaves, the selected ones and those of selected groups, or, from the menu of the dot, those of the line. The format is our
  own (decision): one JSON object with `kind`, which is `rustide-breakpoints`, `format`, which is 1, `groups`, the names of
  the groups that these breakpoints are in, and `breakpoints`, each with `file`, the path from the folder of the solution
  with `/` between its parts, `line`, `column`, `endLine`, `endColumn`, `isEnabled`, and `labels` and `group` where it has
  any. Its settings (BREAKPOINT-080) are there too where it has any: `expression` with `when`, `hits` with `count`, `message`
  with `continue`, `isDisabledOnceHit`, and `waitsFor`, the place in the list, counted from one, of the breakpoint that has to
  be hit before; when that one is not exported, it waits for none. A breakpoint in a file outside the folder of the solution is
  left out, and the status bar says how many were. Without
  a solution, or with nothing to write, nothing is written. The file is written as a whole or not at all.
- **BREAKPOINT-072** (stage 1) — **Import** asks with that dialog for the file to read and adds its breakpoints to the ones
  there are. Where one stands already, that one stays as it is (decision). The status bar says how many were added and how
  many were left out. A group comes with the breakpoints that are new in it, so one without such a breakpoint is not added; one
  that is there already, whatever its capitals, takes them in. The groups of the file are opened (decision, 2026-12-25).
- **BREAKPOINT-073** (stage 1) — **An imported file is hostile input** (AGENTS.md rule 48; decision). It is read on a
  background thread. It is refused as a whole, and nothing changes, when it is larger than 8 MiB, is not UTF-8 text with one
  JSON object, has another `kind`, or a `format` that this Rustide does not know. Of the rest only what makes sense is taken:
  at most 10,000 breakpoints and 1,000 groups, names and labels within the limits of BREAKPOINT-067 and BREAKPOINT-069, and
  places whose end lies behind their start. A setting that makes no sense is left out while its breakpoint stays, and where
  some wait for each other in a circle, the first of them waits for none (BREAKPOINT-086). A `file` has to lead down from the folder of the solution: one that is absolute,
  names a drive, a server, a device, a stream or a pipe, or has a part `..` is left out, and so is one that leads out of the
  folder over a link. No file that is named there is opened. No message repeats a text of the file.

### Automation

- **BREAKPOINT-050** (stage 1) — Commands to set, remove, enable and disable a breakpoint take a file and a line, and
  work headless and through MCP (AGENTS.md rules 22, 61 and 62). In stage 2 commands of their own do so for the settings
  (BREAKPOINT-087).
- **BREAKPOINT-051** (stage 1) — **State**: each with file, line, character, enabled, bound or why not, condition,
  action and the number of hits.
- **BREAKPOINT-052** (stage 1) — Setting a breakpoint needs no permission. One with a condition or message runs code of
  the program, which happens only in a session, so an agent needs **Run Programs** (BUILDBASE-054) to set or change such
  a one (decision; BREAKPOINT-088).
- **BREAKPOINT-053** (stage 1) — **Commands** (decision). `debug.toggle-breakpoint`, `debug.set-breakpoint`,
  `debug.remove-breakpoint`, `debug.enable-breakpoint`, `debug.disable-breakpoint` and `debug.switch-breakpoint` (Ctrl+F9),
  which disables them or enables them when all are disabled, take `file` and `line`, counted
  from one, both or neither; with neither they act at the caret. The first two set a breakpoint as BREAKPOINT-003 says. The
  others act on the breakpoints that begin on the line, and fail when there is none. Setting one where one is, or switching
  one on that is on, changes nothing and is no failure. The statement is looked up after the command has returned; when the
  line has none, or the file does not exist or cannot be read, the status bar says so. A line beyond the end of an open
  document fails at once. No message names the file.
- **BREAKPOINT-054** (stage 1) — **All of them** (decision). `debug.delete-all-breakpoints`, `debug.disable-all-breakpoints`
  and `debug.enable-all-breakpoints` touch what the user has set in every file, so an agent needs **Run Programs**. When an
  agent deletes all, the user is always asked, whatever the option says; an agent cannot answer the question, and the Yes of
  the user deletes every breakpoint. For an agent the other two switch only the breakpoints in files that it may use, and the
  answer says that others stay as they are, in the same words whether there are some or not.
- **BREAKPOINT-055** (stage 1) — **Files of agents** (decision; AGENTS.md rule 63). An agent sets, changes and reads
  breakpoints only in files that it may use. Any other file is refused in the same words, whether or not it exists or has a
  breakpoint, also when a link leads there, and the state says nothing of the breakpoints that it leaves out.
- **BREAKPOINT-056** (stage 1) — **The state** `debug.breakpoints` (decision) lists the breakpoints by file and place: file,
  line and character counted from one, whether it is enabled, its binding (`none` without a session, `pending`, `bound` or
  `notBound`) with the reason, and how often it was hit in this session (BREAKPOINT-081). BREAKPOINT-089 adds its settings.
- **BREAKPOINT-057** (stage 1) — **Settings** (decision; OPTDEBUG-001). `debug.confirm-delete-all-breakpoints`, on at
  first, is the option of BREAKPOINT-005. The breakpoints follow `debug.highlight-statements` too, as the next statement does
  (OPTDEBUG-026): off, the statements have neither fill nor border, and the dots stay (observed 2026-12-23).
- **BREAKPOINT-074** (stage 1) — **Commands of the window** (decision), besides those of BREAKPOINT-041 and BREAKPOINT-062.
  All work without a window. A breakpoint is named by `file`, `line` and `character`, as the state gives them; the
  character can be left out when only one breakpoint begins on the line. It has no number of its own in arguments or state,
  because a gap in the numbers would tell an agent that there are others:

  | Command | Arguments |
  |---|---|
  | `breakpoints.select-row` | a breakpoint, or `group`, a name; `selection`: only, toggle or range |
  | `breakpoints.select-all`, `breakpoints.focus-search` | |
  | `breakpoints.toggle-group` | `group`: opens it or closes it |
  | `breakpoints.set-enabled` | a breakpoint or `group`, and `on`: true or false |
  | `breakpoints.switch-selected` (Space) | switches the selected breakpoints and those in selected groups on, or off when all are on |
  | `breakpoints.go-to-source` | a breakpoint, or nothing for the selected one |
  | `breakpoints.search` | `text` |
  | `breakpoints.sort` | `column`: name, labels, condition, hit-count or file, and `direction`: up, down or none; one of the two can be left out while the list is sorted |
  | `breakpoints.toggle-column`, `breakpoints.move-column`, `breakpoints.set-column-width` | as LISTCOL-011 |
  | `breakpoints.open-new-menu`, `breakpoints.open-columns-menu` | |
  | `breakpoints.add-to-new-group`, `breakpoints.add-to-group` | `group` for the second; an empty one means no group |
  | `breakpoints.set-dialog-text`, `breakpoints.confirm-dialog`, `breakpoints.cancel-dialog` | `text` for the first; for the dialogs of BREAKPOINT-067 and BREAKPOINT-069 |
  | `breakpoints.add-dialog-label`, `breakpoints.toggle-dialog-label` | `label` for the second; Add and the check boxes of the dialog of BREAKPOINT-069 |
  | `breakpoints.export-shown`, `breakpoints.export-selected`, `breakpoints.import` | `path`, or nothing for the dialog. An existing file is not replaced by a path given here |

  The rows of the menu of the dot are `debug.edit-breakpoint-labels`, `debug.add-to-new-breakpoint-group`,
  `debug.add-to-breakpoint-group` and `debug.export-breakpoint`, which take `file` and `line` as BREAKPOINT-053 says.
- **BREAKPOINT-075** (stage 1) — **The state** `breakpoints.window` (decision): the toolbar, the text of the search box, the
  columns in the order shown with their widths, the sorting, the first 200 rows and the number of all of them (`rowCount`;
  a search brings the others into reach), the text in place of rows, the menu of a row, and the open dialog with its text
  and whether OK can be pressed, and in that of the labels whether Add can, the first 200 labels, each `on`, `some` or `off`, and
  the number of them (`labelCount`). A row of a breakpoint has its file, line and character, the texts of its columns, its
  level, and whether it is enabled and selected; the row of a group has its name, whether all, some or none of its
  breakpoints are enabled, and whether it is open and selected. In `debug.breakpoints` a breakpoint has `labels` and `group` where it has any.
- **BREAKPOINT-076** (stage 1) — **Agents in the window** (decision; BREAKPOINT-055). An agent finds in both states only the
  breakpoints in files that it may use, and of the groups those that hold such a one and those that are empty. Counts, check
  boxes, messages, menus and what is enabled are worked out from these alone. A command of an agent acts on these alone; a
  place or a group that it is not given is refused in the words for one that does not exist. A group from which an agent
  deletes stays as long as a breakpoint is in it that the agent is not given.
- **BREAKPOINT-077** (stage 1) — **What an agent needs** (decision; ADR 0006). `breakpoints.delete-shown`,
  `breakpoints.disable-shown` and `breakpoints.enable-shown` are as the commands of BREAKPOINT-054: they need **Run
  Programs**, the first always asks the user, and the others say that breakpoints elsewhere stay as they are. The other
  commands of the window are harmless: an agent can set and remove each of these breakpoints anyway (BREAKPOINT-052). Only
  switching one on can need **Run Programs**, as BREAKPOINT-088 says. Of a
  breakpoint or group that is deleted for an agent, nothing outside its folders is lost.
- **BREAKPOINT-078** (stage 1) — **Export and import for agents** (`breakpoints.export-shown`, `breakpoints.export-selected`,
  `breakpoints.import` and `debug.export-breakpoint`): an agent gives a `path`, never the
  dialog; it is written or read only in the folders that the agent may use, on the disk and not by its name alone; an existing
  file is never replaced; what is exported are only breakpoints that the agent is given; and import needs
  **Run Programs** when any entry of the file has an expression or a message, whether or not that entry would be taken. An entry for a file that is closed to the
  agent is left out as one outside of the solution's folder is. The file is read in the background, so a refusal that depends on what it says comes after the
  command has answered, and is told in the status bar (decision, 2026-12-25).
- **BREAKPOINT-079** (stage 1) — **Setting** (decision). `breakpoints-window.columns` keeps the order, the widths and the
  hidden columns of the window (LISTCOL-010).

## Measurements

Sizes are screen pixels at 100%, measured on captures. Colors are in [../theme/dark.md](../theme/dark.md),
THEMEDARK-309, THEMEDARK-310 and THEMEDARK-680 to THEMEDARK-685.

| Item | Value | How measured |
|---|---|---|
| Dot | 14 px in diameter, in the middle of the 16 px margin | capture |
| Fill behind the statement | 15 px tall, the width of the text and 1 px at both ends | capture |
| Bar below the dot | 220 × 22 px, the line with the place below it 20 px | capture |
| Breakpoint Settings | 240 px tall with one condition; its tab 133 × 20 px | capture |
| Rows of the Breakpoints window | 19 px | row pitch, operator's captures; Rustide draws the rows of all its lists 20 px tall |
| Its columns | Name 218, Labels 204, Condition 237, Hit Count 79 px | operator's captures |
| Its search box | 296 px | operator's captures |
| Dialog New Breakpoint Group | 790 × 176 px | operator's capture |

## Edge cases

- **The statement is deleted**: the breakpoint goes with it (inferred).
- **A file changed outside**: breakpoints follow as in [../shell/changes-outside.md](../shell/changes-outside.md).
- **A breakpoint in code that is compiled several times**, such as a generic method: one breakpoint, bound to all
  (inferred).

## Out of scope

- Breakpoints at functions, addresses and data.

## Open questions

1. What happens to a click in the margin of a line without code?
2. How do the lists for the kind of condition and the comparison look when they are open, and what is in them? Answered by
   BREAKPOINT-092, BREAKPOINT-093 and BREAKPOINT-096. **Observed 2026-12-25** (dark theme, 100%; captures in `plan/inspiration/observer-2026-12-25/`):
   - **Kinds**: Conditional Expression, Hit Count, Filter (2026-12-25-00-45-49.png).
   - **Comparisons**: of an expression "Is true" and "When changed" (2026-12-25-00-46-18.png); of the hit count "=", "Is a
     multiple of" and ">=" (2026-12-25-00-46-28.png); of a filter only "Is true" (2026-12-25-00-46-43.png). This matches what
     BREAKPOINT-032 infers.
   - **The box for the text** shows an example that fits the kind while it is empty: for an expression `x == 5`, for the hit
     count `5`, for a filter a thread by number or by name.
   - **Look**: the list opens directly below its box and is as wide as it, 173 px for the kinds and 123 px for the
     comparisons, with rows of 20 px, fill #2E2E2E and a border of 1 px #424242. The chosen row has the fill #3D3D3D and a
     border of 1 px #808080.
   - **Keys**: Enter takes over the text, which then shows as a link with a cross, and "Saved" beside it for a moment
     (2026-12-25-00-46-50.png). This matches what BREAKPOINT-033 infers. Esc in an open list or an empty box drops the new
     condition and clears the check box Conditions; another Esc closes the settings, which matches BREAKPOINT-036.
   - **A second condition** begins with "And" before its kind. After an expression it is offered as a hit count at first
     (2026-12-25-00-46-53.png).
3. What does the arrow in the search box of the Breakpoints window open? No capture shows it open, so the box has none.
   **Observed 2026-12-29** (captures in `plan/inspiration/observer-2026-12-29/`): a list directly below the box, 290 px
   wide and 97 px high, that was empty (2026-12-29-18-20-05.png). The caret goes into the box at the same time, and the
   text that names the shortcut goes. The list has no row for a setting and no text that says it is empty. That it is
   for earlier searches is a guess: no search was made to see it, because it would have stayed in the list of the
   operator.
4. How does the dialog of Edit labels... look? No capture shows it. Default: as BREAKPOINT-069 says.
   **Observed 2026-12-29** (captures in `plan/inspiration/observer-2026-12-29/`): the dialog "Edit breakpoint labels",
   312 × 298 px, in light colors, in the middle of the main window (2026-12-29-18-20-09.png).
   - From the top: a text box for a new label with the button Add at its right, dimmed while the box is empty; a list of
     the labels there are, each with a check box, those of this breakpoint checked; OK and Cancel. The caret is in the
     box at first.
   - **Add** puts the text into the list, checked, and empties the box (2026-12-29-18-20-37.png). A click on a row's
     check box takes the label away or gives it back (2026-12-29-18-20-39.png). Nothing happens to the breakpoint before
     OK (2026-12-29-18-20-40.png).
   - **Enter** in the box with a text in it is OK: the dialog closed and the breakpoint had the label, without Add
     (2026-12-29-18-20-17.png, 2026-12-29-18-20-26.png).
   - A label that no breakpoint has any more, and several selected breakpoints, were not looked at.
   - *Differs from BREAKPOINT-069*, which has one text box with all labels and a comma between two.
5. What do Undo and Redo of the window take back? The captures show them only dimmed. Default: they stay in the
   not-implemented red until BREAKPOINT-006 is built.
6. What happens at a breakpoint when several programs are debugged in one session? Rustide does as
   `running-and-stepping.md` says, DEBUGRUN-153 to DEBUGRUN-157.
   **Observed 2026-12-29**, with North and South running and a breakpoint in the source of North only:
   - **All debugged programs stop**: the window Processes says "Break" for both, though South met no breakpoint. The
     program without the debugger is not part of the session (`running-and-stepping.md`, question 17). The product has an
     option for this, "Break all processes when one process breaks" (`../options/pages/debugging.md`), which was captured
     as on. What happens with it off was not looked at, because no option of the operator's was changed.
   - **The program that met the breakpoint becomes the current one**, whatever was chosen in the box Process before:
     that box, Thread and Stack Frame, the arrow in the window Processes, the document and the yellow statement are of
     North (2026-12-29-13-01-15.png).
   - **A breakpoint in the library that both use** stops the session once for each program that comes to it, one after
     the other: Continue four times gave South, North, South, North (2026-12-29-13-05-47.png, 2026-12-29-13-05-53.png).
     At such a stop the other program stands wherever it was, for example in the middle of a wait.
   - **The window Breakpoints** has one row for a breakpoint, whichever program is chosen, and names no program; two
     files with the same name in two projects cannot be told apart there (2026-12-29-13-02-08.png).
   - **When South is the current program**, the statement at which North stopped has only the red of its breakpoint,
     without the yellow fill and without an arrow (2026-12-29-13-02-21.png).
   - **A second look of the statement:** when North became the current program again, and at every stop that changed
     from one program to the other, the statement's fill was a light brown (#AFA380) in place of the yellow (#C0CA86),
     and the arrow in the margin had a small blue mark at its lower right (2026-12-29-13-04-52.png). The tip of that
     arrow says that the program or the thread is another one than at the last step (2026-12-29-13-07-45.png). The next
     step in the same program has the yellow again (2026-12-29-13-08-30.png).
