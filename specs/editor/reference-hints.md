# Reference hints

Observed in: Visual Studio 2022, Windows, Dark theme
Observer: the operator's captures of 2026-12-20 and 2026-12-30, measured by an agent session; what the operator wrote about them
Sources: three captures (not kept in the repository); the public page "Find code changes and other history" of Microsoft Learn
## Summary

Above each type and member of a C# file stands a small gray line that says how often it is used, such as "65 references".
A programmer sees at a glance what is used a lot and what is not used at all, without searching.

Each requirement names its source: **observed**, **operator**, **documentation** (public), or **decision**.

## Requirements

### The line

- **REFHINT-001** (stage 1) — Above the first line of each type, delegate, constructor, method, property and indexer in a C#
  file stands a line with its hint. It stands below the attributes and the documentation comment, right above the line
  where the declaration itself begins (observed). Fields, events, operators, finalizers, members of an enum, local functions
  and accessors have none (decision). Where several begin in one line, the line has one hint, that of the first (decision).
- **REFHINT-002** (stage 1) — The text is "1 reference" or "65 references", "0 references" for none (decision), and
  "99+ references" for 100 and more (observed). While the number is not known it is "- references" (operator).
- **REFHINT-003** (stage 1) — **Look.** The line is three quarters as high as a line of text, 13 px at 100%, rounded to whole
  pixels; its text is in the UI font at about three quarters of the editor's size, in a gray of 153/153/153, and begins at the
  column where the declaration begins (observed: 11.5 px for lines 15.5 px apart). Everything of it zooms with the editor.
- **REFHINT-004** (stage 1) — It is no line of the text: it has no number (EDITOR-006), no caret goes there, it is never
  selected, copied, found or saved. Structure guides and the lines of the outlining margin go on through it (observed), and the
  highlight of the caret's line does not cover it (observed).
- **REFHINT-005** (stage 1) — A declaration that is hidden in a collapsed region has no hint. The header of a collapsed
  declaration keeps its own (decision).
- **REFHINT-006** (stage 2) â€” **The text of the line is a button** (operator, 2026-12-30: a click did nothing). Over the text the
  pointer is a hand and the text is underlined (decision); beside it the line stays without use, with the normal pointer. A
  click on it opens the list of the references (REFHINT-050). "- references" is no button and opens nothing, because nothing
  is known to list (decision). "0 references" is one: the list says that there are none.
### When

- **REFHINT-010** (stage 1) — The lines are there as soon as the syntax pass knows the declarations, with "- references", and
  the numbers follow later, after the colors (operator). So the text does not jump when a number comes (decision).
- **REFHINT-011** (stage 1) — **The text does not move on the screen** when lines of hints come or go, because of an edit, the
  option or the first pass: the first line in view stays where it is. Only at the very top of the text the view stays at the
  top, so that a hint above the first line shows (decision).
- **REFHINT-012** (stage 1) — Only for declarations in view, and a screenful below them, numbers are asked for, one after
  the other for all documents together, those in view first. Scrolling away gives up what has not begun (decision).
- **REFHINT-013** (stage 1) — After an edit in any open document the numbers stay as they are and move with their declarations.
  Once nobody has edited for 2 seconds, those in view are asked for again, and each old number shows until the new one comes
  (decision).
- **REFHINT-014** (stage 1) — Counting never holds up typing, scrolling, coloring or the completion list (AGENTS.md rule 24).
  A request whose answer nobody needs any more is cancelled (rule 26). An answer for an older text is mapped or dropped
  (rule 25).
- **REFHINT-015** (stage 1) — When counting fails, or the language host is not there, the line shows "- references" or the
  last number, and says nothing else. From the moment a solution is opened until the language host has loaded it, nothing is
  counted, because each file would be counted alone (2026-12-20). When the host is back, or the solution has finished loading, the numbers in view are
  asked for again (decision).
- **REFHINT-016** (stage 1) — **A number is shown only when it is known** (operator, 2026-12-27; AGENTS.md rule 30).
  Uses can lie in every C# project of the solution. So while a C# project that the solution names could not be loaded, a
  number says what was found in the others, and "0 references" is never shown: the line has "- references", or the last
  number, instead. The same holds for every document while the solution itself, or the project of the document, could not
  be loaded. A project counts as not loaded when its file is not there or cannot be read, or nothing it refers to was
  found, not even .NET itself. The language host answers `failed` in place of 0, and the message names the projects. A
  project in another language and one without C# files do not count as missing. Once a later load has brought the
  projects, the numbers in view are asked for again.

- **REFHINT-017** (stage 1) — **Nothing is counted twice** (operator, 2026-12-29: the numbers felt slow; the rules are
  decisions). The language host keeps the numbers it counted, with the files that the uses are in, while the solution stays as
  it is. So a file that is opened again has its numbers at once. After edits that change only the inside of bodies and the
  initializers of fields, only the edited documents are searched again, because no other document's uses can have changed.
  After any other change everything is counted anew. A number is always the one that a new count would give.
- **REFHINT-018** (stage 1) — Once a solution is loaded, the host reads ahead which names its files have, which every count
  needs first (decision, 2026-12-29). That gives way to every request that somebody waits for, to counting and to the margin
  of inheritance, runs with a lower priority, and ends when the solution is closed.

### What counts

- **REFHINT-020** (stage 1) — All places in the source files of the open solution where the symbol is used, the declaration itself
  not counted. What is used through an interface or a base class counts as Roslyn relates them (decision). Each place
  counts once, also when a file belongs to several projects or target frameworks. Places in generated code that is in no file
  do not count. A place where the symbol is used implicitly, such as a target-typed `new()`, counts too, and so does a
  reference in an XML documentation comment such as `<see cref="..."/>` (operator, 2026-12-22: the count matches the
  editor's reference count in Visual Studio).
- **REFHINT-021** (stage 1) — In a file that belongs to no project the places in that file count (decision).
- **REFHINT-022** (stage 1) — Text of open documents counts as it is now, saved or not.

### The host

- **REFHINT-030** (stage 1) — The request `countReferences` has `requestId`, `path`, `version`, `position` (where the name
  begins) and `limit`. The answer `countReferences` has `requestId` and an outcome of the same shape as that of
  `classify`: completed with `count`, at most `limit`, and `hasMore`, which says that there are more than `limit`;
  cancelled; or failed with a message. Where no symbol is declared at the position, it completes with `count: null`.
- **REFHINT-031** (stage 1) — The host stops counting as soon as it knows that there are more than `limit`. A `limit` of 0 only
  tells whether there is any. A version that the host does not have, a path that is not open, and a position behind the end of
  the text fail as they do for `classify`.
- **REFHINT-032** (stage 1) — The request runs beside others: a `classify` or a completion that comes while it runs is answered
  without waiting for it.

### Option and agents

- **REFHINT-040** (stage 1) — **Text Editor > Reference Hints > Enable reference hints** (OPTEDITOR-006), on by default,
  shows or hides all lines at once in all open editors. While it is off nothing is counted.
- **REFHINT-041** (stage 1) — The state of the active document has `referenceHints`: for each hint in view its `line`, its `text`
  and its `count` (null while it is not known), so an agent reads what a person sees (AGENTS.md rule 61).

### The list of the references

- **REFHINT-050** (stage 2) â€” **A click on the hint** opens a box with the places, grouped by file with the number for each,
  each with its line number and the line's text with the name marked; "Collapse All" below; a button at the top right that
  moves the list into a tool window; a double click goes to the place (observed, captures of 2026-12-20 and 2026-12-30).
- **REFHINT-053** (stage 2) â€” **Look of the box.** It is 700 px wide, or as wide as the window leaves room for, and begins 18 px left of the
  hint. It has a border and a small triangle that points at the middle of the hint's text (observed). It stands above the hint,
  and below it where there is no room above (decision). It is as high as its rows, of 19 px each, at most seven, and scrolls
  when there are more (observed).
- **REFHINT-054** (stage 2) â€” **Rows.** The heading of a file has a triangle that folds it, its folder from the solution's folder on,
  the file's name in bold and the number of its places in brackets. Outside the solution's folder the whole path stands there
  (decision). Below it stands each place: the icon of the symbol, the line number, a colon, and the line's text with the name
  marked, cut off with "..." where it does not fit (observed). Files are ordered by their paths and places by their lines
  (decision). A place in a file of several projects or target frameworks stands there once, as it counts once (REFHINT-020). All files are unfolded at first (observed). Resting on a place shows the lines around it (documentation), as in the
  results of Find All References (FINDREF-011).
- **REFHINT-055** (stage 2) â€” **It opens at once and fills** while the language host searches, with the moving line of FINDREF-004
  (decision). It asks the question of Find All References (FINDREF-025) at the name of the declaration, so it lists every place and
  not only the 99 that the hint counts. Closing the box cancels the search. When none was found, the box says so.
  A search that failed says why, as FINDREF-005 has it.
- **REFHINT-056** (stage 2) â€” **Keys.** The box has the keyboard while it is open. Up, Down, Page Up, Page Down, Home and End move the
  selection; Right unfolds a file, Left folds it, and Left on a place goes to the heading of its file; Enter goes to the
  selected place, or folds or unfolds the selected file (operator for arrows and Enter; the rest is a decision). Esc and a press
  outside the box close it, and the keyboard goes back to the text.
- **REFHINT-057** (stage 2) â€” A double click or Enter on a place closes the box and goes there, with the caret before the name. The jump
  is recorded, so Navigate Backward comes back (operator).
- **REFHINT-058** (stage 2) â€” **The keyboard opens it too**: Alt+2 (documentation) opens the list of the declaration that the caret
  is in, the innermost one with a hint. Without one, or when its number is not known, the status bar says why. In the merge
  editor Alt+2 keeps its meaning.
- **REFHINT-059** (stage 2) â€” It works in every editor that has hints: a split editor's panes, a comparison (COMPARE-036), a floating
  document. An editor between the lines of another one has no hints, so the peek view has no such list. One list is open at a
  time, and it closes when its document goes from the screen (decision).
- **REFHINT-052** (stage 2) â€” **The list in a tool window.** The button at the top right of the box closes it and shows the same
  list in a tool window below the documents, titled with what the list is and the member with its type in front, for
  example "References - Cart.Total" (observed, capture of 2026-12-20; the name is ours, AGENTS.md rule 19). The list is the same.
  At the lower edge stand "Collapse All" and, only here, "Refresh" (observed), which searches again. The window has no toolbar
  and no headings of columns (observed). It is one of the windows of FINDREF-018 whose results are kept, so the next Find All
  References uses another one (decision), and docks, hides and closes like any other. A search that still ran begins anew in the
  window (decision).
- **REFHINT-060** (stage 2) â€” **Refresh** searches at the declaration, wherever edits have moved it. Its file has to be open, since a
  search asks about the text as it is now; otherwise the status bar says so (decision). Folded files stay folded.
- **REFHINT-061** (stage 2) â€” **Commands.** `editor.show-references` has `path` and `line`, a line with a declaration that has a hint; without
  a line the caret counts. `reference-list.move-to-window` and `reference-list.close` act on the open box. While it is open, the
  commands of the results, `symbol-results.select`, `open`, `toggle-group`, `collapse-all`, `refresh` and the steps to the next and
  previous location, act on it (decision: the box is one more place where results stand).
- **REFHINT-062** (stage 2) â€” **State.** `reference-list` is null while no box is open. Otherwise it has the file and the line of the
  declaration, the title, whether the search runs, the problem or message, the groups with their files, and the places as
  FINDREF-022 lists them. An agent is told only of places in files that it may read, and every number counts only these.

### Later

- **REFHINT-051** (later) â€” Status of tests, "tested by", and hints for other languages. More hints can stand in the same line behind
  a "|", each a button of its own.
## Open questions

- Whether events, operators and fields should have hints too.
