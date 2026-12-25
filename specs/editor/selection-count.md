# Selections in the bottom bar

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme, and only that the bottom bar has no such item while nothing is selected
Observer: the operator's captures of 2026-12-17 and 2026-12-18, read by an agent session on 2026-12-24
Sources: three captures of the text editor (2026-12-17-13-24-00, 2026-12-17-17-12-18 and 2026-12-17-17-13-18) and the one of the options page (OPTEDITOR-001),
not kept in the repository; the documentation page options-text-editor-general under https://learn.microsoft.com/en-us/visualstudio/ide/reference/, as of October 2026, which
names the item "Selections" and says nothing about what it shows. Everything below is a decision, except that name and what is marked as capture.

## Summary

While something is selected or there is more than one caret, the bottom bar of the text editor says how much is selected and how many carets there are.

## Requirements

- **SELCOUNT-001** — **Text**. Left of the caret position (EDITOR-046), in the same style, stands "Sel: 12" while something is selected: how many
  characters, in all selections together. With more than one caret "Carets: 3" follows it, or stands alone when nothing is selected. With one caret and
  nothing selected there is no such item (capture: two bars without one, although the options page has "Selections" switched on).
- **SELCOUNT-002** — **What counts**. Each character of the text counts as it does for the caret position (EDITOR-046). A line break counts as the characters it
  is stored as: one for LF or CR, two for CRLF. A selected part past the end of a line (EDITOR-116) has no characters and counts nothing.
- **SELCOUNT-003** — **Room**. While there is no item, nothing is kept free for it, and the horizontal scroll bar has the room (capture). From the moment that
  it is there, the number of selected characters has room for all of the document, so nothing in the bar moves while a selection grows. The number of carets
  gets its room when there is more than one, and then the item is as wide with "Carets: 3" alone as with both. The horizontal scroll bar gives the item its
  room: it gets shorter once when the item comes and longer once when it goes. Whether the scroll bar is in the bottom bar or in a row of its own
  (EDITOR-039) is decided without this item and that of OVERWRITE-030, so selecting never moves the scroll bar to another row nor changes the height of the
  text area. A bar that is too narrow for everything in it, even without a scroll bar, leaves this item out, before that of OVERWRITE-030.
- **SELCOUNT-004** — **Speed**. Counting takes no longer for a long selection than for a short one: no text is walked through. It is done again only when
  the selections or the text changed.
- **SELCOUNT-005** — **Panes**. Each pane of a split editor says what is selected in it, and so does the editor in a peek view.
- **SELCOUNT-006** — **Setting**. `editor.show-selection-count`, "Selections" on the page Text Editor > General (OPTEDITOR-001), lets the item show; on by
  default (documentation: such an item can be switched off). It shows only while "Show editing context in the editor" is on too (EDITOR-041). A change shows
  at once in every editor. Agents may change it.
- **SELCOUNT-007** — **Automation**. The state of an open text document has `selectedCharacterCount` and `caretCount`, also while the item is hidden.

## Edge cases

- Selections never overlap, so no character counts twice.
- All of a text of 100,000 lines is selected: the count shows with the same frame as the selection.
- A selection that has only room past the ends of lines (EDITOR-116) has no characters, so it counts as nothing selected.

## Out of scope

- The number of selected lines or words.

## Open questions

1. What the product shows while something is selected. In one of the captures (2026-12-17-17-13-18) a part of two lines is selected and the bar has no count
   either, although the captured options page, of a day later, has "Selections" switched on. A capture with several carets or a rectangle would tell more. Until
   then the item follows SELCOUNT-001.
