# Breakpoints

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-19, with a small console program of our own for .NET 8
Sources: the observation, and ADR 0006 for what agents may do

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
  code at the next one below it, or nowhere if there is none (inferred).
- **BREAKPOINT-004** (stage 1) — It can be set and changed before, during and after a session (observed before and
  after), moves with the text (observed), and is kept for the solution over a restart, in the user's own file and not in
  the repository (inferred; decision for the place).
- **BREAKPOINT-005** (stage 1) — **Delete All Breakpoints** (Ctrl+Shift+F9) asks first, with Yes as the default and No
  (observed), unless the option is off (OPTDEBUG-001). **Disable All Breakpoints** becomes Enable All Breakpoints when
  all are disabled (inferred).
- **BREAKPOINT-006** (stage 2) — **Undo** of the editor does not touch breakpoints (inferred); the Breakpoints window
  has an undo of its own (observed for its buttons).

### Look

- **BREAKPOINT-010** (stage 1) — **A breakpoint** is a red dot in the margin and a dark red fill behind exactly its
  statement, whose text turns white (observed). With the caret in its line the fill is a little lighter and has a thin
  border (observed).
- **BREAKPOINT-011** (stage 1) — **Disabled**: a red ring without fill, and around the statement only a thin gray
  border; the text keeps its colors (observed).
- **BREAKPOINT-012** (stage 2) — **With a condition** the dot has a black plus sign (observed); **with an action** it is
  a diamond instead of a dot (observed together with a condition, with the plus sign).
- **BREAKPOINT-013** (stage 1) — **Not bound**: during a session a breakpoint that no loaded code belongs to is drawn as
  a ring with a small warning mark, and its tooltip says why (inferred).
- **BREAKPOINT-014** (stage 1) — The scroll bar shows a small dark red mark for each (observed).
- **BREAKPOINT-015** (stage 1) — **With the pointer on the dot**, after the usual delay, a small bar with the links
  Settings and Disable shows below it, and under that the place, such as "Location: Program.cs, line 10 character 5"
  (observed). The link Settings is stage 2.

### Menu

- **BREAKPOINT-020** (stage 1, or as in the table) — **Context menu of the dot** (observed; "—" marks a separator before
  the row):

  | Row | Icon | Shortcut | Stage |
  |---|---|---|---|
  | Delete Breakpoint | dot with a small red cross | | 1 |
  | Disable Breakpoint; Enable Breakpoint if disabled | ring and dot | Ctrl+F9 | 1 |
  | — Conditions... | | Alt+F9, C | 2 |
  | Actions... | | | 2 |
  | Edit Labels... | | Alt+F9, L | 3 |
  | — Add to Breakpoint Group ▸ | | | 3 |
  | — Export... | arrow | | 3 |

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
