# Selections in the bottom bar

Observed in: public documentation only; nothing was measured
Observer: none; written on 2026-12-24
Sources: the documentation page options-text-editor-general under https://learn.microsoft.com/en-us/visualstudio/ide/reference/, as of October 2026, which
names the item "Selections" and says nothing about what it shows. Everything below is a decision, except that name.

## Summary

The bottom bar of the text editor says how much is selected and, when there is more than one, how many carets there are.

## Requirements

- **SELCOUNT-001** — **Text**. Left of the caret position (EDITOR-046), in the same style, stands "Sel: 12": how many characters are selected, in all selections
  together, or 0. With more than one caret "Carets: 3" follows it.
- **SELCOUNT-002** — **What counts**. Each character of the text counts as it does for the caret position (EDITOR-046). A line break counts as the characters it
  is stored as: one for LF or CR, two for CRLF. A selected part past the end of a line (EDITOR-116) has no characters and counts nothing.
- **SELCOUNT-003** — **Room**. The number of selected characters has room for all of the document, so nothing in the bar moves while a selection grows. The
  number of carets gets its room when there is more than one. Where the horizontal scroll bar goes (EDITOR-039) does not depend on the length of the text:
  the item counts with seven digits there. A bar that is too narrow for everything in it leaves this item out, before that of OVERWRITE-030.
- **SELCOUNT-004** — **Speed**. Counting takes no longer for a long selection than for a short one: no text is walked through. It is done again only when
  the selections or the text changed.
- **SELCOUNT-005** — **Panes**. Each pane of a split editor says what is selected in it, and so does the editor in a peek view.
- **SELCOUNT-006** — **Setting**. `editor.show-selection-count`, "Selections" on the page Text Editor > General (OPTEDITOR-001), shows the item; on by
  default (documentation: such an item can be switched off). It shows or hides the item at once in every editor. Agents may change it.
- **SELCOUNT-007** — **Automation**. The state of an open text document has `selectedCharacterCount` and `caretCount`, also while the item is hidden.

## Edge cases

- Selections never overlap, so no character counts twice.
- All of a text of 100,000 lines is selected: the count shows with the same frame as the selection.

## Out of scope

- The number of selected lines or words.
