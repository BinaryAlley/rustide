# Invisible characters

Observed in: nothing of its own
Observer: none; written from public documentation and decisions, 2026-12-24
Sources: https://learn.microsoft.com/en-us/visualstudio/ide/reference/options-text-editor-general and the Unicode
standard's names of the characters. What the first says is marked "documented"; everything else is a decision.

## Summary

Some characters cannot be seen in a text, or change how the text around them is drawn. Spaces and tabs are harmless but
sometimes in the wrong place. Characters that turn the direction of text can make code look like other code, and
characters without a width can make two different names look the same. Three settings make them visible.

## Requirements

### White space

- **INVISCHAR-001** — With "View whitespace" on, the editor shows the spaces and tabs of the text (documented). A space
  has a small dot in the middle of its place, at half the height of the line. A tab has an arrow that points right, over
  the whole width it takes. Both are in one dim color of their own (THEMEDARK-595). With the setting off neither is
  drawn.
- **INVISCHAR-002** — The marks of white space move nothing: every character, the caret and the selection stay where
  they are without them.
- **INVISCHAR-003** — Only spaces (U+0020) and tabs (U+0009) that are in the text have these marks. Line breaks have
  none, and neither has the room right of a line, or the name that stands for a collapsed region.
- **INVISCHAR-004** — The setting is `editor.view-white-space`, off by default (documented as a check box; seen off).
  The command `edit.view-white-space`, Edit > Advanced > View White Space (MENUBAR-031), turns it on and off, with
  Ctrl+E, S. The row, the shortcut and the box on the options page are the same thing: each shows and changes the one
  setting. The command can be used while the active document is one the text editor shows. The row has no check mark.

### Characters that turn the direction of text

- **INVISCHAR-010** — With "View bidirectional text control characters" on, each of these characters is drawn as a
  placeholder (documented, with this list): U+061C, U+200E, U+200F, U+202A to U+202E and U+2066 to U+2069.
- **INVISCHAR-011** — The placeholder is the character's code, such as `U+202E`, in a box, both in one color
  (THEMEDARK-596) whatever the color of the code around it. It takes as many columns as it has letters.
- **INVISCHAR-012** — With the setting on, code is never drawn in another order than it has in the file: neither by
  these characters, which then have no effect, nor by letters that are written from right to left. Each unbroken run of
  such letters is drawn from right to left, as it is read, but the runs and all that is between them stand from left to
  right in the order of the file.
- **INVISCHAR-013** — The setting is `editor.view-bidirectional-control-characters`, on by default (documented, as a
  protection against code that looks like something else). With it off, the characters are not marked and the text is
  drawn in the order that they and its letters ask for.

### Characters without a width

- **INVISCHAR-020** — With "View zero-width characters" on, characters that take no room of their own are drawn
  (documented) with the placeholder of INVISCHAR-011. They are U+200B, U+200C, U+200D, U+2060, U+206F and U+FEFF
  (documented), and of the same kind U+034F, U+180E, U+2061 to U+2064, U+206A to U+206E, U+E0001 and U+E0020 to U+E007F.
  A byte order mark at the start of a file is not part of the text and has none.
- **INVISCHAR-021** — The setting is `editor.view-zero-width-characters`, off by default (seen off).

### Both kinds of placeholder

- **INVISCHAR-030** — A placeholder is one character. The caret stands before it or behind it, never inside. A click on
  it puts the caret at the nearer side, and one arrow key goes past it. A selection covers all of it or none of it, and
  Backspace and Del delete it whole.
- **INVISCHAR-031** — Everything that is placed by columns goes by what is drawn: the text behind a placeholder, the
  caret, selections, marks, popups, rectangles of carets, and how far the view scrolls sideways.
- **INVISCHAR-032** — The text itself does not change: copying, saving and searching give the characters, not their
  placeholders. What typing writes into the file, such as how many spaces Tab inserts, does not depend on these
  settings, and the character number in the bottom bar (EDITOR-046) still counts each of them once.
- **INVISCHAR-033** — The name of a collapsed region (EDITOR-089) shows the codes of these characters as well, without a
  box.
- **INVISCHAR-034** — On a sticky line (STICKY-010) placeholders and the marks of white space are drawn as on the line's own
  row (decision): they show what its text is, unlike the marks that STICKY-011 leaves out.

### All three

- **INVISCHAR-040** — A change of a setting shows at once in every open editor, in both panes of a split editor and in
  the peek view, and is kept.
- **INVISCHAR-041** — The state of a document for agents says which of the three are on, and lists the placeholders on
  the lines in view: where each character is, its line and its code.
- **INVISCHAR-042** — The lines in view are those that can be seen: the sticky lines (STICKY-001) come first, and the lines
  that they cover are left out, as in the rest of the state (STICKY-040; decision).

## Measurements

| Item | Value | How measured |
|---|---|---|
| Dot of a space | 2 px at 100%, scales with the zoom | not measured; decision |
| Head of a tab's arrow | 3 px to each side at 100%, scales with the zoom | not measured; decision |

## Edge cases

- A tab that begins left of the view: the arrow is cut off at the edge, not made shorter.
- A tab behind a placeholder reaches the next multiple of the tab size from where the placeholder ends.
- Two placeholders side by side have a box each.

## Out of scope

- Marks for line breaks, no-break spaces and other spaces with a width.
- The Output window, comparisons, lists of results and the text fields: they draw these characters as before.
- With the settings off, a character without a width still takes one column for the caret although nothing is drawn, so
  the caret stands off the text behind it. It was so before.
