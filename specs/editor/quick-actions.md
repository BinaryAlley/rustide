# Quick actions

Observed in: Visual Studio 2022 (version not recorded), Windows 10, dark theme, 100% scale, editor zoom 90%
Observer: agent session, 2026-12-25
Sources: a sample solution of our own with two projects; public documentation
(https://learn.microsoft.com/en-us/visualstudio/ide/quick-actions). The captures named are kept in
`plan/inspiration/observer-2026-12-25/`

## Summary

Quick actions are the small changes the language offers at a place in the code: *fixes* for an error, a warning or a suggestion,
and *refactorings*, which rewrite code that is fine. A glyph in the margin says that there are some; a menu lists them,
shows what each would change, and applies the chosen one.

Each requirement names its source: **observed**, **documented** (public documentation), **inferred** or **decision**.

## Requirements

### The glyph

- **QUICKACT-001** — **Three glyphs** (observed; the most important one for the place wins):

  | Glyph | When |
  |---|---|
  | Light bulb with a red error mark at its lower right | there is a fix for an error |
  | Yellow light bulb | no such fix, but one for a warning or a suggestion |
  | Blue screwdriver | only refactorings |

  With nothing to offer, as on a blank line, there is none. The drawings are our own (AGENTS.md rule 16); the bulb exists as
  `quick-actions` (EDCTX icons).
- **QUICKACT-002** — **In the margin** (observed). It stands on the line of the caret, left of the change bar and the outlining
  glyphs and right of the line number. It takes no room: the text does not move. There is one at most in an editor, and it scrolls
  with its line.
- **QUICKACT-003** — **When** (observed; the delay is a decision). It appears a moment after the caret came to rest, within
  1.5 s in the product; after some mouse clicks it did not come at all. Rustide shows it 250 ms after the caret last moved
  and as soon as the answer is there, however the caret got there. It goes when the caret leaves the line or the text changes, and
  comes back when the new answer is there. While the caret moves inside the line the old one stays until then (decision, so
  that it does not flicker).
- **QUICKACT-004** — **Pointer on the glyph** (observed). It gets a frame and a drop-down arrow at its right, and the tooltip
  "Quick Actions (Alt+Enter or Ctrl+.)". A click opens the menu.
- **QUICKACT-005** — **Pointer on marked code** (observed). When the pointer rests on code that has an error, a warning or a suggestion
  with a fix, the same framed glyph with its arrow appears just below the pointer, left of the box with the message
  (`CS1061: ...`). Under the message stands the link "Show potential fixes" with the keys "(Alt+Enter or Ctrl+.)". Glyph
  and link open the menu for that place, without the caret having been there. Both go with the box.

### The menu

- **QUICKACT-006** — **Opening** (observed). `edit.quick-actions` opens the menu at the caret: Ctrl+., Alt+Enter, the first
  row of the context menu (EDCTX-001), or the glyph. It appears below the glyph; when the box of QUICKACT-005 is open, below
  the glyph at the pointer, for that place. When there is nothing to offer nothing opens (observed); Rustide then says "No quick
  actions here" in the status bar (decision, AGENTS.md rule 30). While the answer is on its way the editor stays
  usable, and moving the caret or Esc gives the request up (decision).
- **QUICKACT-007** — **Rows** (observed). One row for each action, in groups with thin lines between them. A group holds actions of
  one kind, such as "Generate Equals(object)" and "Generate Equals and GetHashCode". Order: fixes for errors and warnings,
  refactorings, fixes for suggestions, "Suppress or configure issues". A row whose action has variants has an arrow and opens
  a submenu ("Introduce constant": for this place, for all occurrences, as a local constant, ...).
- **QUICKACT-008** — **What is offered where** (observed). Fixes are offered for what is marked anywhere on the caret's line,
  refactorings for the code directly at the caret: at the start of a field's line there were fewer rows than on its name.
  With a selection the refactorings are those for the selected code (documented).
- **QUICKACT-009** — **Keys** (observed, except where marked). The first row is selected when the menu opens. Down and Up move and
  go round at the ends (observed for Up on the first row); Right opens a submenu, and on a row with a preview goes to its links; Left goes back; Enter applies,
  or opens the submenu of a row that has one; Esc closes the submenu or, in the menu, the menu (inferred for the steps). A click outside
  closes it and puts the caret there. Typing a character closes the menu and is typed (decision).

### The preview

- **QUICKACT-010** — **Beside the selected row** (observed) a box shows what the action would change, and
  the row gets a framed arrow at its right end. The box has, from the top:
  1. for a fix of an error or a warning, the symbol of its severity, the id as a link (`CS0246`) and the message, then a line; a suggestion such as the unneeded using directive has none of this. A long message is cut
     after three lines and has a button that unfolds it;
  2. the changed lines in the editor's font and colors, with one line of code around them and `...` where code is left out. A
     removed line has a red ground and `-`, an added one a green ground and `+`. When only a part of a line changed, both
     lines are darker and the changed words are framed;
  3. the link "Preview changes";
  4. for an action that can be applied in many places, "Fix all occurrences in:" with links (QUICKACT-013).

  For a submenu's row, the preview stands beside the submenu. The box stays inside the window (inferred).
- **QUICKACT-011** — **Preview Changes** (observed) opens a dialog named so: the action's name, a tree of the files and changes, a
  view "Preview Code Changes:" with the file as it would be, and the buttons Apply (default) and Cancel. Selecting a change
  shows its place. The product draws it white; Rustide draws it in the theme (decision).

### Applying

- **QUICKACT-012** — **Applying** (observed) closes the menu, changes the code at once and leaves the caret at its place in the code.
  The document is changed and not saved. One Undo takes it back. New code is formatted as FORMAT-009 says.
  - *Another file*: a method made in another file changes that file; its tab shows the unsaved mark, and the
    editor in front and its caret stay (observed). In the product Ctrl+Z in the file where the action was chosen did
    not take that back. In Rustide an action that changes several files is one global step (UNDOREDO-045), and one that changes only
    another file is a step of that file (decision). A file that is not open is opened in the background, changed and unsaved
    (decision), so that nothing is written without a save.
  - *The text changed since*: the action is worked out anew for the current text, or refused with a message in the status bar
    when it does not fit any more (decision; AGENTS.md rule 25).
- **QUICKACT-013** — **Fix all** (observed). The links are "Document", "Project" and "Solution", and for a fix inside a member also
  "Containing Member" and "Containing Type". Each opens the dialog of QUICKACT-011, titled "Preview Changes - Fix all
  occurrences" and headed by what is fixed where (`Fix all 'CS0219' in 'Fixes.cs'`). Here every row of the tree has a check box, all
  ticked, and Apply makes only the ticked changes. The result is one undo step, or one global step for several files. Finding the
  places can be cancelled (decision).

### What is offered in the common cases

- **QUICKACT-014** — **The first set** (observed). The tables give the rows about the marked code; refactorings for the same place
  follow them.

  | Case | Mark | Glyph | Rows, first to last | What the first one does |
  |---|---|---|---|---|
  | A type whose using directive is missing (`List<string>`) | error CS0246 | bulb, error | `using System.Collections.Generic;`, `System.Collections.Generic.List`, "Generate type 'List'" with a submenu | adds the directive in its alphabetical place among those there, `System` first; the second row writes the full name in place |
  | A variable that is never read | warning CS0219 | bulb | "Remove unused variable" | removes the declaration's line |
  | A using directive that is not needed | faded text | bulb | "Remove unnecessary usings" | removes all of them in the file |
  | A method that does not exist (`basket.Empty(limit, "now")`) | error CS1061 | bulb, error | "Generate method 'Empty'" | adds `public void Empty(int limit, string v)` at the end of the type, in its file, throwing `NotImplementedException`, and a missing `using System;`; names come from the arguments |
  | An interface that is not implemented | error CS0535 | bulb, error | "Implement interface", "Implement all members explicitly" | adds all missing members, each throwing `NotImplementedException`: a property as `=> throw ...`, a method with a body |
  | A field that could be readonly | three dots under its name | bulb | "Add readonly modifier", below the refactorings | adds `readonly` |
  | A name typed over at its declaration | dashed frame around the new name | bulb | "Rename 'limit' to 'bound'" | QUICKACT-015 |

  When several namespaces have the missing type there is one `using` row for each (documented).
- **QUICKACT-015** — **A name typed over** (observed). After the name in a declaration was changed by typing, the name has a dashed
  frame and the first row offers to carry the change to all uses, with a preview of them. Applying it is a renaming as in
  [rename.md](rename.md), without its box. The offer goes when the file is closed, the old name is back or the renaming was
  done (inferred). The product saved the file on applying; Rustide does not (UNDOREDO-051).
- **QUICKACT-016** — **Everything else the language service offers** (decision). The menu is not a fixed list: what the C# service
  gives for the place is shown, such as "Use implicit type", "Inline temporary variable", "Introduce constant", "Encapsulate field",
  "Generate constructor" or "Convert number". Left out are actions that need a dialog of their own ("Extract base class...") until
  that dialog exists, and "Suppress or configure issues" (see Out of scope).

### Other

- **QUICKACT-017** — **Typing never waits** (decision; AGENTS.md rules 24 to 26). What is offered is asked for in the background with
  the version of the text, cancelled when the caret or the text moves on, and worked out for the preview only when a row is
  selected. While the language host is away there is no glyph, and the command says so in the status bar.
- **QUICKACT-018** — **Automation** (decision). An agent reads the actions at a place as state: title, group, kind (error,
  warning, suggestion, refactoring), id of the diagnostic, submenu rows and whether Fix all is possible; asks for the preview of
  one as a list of changes by file; and applies it by `edit.apply-quick-action` with the same outcomes and undo. No
  permission is needed, since undo takes it back and nothing is saved.
- **QUICKACT-019** — **Settings** (decision). "Show preview for rename tracking" (OPTCSHARP-004, on as seen) shows the preview of
  QUICKACT-015's row; its stage is with this feature. No other setting of `specs/options/` belongs to the glyph or the menu.
- **QUICKACT-020** — **Files without a language service** have no glyph, and the command is disabled (decision).

## Measurements

At 100% scale and the dark theme. A color stands for a theme token (AGENTS.md rule 23).

| What | Value |
|---|---|
| Glyph | 13 x 14 px, its left edge 90 px from the left of the window, 27 px left of the outlining glyph's middle |
| Glyph with the pointer on it or the menu open | box of 31 x 20 px with the arrow, ground `#2e2e2e`, frame 1 px `#3d3d3d` |
| Bulb | outline and filament yellow, brightest pixel `#c3af7e`; foot gray; error mark `#cd4c55` with a dark cross |
| Screwdriver | handle blue, brightest pixel `#4988b8`; blade gray |
| Menu | ground `#2e2e2e`, frame 1 px `#3d3d3d`, text in the menus' color, a light gray; rows about 22 px high, 19 to 20 px inside a group |
| Selected row | `#3d3d3d`; its framed arrow 20 px square, frame 1 px `#6456bf` |
| Preview box | ground `#2e2e2e` with the code on `#1f1f1f`; 370 px wide here, wider for long lines; stands against the menu's right edge, 1 px lower |
| Link | `#83beeb` |
| Whole line removed or added | `#3c0000`, `#265e4d` |
| Line changed in part, removed or added | `#2d0000`, `#15352c`; its changed words `#3c0000` framed `#ff6666`, and `#265e4d` framed `#76923c` |
| Preview Changes dialog | 544 x 404 px at first, can be resized |

Captures: 2026-12-25-02-55-13.png and 2026-12-25-02-55-15.png (missing using, previews), 2026-12-25-02-55-35.png (applied),
2026-12-25-02-55-41.png (unused using), 2026-12-25-02-55-57.png (interface), 2026-12-25-02-56-26.png (method),
2026-12-25-02-56-41.png (field, submenu), 2026-12-25-02-57-05.png and 2026-12-25-02-57-11.png (bulb with error, screwdriver),
2026-12-25-02-57-51.png to 2026-12-25-02-58-02.png (bulb, pointer on it, menu, box at marked code), 2026-12-25-02-58-39.png
(Preview Changes), 2026-12-25-02-58-57.png (Fix all), 2026-12-25-02-59-21.png (suppressing), 2026-12-25-02-59-32.png (other file
changed), 2026-12-25-02-59-52.png (interface implemented), 2026-12-25-03-00-07.png and 2026-12-25-03-00-10.png (name typed over).

## Edge cases

- Several errors on one line: the fixes of all are offered, those at the caret first (inferred).
- A read-only document: no glyph, and the command is disabled (decision).
- Several carets: the actions are those of the main caret (decision).
- A menu taller than the room below opens upward, and scrolls when neither side is enough (inferred).
- An action that would change nothing any more is not offered (inferred).

## Out of scope

- "Suppress or configure issues": a submenu that puts `#pragma warning disable` around the code or sets a severity in
  `.editorconfig`. A round of its own.
- Actions that need a dialog, such as Extract base class; Remove and Sort Usings as a command; code cleanup.
- Everything of an assistant service.

## Open questions

1. How do several namespaces with the same type name show? Not observed. Default: a row for each, sorted, those of the solution's
   own projects first.
2. Why did the glyph not come after some mouse clicks in the product? Default: QUICKACT-003, always.
