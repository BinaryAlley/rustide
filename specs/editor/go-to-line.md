# Go To Line

Observed in: Visual Studio 2022, Windows
Observer: the operator's captures of 2026-12-20, read by an agent session
Sources: two captures (not kept in the repository); public documentation

## Summary

Ctrl+G asks for a line number and puts the caret there.

Each requirement names its source: **observed**, **documented**, or **decision**.

## Requirements

- **GOTOLINE-001** — The command is `edit.go-to-line`, Edit > Go To > Go To Line..., Ctrl+G (observed). Without a text document in front it is
  not available.
- **GOTOLINE-002** — It opens a modal dialog "Go To Line" (observed) with the label "Line number (1 - N):", where N is the number of lines of
  the document, below it a text box over the whole width, and OK and Cancel at the lower right. The box has the number of the
  caret's line, selected, and the focus (observed). The dialog is drawn in the theme like every other (operator).
- **GOTOLINE-003** — Enter and OK go to the line and close the dialog, Escape and Cancel close it and change nothing. While the box has no whole
  number of 1 or more, spaces around it aside, OK is disabled. A number beyond the last line goes to the last line (decision).
- **GOTOLINE-004** — The caret goes to the beginning of the line and nothing is selected; a collapsed region that hides the line opens; the line
  comes into the middle of the view when it was out of view; the text has the focus (decision). Back (NAVHIST) returns to
  where the caret was.
- **GOTOLINE-005** — With the argument `line` the command goes there at once, without the dialog; a line that is no such number fails with a
  message. Agents use it so (AGENTS.md rule 61).
