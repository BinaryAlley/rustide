# Sticky scroll

Observed in: nothing was observed; no capture shows it
Observer: none
Sources: public documentation, read on 2026-12-24: https://learn.microsoft.com/en-us/visualstudio/ide/editor-sticky-scroll,
https://learn.microsoft.com/en-us/visualstudio/ide/reference/options-text-editor-general and
https://devblogs.microsoft.com/visualstudio/sticky-scroll-stay-in-the-right-context/. The labels and the values of the
settings come from OPTEDITOR-001.

## Summary

While a file is scrolled, the first lines of the blocks around the text in view stay at the top of the editor: the
namespace, the type, the member, the loop. So one sees at a glance where in a long file one is, and a click goes there.

Each requirement names its source: **documented** (public documentation), **operator**, or **decision**.

## Requirements

### Which lines stay

- **STICKY-001** — While the text is scrolled, the first lines of the blocks around the topmost line that is not covered
  stay at the top of the text area, outermost first, one below the other (documented): namespaces, types, members, and
  statements with a block, such as loops and conditions. They are called *sticky lines*. A block whose first line has
  been scrolled under the lines above it is one of them, so that scrolling a line brings a new sticky line exactly where
  that line stood (decision). At the very top of the text there is none.
- **STICKY-002** — The blocks are those that outlining and structure guide lines know (EDITOR-010, EDITOR-020), in every
  language that has them (operator). The line that stays is the one with the name of the construct, also when its
  parameters go on over more lines (EDITOR-021). Lists over several lines, `#region`, `#if` and a namespace for the whole
  file, which has no block, do not stay; neither do collapsed blocks nor a block whose first line is only its brace
  (decision). When several blocks begin in one line, that line stays once, for as long as the longest of them.
- **STICKY-003** — A sticky line is pushed out by the end of its block (operator): once the last line of the block comes up
  against it, it moves up with that line, under the sticky lines above it, until it is gone. Where that last line is the first
  one of the next block, as in `} else {`, it pushes the sticky line out from below and takes its place (decision).
- **STICKY-004** — There are never more sticky lines than the maximum of the setting (STICKY-031), and they never take more
  than half of the whole rows of the text area, rounded down (documented). In a text area of one row there is none.
- **STICKY-005** — When there would be more, the setting says which are left out (documented). *Prefer outer scopes* keeps
  those of the outermost blocks, *Prefer inner scopes* those of the innermost ones. They stay in the order of the text.

### How they are drawn

- **STICKY-010** — Sticky lines lie over the text, over everything in the margins and over an editor embedded between the
  lines, on the background of the editor, with the text in its colors, faded where it is faded (SYNTAX-090), and with their
  line numbers (operator). A line below them marks where they end (THEMEDARK-560). They scroll sideways with the text.
- **STICKY-011** — They show no caret, no selection, no frame of the current line, no marks, icons, outlining glyphs or
  reference hints (decision): those are at the place of the line in the text. Nothing of what a sticky line covers can be
  seen, pointed at or clicked. The number of a sticky line has the color of other numbers, also when the caret is in it.
  Characters that cannot be seen are shown as on the line's own row (INVISCHAR-034).
- **STICKY-012** — Each pane of a split editor and the peek view have sticky lines of their own, for what is at their top
  (operator). In the peek view they have its background.

### What one can do with them

- **STICKY-015** — A click with the left button goes to the line: the caret is put into it, at the character under the
  pointer, or at its start for a click left of the text, and the line is scrolled into view below the sticky lines of its
  place (documented; the place in the line is a decision). It gives the editor and the pane the focus. Keys held and a second
  or third click change nothing about it, and it starts no selection (decision). Going there with a click is a movement of the
  caret that Navigate Backward takes back like others.
- **STICKY-016** — A click with the right button opens a menu with one row, Sticky Scroll, which has a check mark and turns
  the setting off (documented). The row runs the command `editor.toggle-sticky-scroll`, which turns the setting on or off
  (decision). Agents may run it.
- **STICKY-017** — The wheel over sticky lines scrolls the text, and with Ctrl it zooms, as elsewhere in the text (operator).

### The caret and the view

- **STICKY-020** — The caret is never brought to a place behind sticky lines (operator). Whatever scrolls to show a line, such as moving
  the caret, typing, going to a line, a definition or a search result, shows it below the sticky lines of that place. When
  the line is in view and not covered, nothing scrolls.
- **STICKY-021** — When sticky lines come to cover the line of the caret although nobody scrolled, because the setting was
  switched on, the structure of the text became known, or the text area got another size, the view scrolls by as little as
  shows it again (decision). Scrolling with the wheel or the scroll bar may leave the caret behind them, as it may leave it
  out of view.
- **STICKY-022** — Page Up and Page Down move the caret by as many rows less as the sticky lines cover, so that no row is
  passed that was not in view (operator). Going to the top of the view goes to the first row that is not covered, going to
  its bottom to the last whole row, as without sticky lines.
- **STICKY-023** — When the pointer drags a selection onto the sticky lines, the text beneath them counts, which the view then
  scrolls to (decision). Selected text that is dragged there goes into the sticky line instead (TEXTDRAG-016).
- **STICKY-024** — Toggling a block with the keyboard whose first line is above the view brings that line to the top of the
  view, as in EDITOR-095, below its sticky lines (decision).

### Settings

- **STICKY-030** — **Text Editor > General > Sticky scroll > Group the current scopes within a scrollable region of the editor
  window** (`editor.sticky-scroll`), off by default (OPTEDITOR-001). While it is off, nothing is worked out.
- **STICKY-031** — **Maximum sticky lines:** (`editor.maximum-sticky-lines`), 5 by default (documented), a whole number from 1
  to 100 (decision). A sentence below it says that they never take more than half of the text area.
- **STICKY-032** — **When number of scopes exceeds the maximum:** (`editor.sticky-lines-to-prefer`), *Prefer outer scopes*
  (`outer`) or *Prefer inner scopes* (`inner`). The documentation names the first as the default in one place and the second
  in another; the default is `inner` (operator).
- **STICKY-033** — A change of any of the three shows at once in every open editor, in both panes of a split editor and in the
  peek view. Agents may change them.

### Agents and speed

- **STICKY-040** — The state of a document has `stickyLines`, from top to bottom, each with its `line`, counted from 1, and its
  `text`; so has each pane of a split editor, and the editor inside a peek view (AGENTS.md rule 61). It is empty without
  sticky lines. `firstVisibleLine` is the first line that they do not cover, `visibleRowCount` counts from there, and
  `classifiedLines` and the `visibleText` of a peek view have the sticky lines before the others (decision).
- **STICKY-041** — Only the blocks around the rows at the top of the view are looked at, on each drawing, so that scrolling,
  typing and moving the caret cost the same in a file of 100,000 lines as in a short one (AGENTS.md rules 24 and 46).

## Edge cases

- A file without blocks, or in a language whose structure is not known, has no sticky lines.
- In broken code the blocks are those that outlining has at that moment.

## Out of scope

- Lines for headings, tags or keys of files without braces.
- Walking through sticky lines with the keyboard.

## Open questions

None.
