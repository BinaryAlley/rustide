# Text fields

Observed in: not observed for this spec; it settles what the specs of single boxes leave open
Observer: none; the coordinating session wrote it from those specs, 2026-12-19
Sources: the specs named below

## Summary

Rustide has boxes the user types into in many places: the search boxes, the options window, the commit message. They all
work alike, so that nobody has to learn one of them. Most have one line. Some, such as the box of the commit message,
have several. This spec says what is the same for all; what a single box does beyond it is in its own spec.

## Requirements

Everything here is stage 1 and a **decision** of 2026-12-19, unless marked otherwise. The measure is the document editor:
a key does in a text field what it does there.

### All text fields

- **TEXTFIELD-001** — **One kind of field.** Typing, the caret, selecting, Home, End, Ctrl+Left, Ctrl+Right, Backspace,
  Delete, Ctrl+A, cut, copy, paste, undo and redo work the same in all of them (SESEARCH-008, GITCHANGES-030,
  UNDOREDO-012). Ctrl+Backspace and Ctrl+Delete delete a word, exactly as much as in a document with plain text (EDITOR-065). Home goes to the first character that is not blank first,
  and the next time to the start, as in a document (EDITOR-050).
- **TEXTFIELD-002** — **A click puts the caret at the nearer side of the character** under the pointer, also for the last
  character: on its left half before it, on its right half behind it. Right of the text it goes to the line's end.
- **TEXTFIELD-003** — **Selecting with the mouse**: dragging selects character by character and scrolls when the pointer
  leaves the box; a double click selects a word. A pasted tab stays a tab and is as wide as four spaces.

### One line

- **TEXTFIELD-010** — Line breaks in pasted text become spaces (SESEARCH-008). Enter, Esc, Up and Down belong to the view
  around the field. A click into a field without the focus selects all its text; a further click puts the caret.

### Several lines

- **TEXTFIELD-020** — Enter starts a new line. Line breaks of every kind become one kind when text is typed, pasted or
  set; copied text has those of the operating system. Long lines wrap between words, and within a word that is longer
  than the box is wide. A wrapped line stays one line of the text.
- **TEXTFIELD-021** — **Up and Down** move by what is seen, so through the rows of a wrapped line. The caret keeps its
  horizontal place while it passes shorter rows. On the first row Up leaves it where it is, and on the last row Down
  does.
- **TEXTFIELD-022** — **Home and End** go to the start and the end of the row, Home as TEXTFIELD-001 says. **Ctrl+Home and
  Ctrl+End** go to the start and the end of the text, **Page Up and Page Down** move by the height of the box. With Shift
  all of them select.
- **TEXTFIELD-023** — **A click into the field without the focus** puts the caret there and selects nothing, since a longer
  text is rarely replaced as a whole.
- **TEXTFIELD-024** — **Esc, Tab, Shift+Tab and Ctrl+Enter** belong to the view around the field. Esc never changes the
  text.
- **TEXTFIELD-025** — **Scroll bar.** It appears when the text is higher than the box. The caret is in view after every key.
  When the text gets shorter, no empty room stays below it as long as there is text above to show.
- **TEXTFIELD-026** — **Long texts** stay quick: with 10,000 lines, or one line of 1,000,000 characters, typing keeps the
  target of AGENTS.md rule 46. Only visible rows are drawn.

## Edge cases

- **Text that a command puts into the field**, for an agent for example, while the field goes on showing the same thing:
  it is one step that Undo takes back (UNDOREDO-012), and the caret goes to the end. The view around the field learns of
  it as of typed text.
- **A field that shows something else from now on**, such as the value of another row: its text is new, and the steps of
  the old one are gone, so that Undo never brings back a text that belongs elsewhere.
- **A disabled field**: its text can be read, not selected or changed, a click does not give it the focus, and it is
  left out by Tab.

## Out of scope

- The document editor, which has specs of its own.
- Completion lists and lists of earlier texts inside a field.
