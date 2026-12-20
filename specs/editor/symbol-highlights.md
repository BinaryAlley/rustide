# Highlights of a symbol and of a selected text

Observed in: Visual Studio 2022, Windows, Dark theme
Observer: the operator's captures of 2026-12-20, measured by an agent session; what the operator wrote about them
Sources: five captures (not kept in the repository)

## Summary

A click on a name in C# code marks all places in the file where the same thing is used, and its declaration in another
color. Selecting a word, as with a double click, marks every place with the same text, and the scroll bar shows
where they are. So one sees at a glance where something is used in a file.

Each requirement names its source: **observed**, **operator**, or **decision**.

## Requirements

### The symbol at the caret

- **SYMHIGH-001** — When the caret is in a name of C# code, or directly behind it, every place in the document that means the same is
  marked (observed): a type, member, parameter, local variable, label, type parameter or namespace; also in documentation
  comments, such as the name of a parameter there (observed). A name that is written alike but means something else is
  not. They are there also while text inside that one name is selected, as after a double click (observed); a selection that
  goes beyond one name has none (decision).
- **SYMHIGH-002** — **Colors** (observed). The declaration has a fill of 64/111/17, every other place one of 17/61/111. When the
  declaration is in another file, all places here have the second color. Each has a border of 1 px, about 124/151/97 and
  83/114/148. The name keeps its color on top.
- **SYMHIGH-003** — The marks come once the caret has rested for 200 ms, and go at once when it leaves the name for a place that
  has none of them, when the selection goes beyond the name, or when the text is edited. Going from one marked place to
  another changes nothing, nor does selecting the name (decision).
- **SYMHIGH-004** — The scroll bar shows no marks for them (decision; the captures do not show it).
- **SYMHIGH-005** — When the language host cannot answer, nothing is marked and nothing is said (decision). An answer for an
  older text or another place of the caret is dropped (AGENTS.md rule 25), and a request that nobody needs any more is cancelled.

### A selected text

- **SYMHIGH-010** — When a text in one line is selected that is not only white space, by a double click or otherwise, every other
  place in the document with the same text is marked, **in capitals or small letters alike** and also as a part of a longer
  word (both observed), in code and in comments. At most 200 characters count, and with several carets or a rectangle
  there are no such marks (decision). It works in every file, without the language host.
- **SYMHIGH-011** — **Colors** (observed). The mark is 61/61/61 with an opacity of 80 %, without a border, and lies over the marks of
  SYMHIGH-001: on the background it gives 55/55/55, on a use of the symbol 52/61/71 with the border of that mark still to
  be seen. So both are told apart: where the same thing is used, and where only the same letters are. In the scroll
  bar each place has a small mark of 178/178/178 in the middle, 5 px wide and 6 px high, and near ones grow together. The
  selection itself keeps its color.
- **SYMHIGH-012** — The whole document is searched in the background; at most 100,000 places are marked. New marks take the place
  of the old ones without a moment between, and all go when the selection ends (decision).
- **SYMHIGH-013** — While the search of the Ctrl+F box or incremental search has marks in the document, those lie over these, and
  while the selected text is exactly what they look for there are none of these (decision).

### Both

- **SYMHIGH-020** — Nothing here holds up typing, scrolling or moving the caret (rule 24), also in a file of 100,000 lines.
- **SYMHIGH-021** — Two options, both on by default, take effect at once in open documents: **Text Editor > C# > Advanced >
  Highlight references to symbol under cursor** switches the marks of SYMHIGH-001, and **Text Editor > General > Show
  selection matches** those of SYMHIGH-010, with their marks in the scroll bar. Each works without the other.
- **SYMHIGH-022** — The state of the active document has `symbolHighlights`: `{ symbol: [{ start, end, kind }], selection: { count } }`
  with the places in view, where `kind` is `definition` or `reference` (AGENTS.md rule 61).

### The host

- **SYMHIGH-030** — The request `highlightSymbol` has `requestId`, `path`, `version` and `position`. The answer has `requestId` and an
  outcome of the same shape as that of `classify`: completed with `highlights`, in order and without overlaps, each with
  `start`, `end` and `kind` (`definition` or `reference`); cancelled; or failed with a message. Where there is no symbol,
  the list is empty. It is answered like a completion list: counting references gives way to it (REFHINT-014).
- **SYMHIGH-031** — `position` may be anywhere in the name or directly behind it. A constructor stands for its type (decision): asked there, the
  answer has the places of the type, and the constructor's own name counts as a reference. All declarations of a partial
  type in the file are definitions. Members that override or implement the one asked about belong to it (decision). A
  position behind the end of the text fails; an old version or a document that is not open counts as cancelled.

## Out of scope

- Marks for matching keywords such as `if` and `else`, other colors for places where something is written, and going from one marked
  place to the next with the keyboard.
