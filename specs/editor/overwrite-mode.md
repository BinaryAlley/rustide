# Overwrite mode

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme, and only that the bottom bar has no item for the mode while a document inserts
Observer: the operator's captures of 2026-12-17 and 2026-12-18, read by an agent session on 2026-12-24
Sources: three captures of the text editor (2026-12-17-13-24-00, 2026-12-17-17-12-18 and 2026-12-17-17-13-18) and the one of the options page (OPTEDITOR-001),
not kept in the repository; the documentation page options-text-editor-general under https://learn.microsoft.com/en-us/visualstudio/ide/reference/, as of October 2026, which
names the item "Insert/Overwrite" and says nothing about what it shows or how overwriting works. Everything below is a decision, except that name and what is
marked as capture.

## Summary

The key Insert switches a document between inserting what is typed and overwriting the text behind the caret with it. This spec covers typing, the caret, the
command and the item in the bottom bar.

## Requirements

### Switching

- **OVERWRITE-001** — **Command**. `edit.toggle-overwrite-mode`, "Toggle Overwrite Mode", with the shortcut Ins, switches the editor in use between inserting
  and overwriting. It names a document with the argument `path` as the other editor commands do. It changes no text, is no step to undo and does not
  mark the document as changed. A document that is closed to an agent stays as it is (GITBASE-098).
- **OVERWRITE-002** — **One mode for each document**. Each document has its own mode, and one that is opened begins with inserting. Both panes of a split
  editor have the same one. The text of a peek view cannot be changed (PEEK-007), so the command says so there and switches nothing.

### Typing

- **OVERWRITE-010** — **A typed character** takes the place of the character behind the caret, and the caret goes behind it. A character is what the caret
  passes with one step to the right; a tab character counts as one, however many columns it spans. A line break is never replaced: at the end of a line,
  typing inserts.
- **OVERWRITE-011** — **Carets and selections**. With several carets each one replaces the character behind it. Where something is selected, typing replaces the
  selection and nothing behind it, as while inserting; so does a rectangle, each line its part. In a rectangle without width each line replaces the
  character behind its caret. A caret past the end of its line fills the line up to it and inserts (EDITOR-116, EDITOR-131).
- **OVERWRITE-012** — **What inserts all the same**: pasting, dropping, Enter, Tab, `editor.insert-text` with more than one character, an item of the
  completion list, and every command that puts in text. Such an item takes the place of the word that is being completed, as while inserting, and
  nothing behind it; the typed character that chose it then overwrites. The indentation that a new line or a closing brace gets is worked out as while
  inserting.
- **OVERWRITE-013** — **Brackets and quotes**. While overwriting, no closing character is added to a typed opening one (EDITOR-124), because it would push the
  text behind it away. A closing character that was added before is stepped over as while inserting (EDITOR-125), and a selection is still put between the
  two (EDITOR-124).
- **OVERWRITE-014** — **Undo**. A run of typed characters is one step, as while inserting, and undoing it brings back every character that it replaced.
  Switching the mode ends the run.
- **OVERWRITE-015** — **Input methods**. Text that is still being composed (EDITOR-064) is put in without replacing anything, so that it can grow, shrink and be
  given up without loss. When it is finished it takes the place of as many characters behind it as it has, up to the end of the line.

### Caret

- **OVERWRITE-020** — **A wide caret**. A caret at which typing would replace a character covers that character: it is as wide, and a tab counts with all
  the columns it spans. Every other caret is the thin one: at the end of a line, past it, and with a selection. So the caret tells what typing will do.
- **OVERWRITE-021** — **Color**. The wide caret has the color THEMEDARK-580, through which the character can be read. It blinks as the thin one does
  (EDITOR-093).

### Bottom bar

- **OVERWRITE-030** — **Item**. A boxed item like that of EDITOR-047, left of it, shows OVR while the document overwrites. While it
  inserts there is no such item and nothing is kept free for it (capture: three bars without one, although the options page has "Insert/Overwrite" switched
  on; that it shows while overwriting is a decision). A click on it switches back to inserting as the command does, with which the item goes, and leaves the
  keyboard where it is. Resting the pointer on it says what it is. A peek view has no such item. The horizontal scroll bar gives it the room, and where that
  is does not change (SELCOUNT-003). In a bar that is too narrow for everything in it, this item is left out after that of SELCOUNT-001, so that the zoom
  box and the items of EDITOR-046 to EDITOR-048 keep their size.
- **OVERWRITE-031** — **Setting**. `editor.show-typing-mode`, "Insert/Overwrite" on the page Text Editor > General (OPTEDITOR-001), lets the item show; on by
  default (documentation: such an item can be switched off). It shows only while "Show editing context in the editor" is on too (EDITOR-041). A change shows
  at once in every editor. The key Insert works all the same.
  Agents may change it.

### Automation

- **OVERWRITE-040** — The state of an open text document has `isOverwriting`, whether it is overwriting, also while the item is hidden.

## Edge cases

- Overwriting next to each other: with carets before and behind one character, each replaces its own.
- Backspace and Delete do what they do while inserting.
- An input method that ends without handing over a finished text leaves what it composed in place, inserted.

## Out of scope

- Keeping the mode when a document is closed and opened again.
