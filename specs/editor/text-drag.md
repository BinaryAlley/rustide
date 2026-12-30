# Dragging selected text

Observed in: Visual Studio 2022 (17.14), only for the open questions; the requirements were written before
Observer: agent session, 2026-12-25, for the open questions
Sources: public documentation, as of December 2026: options-text-editor-general under
https://learn.microsoft.com/en-us/visualstudio/ide/reference/ and
https://learn.microsoft.com/en-us/visualstudio/ide/writing-code-in-the-code-and-text-editor

## Summary

Selected text can be taken with the mouse and put somewhere else, or copied there, without the clipboard. The setting
**Drag and drop text editing** switches it, and it is on unless chosen otherwise.

Each requirement names its source: **documented** or **decision**.

## Requirements

### The press

- **TEXTDRAG-001** — Selected text can be moved by dragging it with the mouse (documented). A press of the left button on
  a selected character that then moves by at least 4 px takes the selected text along in place of beginning a new selection;
  a selected line break counts as a character. Until the button is let go, the selection stays as it is (decision).
- **TEXTDRAG-002** — A press on a selection that is let go without having moved puts the caret where the press was, when the
  button is let go. With the modifier key of Go To Definition held (GODEF-007), the click goes to the definition, also
  then (decision).
- **TEXTDRAG-003** — Double and triple clicks, presses with Shift or Alt, presses in the margins and presses beside the
  selection do what they do without this feature (decision).

### While dragging

- **TEXTDRAG-010** — A caret of its own shows where the text would go. The caret and the selection of the document stay
  as they are, and so does the clipboard (decision).
- **TEXTDRAG-011** — The text is moved; with Ctrl held it is copied. What counts is whether Ctrl is held when the button
  is let go (decision). The pointer is an arrow while something can be dropped, with a small box with a plus beside it
  while the text is copied, and the sign for "not allowed" where nothing can be dropped (decision).
- **TEXTDRAG-012** — The text goes to the character boundary nearest to the pointer, as a click there would put the caret:
  past the end of a line to its end, below the last line to the last line. The margins count as the beginning of the
  row (decision). Outside the text of the editor nothing is dropped, but for TEXTDRAG-033.
- **TEXTDRAG-013** — While the pointer moves within half a row of the upper or lower edge of the text area, or beyond
  it, the text scrolls by one row with each move, as while selecting (EDITOR-059); within one column of the left or right
  edge by one column, to the right no further than the widest line reaches (decision).
- **TEXTDRAG-014** — Esc gives up, and so does letting go where nothing can be dropped. Nothing has changed then
  (decision). When the text of the document is changed by something else during the drag, that gives it up too, since the
  places it remembers are of the older text (decision).
  So does another selection in that document, made with the keyboard or by an agent (decision, 2026-12-25).
- **TEXTDRAG-015** — Dragging costs the same for a selected word and for a selected file of 100,000 lines: the text is
  read only when it is dropped (AGENTS.md rule 24).
- **TEXTDRAG-016** — Over a sticky line (STICKY-010) the text goes into that line and not into the row that it covers, as a
  click there goes to the line (STICKY-015): to the character boundary nearest to the pointer, in the margins to the
  beginning of the line. The caret of TEXTDRAG-010 is then in the sticky line; in a row that sticky lines cover in part,
  only its uncovered part is drawn (decision).

### The drop

- **TEXTDRAG-020** — The text goes in as it is: nothing is formatted, indented or completed, and nothing that is
  selected at the target is replaced (decision). Its line breaks become those of the document it goes to (decision).
- **TEXTDRAG-021** — The dropped text is selected afterwards, the caret at its end, and the text that got it has the
  focus (decision).
- **TEXTDRAG-022** — Dropping into the selection itself changes nothing, and the selection stays. When the text is moved,
  the two edges of a single selection count as inside; copying there puts a second one beside it (decision).
- **TEXTDRAG-023** — Several selections and the pieces of a rectangle are dropped as Copy would take them (EDITOR-101):
  the pieces that are not empty, in the order of the text, with a line break between them, as one text at one place. A
  move takes all pieces out (decision). A rectangle does not become a rectangle again (decision).
- **TEXTDRAG-024** — A move within a document is one step of undo, "Move Selected Text", and a copy one, "Copy Selected
  Text". Between two documents each has a step of its own (decision).
- **TEXTDRAG-025** — Text hidden in a collapsed region goes along when its row is selected, and is expanded where it
  arrives. A drop on the row of a collapsed region goes where a click would put the caret, and a region that gets the text
  inside expands (decision).

### Where it works

- **TEXTDRAG-030** — Within a document, and between the two panes of a split editor (SPLIT-005), whose text is one: the
  pane that gets the text has the focus afterwards (decision).
- **TEXTDRAG-031** — Between two documents that can both be seen (for others see TEXTDRAG-034). In Rustide these are a document and the peek view in it
  (PEEK-004). The text in the peek view is read-only (PEEK-007), so text dragged out of it is always copied, with or
  without Ctrl, and none can be dropped into it (decision).
- **TEXTDRAG-033** — Onto the list of a Watch window (VARIABLES-114, VARIABLES-135): the text is always copied, with or without Ctrl, and the document keeps its text, its selection and the focus. The editor does not
  scroll while the pointer is there. The state of the drag has the field `dropArea` then, with the name of the window, and `place` is null.
- **TEXTDRAG-034** — Into another open document, over its tab (observed 2026-12-29, `specs/shell/document-well.md`, question 20):
  as soon as the pointer with the text is over the tab of a document that is not in view, that document comes to the front,
  with the button still held, and the drag goes on in it. The caret of TEXTDRAG-010 is then in that document, whose own
  caret and selection stay as they are. Letting go moves or copies the text there as TEXTDRAG-011 to TEXTDRAG-024 say; the
  text stands there selected, and a move takes it out of the document it is from. Esc, or letting go where nothing can be
  dropped, changes neither text, and the document that was reached stays in front.
  - The pointer may go over further tabs, back to that of the first document too.
  - The tab of a tool window does nothing (observed for one at the edge of the window; decision for one beside others).
  - Text out of a peek view stays in the document of that view: a tab does nothing then (decision).
  - Over the tab of a document that is no text, such as an image, the document comes to the front and the drag is over
    (decision).
- **TEXTDRAG-032** — Files dragged onto the editor, from the system or from the Solution Explorer, do what they did before
  this feature.

### The command, the setting and automation

- **TEXTDRAG-040** — `editor.move-selection` ("Move Selection to Place") does what a drop does, and the mouse runs it too
  (AGENTS.md rule 22). `path` is the document the text comes from; without it that is the text with the keyboard, the
  peek view included. `offset` is the place in the target, in bytes. `toPath` is another open document that gets the text;
  without it the text stays in the same document. `copy` is `true` or `false`, which is what it is when left out. `pane`,
  `upper` or `lower`, or `left` or `right` in one split side by side (SPLIT-035), is the pane of a split target that gets it, by default the one with the focus. A target behind another
  document gets the text there and does not come to the front (decision). The command works whatever the setting says.
- **TEXTDRAG-041** — The command fails with a message, and changes nothing, when nothing is selected, when the place is in
  the selection (TEXTDRAG-022), past the end of the text or not a number, when another argument has a value that it cannot
  have, when the target is not open, and when a text that would change is read-only. An offset inside a character goes to
  the beginning of that character.
- **TEXTDRAG-042** — For agents the command needs no permission beyond those of the editing commands, since undo takes it back
  (ADR 0006). An agent can take text only from a document it may use and drop it only into one it may use
  (MCPOPTIONS-054), also in the copy from one into the other. What a person drags is open, like text that is
  pasted (DEBUGRUN-082).
- **TEXTDRAG-043** — **Text Editor > General > Drag and drop text editing**, `editor.drag-and-drop-text-editing`, on by
  default (the default is a decision; OPTEDITOR-001), takes effect at once in every open editor, both panes and the peek
  view. When it is off, a press on a selection begins a new one (EDITOR-059). Switching it off ends a drag under way.
- **TEXTDRAG-044** — The state of a document has `textDrag`: null while nothing is dragged, otherwise
  `{ source, isCopy, place }`. `source` is `document`, `peekView` or, in a
  document that text of another one is dragged into, `otherDocument`; `place` is null where nothing can be dropped and
  otherwise `{ pane, offset }`, with a `pane` of null in an editor that is not split. The text is not in it.

## Out of scope

- Dragging text to and from other programs. The toolkit at the pinned revision hands over only files, in both directions
  (its external drag has files as its only content).
- Dragging with the right button, and dragging text into boxes and tool windows.
- Scrolling on while the pointer rests at an edge; selecting does not do that either.

## Open questions

1. Whether the pointer of the product changes over a selection before the press, and how its pointer looks while text is
   moved and copied. Decided here: it stays the I-beam (EDITOR-092), and TEXTDRAG-011.
   **Observed 2026-12-25:** over a selection the pointer is the normal arrow before the press. While text is moved it is
   an arrow with a small dotted box, with Ctrl held a plus is added to it, and a thin caret stands where the text would
   go, while the selection stays as it is. Differs from EDITOR-092 and TEXTDRAG-011: the arrow before the press, and the
   dotted box while moving. The drop selects the text at its new place, Esc changes nothing, and one undo takes a move
   back and selects the text at its old place, as TEXTDRAG-014, TEXTDRAG-021 and TEXTDRAG-024 have it
   (2026-12-25-23-51-59.png, 2026-12-25-23-52-10.png, 2026-12-25-23-52-51.png).
2. Whether a rectangle that is dragged arrives as a rectangle. Decided here: it does not (TEXTDRAG-023).
   **Observed 2026-12-25:** it does. Three rows of three characters, dropped behind the end of a line, stand below each
   other from that column on, each in its row, and are selected as a rectangle (2026-12-25-23-52-41.png). Differs from
   TEXTDRAG-023. Decision for a later stage: follow the product, since one who drags a column wants a column; the
   operator may prefer to keep it as it is.
