# Line spacing

Observed in: public documentation only; nothing was measured
Observer: none; written on 2026-12-24
Sources: the documentation page options-text-editor-general under https://learn.microsoft.com/en-us/visualstudio/ide/reference/, as of October 2026

## Summary

A setting makes the rows of the text editor higher than the text needs, for people who read more easily with room between the lines. This spec covers which
values it has and what follows it. How high a row is without it says EDITOR-026.

## Requirements

- **LINESPACE-001** — **Setting** (values and default from the documentation; the rest decision). `editor.line-spacing`, "Line spacing" on the page
  Text Editor > General (OPTEDITOR-001), is a list with the values 1.0, 1.15, 1.5, 2.0, 2.5 and 3.0. The default is 1.0. It is one setting for all files.
  Agents may change it.
- **LINESPACE-002** — **Height of a row** (decision). A row is as high as EDITOR-026 says, times the zoom (EDITOR-043), times the spacing, rounded to whole
  pixels once at the end. At 1.0 every pixel is where it was without the setting. The text is in the middle of its row; its size and the width of its
  characters stay the same.
- **LINESPACE-003** — **What follows** (decision). Everything that is as high as a row or stands at a row follows: the margins with line numbers, change marks,
  outlining glyphs and icons, the carets, the selections, the box around the caret's line, the guide lines, marks on the text, the boxes of collapsed regions,
  the place that a press of the pointer hits, how many rows a page has, the scroll bar, and the popups that open below a row. A reference hint stays right
  above the row of its line and keeps its own height, which follows the zoom only (REFHINT-003), because it is no row of text. The
  wavy line of a diagnostic stays directly under the text, as an underline does (DIAG-022).
- **LINESPACE-004** — **Peek view** (decision). The room of an editor between the lines keeps its height in pixels, as with the zoom (PEEK-004): it takes as
  many rows as hold that height, which are fewer the higher they are. The editor inside has the same spacing.
- **LINESPACE-005** — **Taking effect** (decision). A change shows at once in every open editor, in both panes of a split editor and in the peek view, without
  opening anything again. The row at the top of each view stays there. The zoom, the carets and the text stay as they are, and there is nothing to undo.
- **LINESPACE-006** — **Automation** (decision; AGENTS.md rule 61). The state of an open text document has the spacing as the number `lineSpacing`.

## Edge cases

- A value in the settings file that is none of the six counts as the default, as for every setting.
- At the smallest zoom a row is at least one pixel high.

## Out of scope

- A spacing of its own for a document, a language or a pane of a split editor.
- The Output window, the comparison views and other places that show code outside the text editor: the setting is about the text editor.
