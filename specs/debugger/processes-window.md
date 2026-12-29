# The window Processes

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-29, with small console programs of our own; the answers are in the questions 17, 19 and 21
of [running-and-stepping.md](running-and-stepping.md)
Sources: no public page was used

## Summary

The window lists the programs that are being debugged, shows which one everything about the paused program is of, and lets the
user choose another one, let go of one or end it. What a session of several programs is, and what the commands about one of
them do, is in [running-and-stepping.md](running-and-stepping.md) (DEBUGRUN-152 to DEBUGRUN-167).

Requirements are marked **observed**, **public documentation**, **inferred** or **decision** (Rustide's own choice).

## Behavior

### The window

- **PROCESSES-001** — **Where it is.** Debug > Windows > Processes and Ctrl+D, P show the window (observed; the command is
  `view.processes`). It is closed at first and docks below the documents after Call Stack and Exception Settings (decision).
- **PROCESSES-002** — **The toolbar** has Detach Process and Terminate Process, a separator, and Attach to Process...
  (observed). The first two act on the selected rows and are dimmed while none is selected. The first (DEBUGRUN-161) and the
  third are not implemented, and while a command is not, its button is in the red and not dimmed (decision).
- **PROCESSES-003** — **The columns** are, left to right (observed): one for the mark, without a heading; Name; ID; Path;
  State; Debugging; Connection. They are moved and made wider as in every list (LISTCOL-001 on), and the arrangement is kept in
  the setting `debug.processes-columns`. Path takes what the others leave (decision); the widths are THEMEDARK-724.
  - **Name** is the file name of the process, or that of the file that was started until the debugger has told it (decision).
  - **ID** is the number of the process, empty until the debugger has told it (decision).
  - **Path** is the file that was started (decision).
  - **State** is Running or Break (observed), or Starting until the debugger says that the program runs (decision).
  - **Debugging** says what kind of code is debugged. That is ".NET" for every program (decision; the words are ours).
  - **Connection** is Default for every program, because Rustide debugs only programs on this computer (observed value).
  - The column with the name of the connection's computer is left out: it would show a private name and always the same one
    (decision). The column Title is left out until Rustide knows the titles of the windows of other programs (see the open
    questions).
- **PROCESSES-004** — **Rows** are the programs with the debugger, one each, during a session (observed). A program that was
  started without the debugger has none. The row goes away when its program ends or is let go of (observed). Without a session
  the list is empty.
- **PROCESSES-005** — **The mark.** While the current program is paused, a white arrow with an empty middle stands at the left of
  its row (observed). While it runs no row has a mark (observed).
- **PROCESSES-006** — **Sorting.** The rows are sorted by Name upwards at first (observed). A click on a heading sorts by that
  column, a second one the other way around, and a third one puts the rows in the order in which the programs were started
  (decision, as in the window Breakpoints). ID is sorted as a number.

### Working with the rows

- **PROCESSES-010** — **Selecting.** A click selects the row and changes nothing else (observed). Ctrl, Shift and the keys work as
  in every list, and several rows can be selected (inferred from Select All). What is selected stays selected when the list
  changes, as long as the program is there (decision). A row without a number of its process cannot be selected, because the
  commands name a program by it (decision).
- **PROCESSES-011** — **Choosing.** A double click on a row makes its program the current one, as DEBUGRUN-153 says (observed), and
  so does Enter (decision).
- **PROCESSES-012** — **The menu of a row** has (observed): Copy (Ctrl+C), Select All (Ctrl+A) — Detach Process, Terminate
  Process — Detach when debugging stopped — Attach to Process.... A right click on a row that is not selected selects it alone;
  one on a selected row keeps all. Detach Process (DEBUGRUN-161), Detach when debugging stopped and Attach to Process... are
  not implemented.
- **PROCESSES-013** — **Copy** puts a line for each selected row on the clipboard, in the order of the list, with the texts of the
  columns from Name to Connection separated by tabs (decision). Without a selected row it is dimmed.
- **PROCESSES-014** — **Detach Process and Terminate Process** do what DEBUGRUN-161 says for every selected program, without a
  question (observed for one row). When one of them cannot be let go of, the others are, and the status bar says why (decision).
  Detach Process is not implemented yet: it changes nothing and says why, and waits for what DEBUGRUN-161 names.

### Commands, state and agents

- **PROCESSES-020** — **The commands** (decision). All work without the window.

  | Id | Label | Needs | What it does |
  |---|---|---|---|
  | `view.processes` | Processes | nothing | PROCESSES-001 |
  | `processes.select-row` | Select Process | nothing | selects the row of `processId`; `selection` is only, toggle or range |
  | `processes.select-all` | Select All | nothing | selects every row |
  | `processes.copy` | Copy | Read Program Output | PROCESSES-013 |
  | `processes.detach` | Detach Process | Run Programs | not implemented (PROCESSES-014) |
  | `processes.terminate` | Terminate Process | Run Programs | PROCESSES-014 |
  | `processes.detach-when-stopped` | Detach when debugging stopped | Run Programs | not implemented |
  | `processes.sort` | Sort Processes | nothing | sorts by `column` in the `direction` up, down or none |
  | `processes.move-column`, `processes.set-column-width` | | nothing | arrange the columns (LISTCOL-011) |

  A double click runs `debug.choose-program` (DEBUGRUN-163).
- **PROCESSES-021** — **State `processes.window`** (decision): `isShown`, `toolbar`, `columns`, `columnWidths`, `sorting` (`column` and
  `direction`, or null), `rows` (those on the screen: `processId` once it is known, `mark`, the text of each column by its id,
  `isCurrent` and `isSelected`), `contextMenu` and `isContextMenuOpen`. The programs themselves are in `debug.programs`
  (DEBUGRUN-164), also while the window is closed.

## Edge cases

- **PROCESSES-030** — A process name or path with line breaks or other control characters stands in one line (decision).
- **PROCESSES-031** — `processes.select-row` for a number that no row has, and a sorting by a column or direction that does not exist,
  fail with a message and change nothing (decision).

## Open questions

1. **Title** shows the title of the program's main window in the product. The debugger does not tell it, and asking the operating
   system for the windows of another program is a part of its own on each of the three systems. Until that is built the column is
   left out.
2. What does the window show in the column Debugging for code that is not .NET? Rustide debugs none.
