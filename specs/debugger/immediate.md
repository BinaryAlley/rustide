# Immediate window

Observed in: Visual Studio 2022 (17.14), Windows 10, Dark theme, 100% display scale, with a small console program of our
own for .NET 9
Observer: agent session, 2026-12-25
Sources: observation only

## Summary

The Immediate window is a sheet of text in which one types an expression or a statement of the program's language, and
Enter runs it in the paused program and writes the answer below. This spec covers typing, answers and history. Values in
lists are [variables.md](variables.md).

Each requirement names its stage and its source: **observed**, **inferred** or **decision** (a choice of this project).
In the examples the program is paused with `depth` 4, `name` "Tamsel" and a list `gates` of 3, 5 and 8.

## Requirements

- **IMMEDIATE-001** (stage 1) — **Opening.** Debug > Windows > Immediate (Ctrl+D, I) opens a tool window titled
  "Immediate Window", at the lower edge, with the caret in it (observed; Ctrl+Alt+I does the same). It has no toolbar.
- **IMMEDIATE-002** (stage 1) — **A sheet of text** (observed): what was typed and what was answered stand below each
  other in the editor's font, without colors, line numbers or word wrap. New input goes to the last line.
- **IMMEDIATE-003** (stage 1) — **Enter** runs the last line. The answer begins on the next line, and the caret goes to
  a new empty line below it, which stays in view (observed). A question mark in front, `? name`, changes nothing
  (observed).
- **IMMEDIATE-004** (stage 1) — **Answers** (observed):

  | Input | Answer |
  |---|---|
  | `depth` | `4` |
  | `? name` | `"Tamsel"` |
  | `gates` | `Count = 3`, then one line for each element, indented by four spaces: `[0]: 3` |
  | `Double(depth)`, a method of the program | `8` |
  | `depth = 9` | `9`; the variable has the new value |
  | `int extra = 5;` | a sentence that there is no value; the variable can be used in later lines (the second half inferred) |
  | `nothing` | the compiler's message, `error CS0103: ...` |
  | `int.Parse("x")` | the type of the exception, then its properties, one in each line, indented |

- **IMMEDIATE-005** (stage 1) — **What the debugger gives is written unchanged**, an object with its members one level
  deep (inferred from the exception), and at most 100 of them, then a line with the number of the others (decision). If
  the pinned debugger cannot do something, such as declaring a variable, its message stands there (decision, AGENTS.md
  rule 30).
- **IMMEDIATE-006** (stage 1) — **History** (observed). Up in the last line brings the input before, each further Up an
  older one; Down goes the other way (inferred). Esc empties the last line.
- **IMMEDIATE-007** (stage 1) — **Completion** (observed). While typing, the list of the editor opens with the names
  that are known at the place where the program is paused, also after a period. It opens without a chosen row: Enter
  closes it and leaves the text as typed, and a second Enter runs the line; Esc closes the list and leaves the text. Tab
  takes the marked row (inferred). In Rustide one Enter runs the line while no row was chosen with the arrow keys
  (decision: two are a nuisance).
- **IMMEDIATE-008** (stage 1) — **Text above the last line** can be selected and copied, but not changed. Typing on an
  earlier input copies that input to the last line and goes on there (observed). In Rustide a click on an answer and
  typing goes on in the last line, without copying the answer (decision; the product copies that line too).
- **IMMEDIATE-009** (stage 1) — **Context menu** (observed): Cut "Ctrl+X", Copy "Ctrl+C", Paste "Ctrl+V"; Clear All. A
  semicolon stands for a separator. Clear All empties the sheet and leaves the history (the second half is a decision).
- **IMMEDIATE-010** (stage 1) — **After the session** the text stays, and the window can be opened (observed). In the
  product, input without a session builds and starts the program, runs the line in it and ends it again: `1+1` was
  answered with `2` after some seconds, and the caret of the editor had moved to the beginning of `Main` (observed).
  Rustide does not start a program without being asked: the answer is a sentence that a paused program is needed
  (decision).
- **IMMEDIATE-011** (stage 1) — **While the program runs** Enter answers with a sentence that it has to be paused
  (decision).
- **IMMEDIATE-012** (stage 1) — **An evaluation that takes long** never blocks the window (AGENTS.md rule 24). The last
  line cannot be run again until the answer is there; Esc gives the evaluation up, and VARIABLES-050 has the limit of
  time (decision).
- **IMMEDIATE-013** (stage 1) — After each input the variables windows are read again, since it may have changed values
  (decision).
- **IMMEDIATE-014** (stage 1) — **Commands and state** (AGENTS.md rules 22, 61 and 63; decision).
  `debug.evaluate-immediate` takes a text, runs it as Enter does and returns the answer; it needs the permission of
  DEBUGRUN-073, as VARIABLES-052 says. The state has the text of the sheet, in parts when it is long. At most 10,000
  lines are kept.

## Measurements

At 100% display scale, Dark theme: lines 15 px high; background `#252526`, text `#F1F1F1`; the text begins 3 px from the
left edge of the window. The option for fonts and colors has an entry of its own for this window in the product (not
looked at).

Captures, in `plan/inspiration/observer-2026-12-25/`: 2026-12-25-23-48-41.png, 2026-12-25-23-49-19.png and
2026-12-25-23-50-16.png (answers), 2026-12-25-23-49-32.png and 2026-12-25-23-49-43.png (completion),
2026-12-25-23-49-46.png (context menu), 2026-12-25-23-50-28.png (typing on an earlier line), 2026-12-25-23-51-33.png
(without a session).

## Edge cases

- **Several lines pasted** are run one after the other (decision).
- **The program ends through the input**: the answer says so, and the session ends as always (decision).

## Out of scope

- Commands of the IDE typed here with `>`, and the Command Window.
- Printing `Debug.WriteLine` here in place of the Output window (OPTDEBUG).

## Open questions

None.
