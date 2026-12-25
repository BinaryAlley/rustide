# Brackets that belong together

Observed in: nothing of its own; the options and their values were seen in a capture of the options window (OPTEDITOR-001)
Observer: agent session, 2026-12-24, from public documentation only
Sources: public documentation, as of December 2026:

- options-text-editor-general under https://learn.microsoft.com/en-us/visualstudio/ide/: what the two options do;
- walkthrough-displaying-matching-braces under https://learn.microsoft.com/en-us/visualstudio/extensibility/: where the
  caret has to stand;
- fonts-and-colors under https://learn.microsoft.com/en-us/visualstudio/ide/reference/: the look of the mark;
- be94e8aw under https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2008/, a page about an
  older version: which pairs there are;
- the article "Adding color to bracket pairs" on https://devblogs.microsoft.com/visualstudio/: the colors of nested pairs.

## Summary

In code with many brackets it is hard to see which two belong together. When the caret stands at a bracket, it and its
partner are marked. If the user wants it, the brackets also have a color for each level of nesting, so that a block can
be followed without moving the caret.

Each requirement names its source: **documented** or **decision**.

## Requirements

### Which brackets there are

- **BRACKET-001** — The pairs are `(` `)`, `[` `]`, `{` `}` and the angle brackets around type parameters and type arguments
  (documented). `<` and `>` as operators are none (decision).
- **BRACKET-002** — Brackets in comments, strings, character literals and code that is switched off by `#if` do not count, and
  neither do escaped ones in an interpolated string. Those around and inside the holes of an interpolated string do
  (decision). Where a hole begins with several braces, as in a raw string with `$$`, each of them counts by itself
  (decision).
- **BRACKET-003** — A closing bracket belongs to the nearest opening one of its kind before it that no other closing one
  belongs to. Each kind is looked at by itself: in the wrong code `( [ ) ]` both pairs are found (decision). A bracket
  that is left over has no partner.
- **BRACKET-004** — What is a bracket follows from the coloring by syntax (SYNTAX-001), without the language host (decision). So a
  bracket just typed counts as soon as it has its color, and files whose language Rustide does not color have none of
  what is described here (decision).

### Marks at the caret

- **BRACKET-010** — When the caret stands directly before an opening bracket or directly behind a closing one, that bracket and
  its partner are marked, wherever the partner is (documented). A bracket without a partner is not marked, and nothing is
  marked for a caret that stands elsewhere (decision).
- **BRACKET-011** — When both apply, as in `f()|(x)`, the closing bracket behind which the caret stands counts, because it is the
  one just typed (decision). If that one has no partner, the opening one counts (decision).
- **BRACKET-012** — While text is selected, nothing is marked for that selection's caret (decision). Of several carets each has its
  marks (decision). A caret past the end of its line stands at no bracket (decision).
- **BRACKET-013** — The mark is a gray box behind the character (documented), with a border (decision): THEMEDARK-562. The
  character keeps its color. The scroll bar shows no marks for them (decision).
- **BRACKET-014** — Where marks lie over each other, these lie over the fill of a selection and over the marks of a symbol and of a
  selected text (SYMHIGH-001, SYMHIGH-010), and under those of a search and of the debugger (decision).
- **BRACKET-015** — The marks follow the caret and the text at once (decision). In a split editor both panes show the marks of the
  caret in the pane with the focus, as they do with those of a symbol; the peek view has marks for its own caret (decision).

### Colors by level

- **BRACKET-020** — When switched on, the brackets `()`, `[]` and `{}` have a color by how many pairs of these three kinds are
  around them, and partners have the same color (documented). There are four colors, THEMEDARK-563, and the fifth level
  begins with the first again (documented: that four colors repeat; decision: which).
- **BRACKET-021** — Angle brackets keep the color of punctuation and do not count as a level (documented). So does a bracket without
  a partner (decision).
- **BRACKET-022** — In wrong code where pairs cross each other, as in `( [ ) ]`, each bracket has the color of its own place, so
  partners can differ there (decision).
- **BRACKET-023** — The marks at the caret, the selection and fading (SYNTAX-090) work with these colors as with any other. A mark
  that gives the text a color of its own, as that of the next statement does, goes before them (decision).
- **BRACKET-024** — On a sticky line (STICKY-010) a bracket has the same color as on its own row (decision).

### Both

- **BRACKET-030** — Two options on the page Text Editor > General (OPTEDITOR-001) take effect at once in every open editor:
  **Automatic delimiter highlighting**, setting `editor.automatic-delimiter-highlighting`, on by default, switches the
  marks; **Enable brace pair colorization**, setting `editor.brace-pair-colorization`, off by default, the colors
  (documented; the defaults as seen). Each works without the other.
- **BRACKET-031** — Nothing here holds up typing, scrolling or moving the caret, also in a file of 100,000 lines whose outermost
  brace is at the caret: the whole text is never searched for it on the user interface thread, and colors are worked out for
  the lines in view only (AGENTS.md rules 24 and 46).
  In a line that is wider than the view, the work for one frame does not grow with the length of the line either: the levels at the left edge of the view
  come from work in the background or from what was found out before (decision, 2026-12-25).
- **BRACKET-032** — The state of a document has `matchingBrackets`, a list with `{ start, end }` for each marked bracket, in bytes
  and in the order of the text (AGENTS.md rule 61). It has nothing about the levels (decision): an agent reads the text.

## Edge cases

- An empty pair, `()`: with the caret between its brackets nothing is marked, because it stands behind the opening and
  before the closing one (decision).
- Two carets at the two brackets of one pair mark it once (decision).
- A bracket in a line that is hidden in a collapsed region: its partner is marked all the same, and the hidden one shows its mark
  when the region is expanded (decision).

## Out of scope

- Marks for quotes, for `#region` and `#endregion` and for `#if`, `#else` and `#endif`. Only the page about the older version
  names them, there as something that shows for a moment after the closing part was typed, in bold; the current pages
  name braces, and signs that separate parameters or items, without saying when or how these are marked.
- Lines that connect the brackets of a pair, colors for angle brackets, and choosing the colors.
- Going to the matching bracket, which EDITOR-113 describes.
