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
  statement and whether the breakpoint is on, in the file `breakpoints.json` beside the user's settings. A breakpoint set
  while no solution is open goes along with the next one that is opened, and is not kept without one. When the solution
  closes, its breakpoints go with it, and opening it again brings them back. A breakpoint stands where its text was when it
  was last changed, saved or closed.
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
  underlined (operator's capture). The link Settings is stage 2 and red until then. On a disabled breakpoint the other link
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
  | Edit labels... | | Alt+F9, L | 3 |
  | — Add to Breakpoint Group ▸, with the row New breakpoint group... (operator's capture) | | | 3 |
  | — Export... | arrow | | 3 |

  A right click on the margin beside a line without a breakpoint opens no menu until the menu of the empty margin is built
  (decision).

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
  "Conditional Expression", "Is true") or that has changed (inferred); the hit count, equal to, a multiple of, or at
  least a number (inferred); and a filter for threads or processes, stage 3 (inferred). All must hold.
- **BREAKPOINT-033** (stage 2) — **Saving**: a click elsewhere takes over the text, which then shows as a link with a
  cross that removes it (observed); Enter does so too (inferred). A click on the link edits it again, and Cancel beside
  the box drops the change (observed for the button). There is no other step to save (observed).
- **BREAKPOINT-034** (stage 2) — **The message** may hold `{expression}`, whose value is put in, and names such as
  `$FUNCTION` (observed in the hint). It goes to Output, source Debug (inferred).
- **BREAKPOINT-035** (stage 2) — A condition that cannot be evaluated pauses the program and says what is wrong
  (inferred). In the settings it is marked as a wrong field (decision).
- **BREAKPOINT-036** (stage 2) — The settings stay open when a session starts (observed). Esc closes them (inferred).

### The Breakpoints window

- **BREAKPOINT-040** (stage 1) — **Breakpoints** (Ctrl+D, B) is a tool window with a row per breakpoint: a check box
  that switches it on and off, its glyph and its place, such as "Program.cs, line 10 character 5"; then the columns
  Labels, Condition ("when 'round == 3' is true") and Hit Count ("break always (currently 1)") (observed). Labels is
  left out until stage 3 (decision).
- **BREAKPOINT-041** (stage 1, or the stage in parentheses) — **Toolbar** (observed): New ▾ (2); Delete; Delete All,
  Disable or Enable All; Undo and Redo (2); Go To Source Code; Go To Disassembly (3); Show Columns ▾ (2); Export and
  Import (3); at the right a search box (2).
- **BREAKPOINT-042** (stage 1) — A double click or Enter shows the statement in the editor; Del removes the selected
  ones (inferred).

### Automation

- **BREAKPOINT-050** (stage 1) — Commands to set, remove, enable and disable a breakpoint take a file and a line, and
  work headless and through MCP (AGENTS.md rules 22, 61 and 62). In stage 2 they take conditions and messages.
- **BREAKPOINT-051** (stage 1) — **State**: each with file, line, character, enabled, bound or why not, condition,
  action and the number of hits.
- **BREAKPOINT-052** (stage 1) — Setting a breakpoint needs no permission. One with a condition or message runs code of
  the program, which happens only in a session, so an agent needs **Run Programs** (BUILDBASE-054) to set or change such
  a one (decision).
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
  `notBound`) with the reason, and how often the program has paused there in this session.
- **BREAKPOINT-057** (stage 1) — **Settings** (decision; OPTDEBUG-001). `debug.ask-before-deleting-all-breakpoints`, on at
  first, is the option of BREAKPOINT-005. `debug.highlight-breakpoints`, on at first, is the part of "Highlight current
  statement and statements with breakpoints" that belongs to breakpoints: off, the statements have neither fill nor border,
  and the dots stay (observed 2026-12-23).

## Measurements

Sizes are screen pixels at 100%, measured on captures. Colors are in [../theme/dark.md](../theme/dark.md),
THEMEDARK-309 and THEMEDARK-310.

| Item | Value | How measured |
|---|---|---|
| Dot | 14 px in diameter, in the middle of the 16 px margin | capture |
| Fill behind the statement | 15 px tall, the width of the text and 1 px at both ends | capture |
| Bar below the dot | 220 × 22 px, the line with the place below it 20 px | capture |
| Breakpoint Settings | 240 px tall with one condition; its tab 133 × 20 px | capture |
| Rows of the Breakpoints window | 17 px | row pitch, approximate |

## Edge cases

- **The statement is deleted**: the breakpoint goes with it (inferred).
- **A file changed outside**: breakpoints follow as in [../shell/changes-outside.md](../shell/changes-outside.md).
- **A breakpoint in code that is compiled several times**, such as a generic method: one breakpoint, bound to all
  (inferred).

## Out of scope

- Breakpoints at functions, addresses and data.

## Open questions

1. What happens to a click in the margin of a line without code?
2. How do the lists for the kind of condition and the comparison look when they are open, and what is in them?
