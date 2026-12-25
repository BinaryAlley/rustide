# Rename

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scale, editor zoom 90%
Observer: agent session, 2026-12-25
Sources: a sample solution of our own with two projects; public documentation of the rename refactoring in Visual Studio
(https://learn.microsoft.com/en-us/visualstudio/ide/reference/refactoring-rename-move). The captures named are kept in
`plan/inspiration/observer-2026-12-25/`

## Summary

Rename gives a symbol of the code a new name everywhere it is used: in the file, in the other files of its project, in the
other projects and in files that are not open. The user types the new name in a small box at the name and sees the places
in view change with every key.

Each requirement names its source: **observed**, **documented** (public documentation), **inferred** or **decision**.

## Requirements

### Starting

- **RENAME-001** — **Command** (observed). `edit.rename` "Rename...", F2, in the text editor's context menu (EDCTX-001) and
  in Edit > Refactor (MENUBAR-031). It acts on the name at the caret: the caret may stand in it, directly before it or
  directly behind it (the last is inferred). It works from any use of the symbol, not only from its declaration (observed).
- **RENAME-002** — **What can be renamed** (observed for local variable, parameter, method, property, class and namespace;
  the rest inferred). Every symbol that the open solution declares in source: also fields, events, constants, enum members,
  type parameters, local functions, labels, interfaces, structs, enums, records and delegates. On a constructor's name the
  type is renamed. For a name of several parts, such as a namespace `Orchard.App`, only the part at the caret is renamed. A
  member that overrides or implements another one is renamed together with it, and with all others that belong to it
  (inferred); when one of them is not in source, nothing is renamed (RENAME-003).
- **RENAME-003** — **Where it does nothing** (observed; the texts are ours). No box opens and a message says why:
  - on a keyword (also `int`), white space, a number, in a comment or a string, and on a name that means nothing known:
    "There is no name to rename here.";
  - on a symbol that comes from a library, such as `List` or `Trim`: "'Trim' comes from a library and cannot be renamed."

  The product shows a message box with an OK button. Rustide says it in the status bar (decision: as Go To Definition does,
  GODEF-005; nobody has to press a button to go on typing). `edit.rename` then fails with that text for an agent.
- **RENAME-004** — **Finding the places does not block** (decision; AGENTS.md rules 24 to 26). The box opens at once with the
  name in it and says that places are being searched until the number is known. The request is cancelled by Esc, by a change
  of the text and by closing the document. Enter before the answer is there renames as soon as it is.

### The box

- **RENAME-005** — **Place** (observed). The box lies over the text, directly below the line of the name: its left edge at
  the name's first character, its upper edge 1 to 3 px below the line. Where there is no room below, it is moved up as far as
  it takes to end at the lower edge of the text area, and may then cover the line itself; the text is not scrolled. It moves
  with the text when the view scrolls (inferred), and it is as wide as its widest row needs.
- **RENAME-006** — **Content**, from top to bottom (observed):
  1. a text field with the present name, all of it selected, which has the keyboard focus, and right of it a button with an
     arrow that folds the check boxes away (arrow up) or shows them (arrow down);
  2. only while the name is not valid: a red error mark and "The new name is not a valid name." (our words; RENAME-013);
  3. how much will change: "Rename will update 12 references in 5 files.", with "reference" and "file" in the singular for
     one. The number counts every place that changes, the declaration and the constructors included;
  4. check boxes (RENAME-008);
  5. in italics: "Enter to rename, Shift+Enter to preview".
- **RENAME-007** — **Folded away** (observed), the check boxes are not shown; rows 1, 3 and 5 stay. Whether they are folded
  away is remembered for the next rename. By default they are shown (decision).
- **RENAME-008** — **Check boxes** (observed, except where marked):

  | Label | Shown for | At the start |
  |---|---|---|
  | Include overload(s) | a method that has overloads | always off |
  | Include comments | everything | as the user left it; off by default (default inferred) |
  | Include strings | everything | as the user left it (inferred, as comments); off by default |
  | Rename symbol's file | a type whose name is the name of its file | on; whether it is remembered is not known, so it always starts on (decision) |
  | Rename file (type does not match file name) | a type whose file has another name | off and disabled |

  A change of a box changes the number of row 3 at once. *Include comments* also renames the word where it stands in a
  comment, documentation comments included, and *Include strings* where it stands in a string literal: whole words in the
  same case only (inferred; the word `basket` was not counted for `Basket`).
- **RENAME-009** — **Include overload(s)** renames the other methods of the same name in the type, and their uses, too
  (inferred from the label). *The product did not do so*: in two tries with the box ticked, once alone and once together with comments,
  the other overload kept its name and the number did not change. Rustide does what the label says (decision).
- **RENAME-010** — **Keys in the box** (observed for Enter, Shift+Enter, Esc; the rest decision): Enter renames, Shift+Enter
  opens the preview (RENAME-020), Esc gives up. Tab and Shift+Tab go through the field, the arrow button and the check
  boxes, and Space changes a check box. The field is the shared text field (TEXTFIELD) with its own undo.

### While typing

- **RENAME-011** — **The places change as the user types** (observed). With every key the new name stands at every place of
  the renamed symbol in the open documents, and only the marks of RENAME-012 say that it is not done yet. Documents with
  such places show the mark of unsaved changes in their tabs meanwhile, and their change bars show the lines as changed.
  Files that are not open do not change before Enter. Reference hints may show other numbers meanwhile; Rustide leaves them
  as they were (decision).

  In Rustide these changes are a preview (decision): they are drawn in place of the name, and the document's text, its
  history, its unsaved mark and what agents read as its text change only with Enter. A user sees the same, and giving up
  leaves no trace.
- **RENAME-012** — **Marks** (observed; colors under Measurements). Every place that will change has a fill behind the name
  and the name in dark green: before the first key grey, and the place where the rename was started bright blue; after it
  light green, the first place a slightly different green than the others. Comments and strings are marked only while they
  are included. Before the first key the product also marks the same letters elsewhere, even inside longer words: that is
  its marking of text that equals the selection, no part of this feature (inferred).
- **RENAME-013** — **Not a valid name** (observed). For a text that cannot be a name, such as `1a`, every place gets a red
  frame, row 2 of the box says so, and Enter and Shift+Enter do nothing; the box stays open. White space before and behind
  the name is ignored (decision).
- **RENAME-014** — **A keyword as the name** (observed) is allowed: it is written with the sign that makes it a name,
  `@class`. The user need not type the sign; the field shows `class`.
- **RENAME-015** — **An empty name** (observed): the name vanishes from the text at all places, no error shows, and Enter
  gives up as Esc does.
- **RENAME-016** — **A name that is taken** (observed). When the new name collides with another symbol, the places in
  conflict get a red dashed frame: the declaration of the other symbol and the uses whose meaning would change or become
  unclear. That needs a moment after the last key. Enter renames all the same, and the code then has the errors that
  follow; undo takes it back. The box of the product said nothing about it, though the public documentation says that it warns; Rustide's says in row 2 "The name is already
  used here. Enter renames anyway." (decision).
- **RENAME-017** — **Conflicts that can be solved** (inferred): where a use can keep its meaning by being written in
  full, such as `this.basket` beside a parameter `basket`, the rename writes it so and it is no conflict. Rustide
  takes these changes from the language service (decision).
- **RENAME-018** — **Leaving the box** (observed). A click into the text, outside the box, closes nothing: the caret goes
  there, the box stays open without the focus, and the places keep the new name. Undo in the editor then gives the rename
  up. Rustide (decision): Enter and Esc work for the open rename also while the editor has the focus; any other change of the
  text there, a switch to another document or closing the document gives the rename up. There is at most one open rename in the
  window, and starting another one gives up the first.

### Renaming

- **RENAME-019** — **Enter** (observed) changes every place in every file of the solution at once, closes the box and puts
  the focus into the editor with the caret at the end of the name where the rename was started. The view does not
  scroll and no file is opened. With the old name in the field it changes nothing and only closes the box (inferred).
  - Files that are not open are changed on disk at once.
  - The product also saves all open files it changed, together with changes the user had not saved before. Rustide
    leaves open files unsaved (decided in UNDOREDO-051).
  - A file that cannot be written, or that has changed since it was searched, stops the whole rename; nothing is changed
    then, and the status bar names the file (decision, as UNDOREDO-052).
- **RENAME-020** — **Preview** (observed). Shift+Enter opens the dialog "Preview Changes - Rename", with:
  - "Rename 'Basket' to 'Hamper':" over a tree of the changes: the symbol by its full name, below it one row for each file
    that changes, below that one row for each changed line, with its new text without the indentation. All is expanded, and
    every row has a check box, all ticked. Unticking a row leaves its changes out; unticking a parent row does so for
    everything below it (inferred);
  - "Preview Code Changes:" over a read-only editor with the new text of the file of the selected row, scrolled to its
    line, with the changed line marked;
  - the buttons Apply, the default, and Cancel. Apply renames what is ticked. Cancel or Esc goes back to the box, which
    still has the new name in it.

  The dialog can be made larger. Rustide draws it in the theme (decision). It may come in a stage of its own; until then the
  box leaves out the words about Shift+Enter (decision; AGENTS.md rule 30).
- **RENAME-021** — **The type's file** (observed). With "Rename symbol's file" on, `Basket.cs` becomes `Hamper.cs` on disk,
  in the Solution Explorer and in the document's tab, which stays open where it is. A type that shares its file with others
  still has its file renamed when the names are the same (inferred). When a file of the new name exists, the check
  box is off and disabled (decision). For a partial type in several files only the file at the caret counts (decision).
- **RENAME-022** — **Undo** (observed). One Undo, in any of the open files that changed, takes everything back: all open
  files, all files that are not open, and the file's name. The next Undo takes back what the user did before the rename.
  It is a global action (UNDOREDO-045 to UNDOREDO-057) with the description "Rename 'Basket' to 'Hamper'"; one that changes
  a single file is an ordinary step. The rename of the file belongs to this step, unlike one made in the Solution
  Explorer (UNDOREDO-045).
- **RENAME-023** — **Automation** (decision; AGENTS.md rules 22, 61 and 63). `edit.rename` takes the optional arguments
  `path`, `newName`, `includeOverloads`, `includeComments`, `includeStrings` and `renameFile`. Without `newName` it opens the
  box; with it, it renames at once, and fails without changing anything for a name that is not valid or that
  collides. An agent's rename is refused as a whole when it would change a file outside the folders the agent may use.
  An open rename is state: the old and the new name, the numbers, the check boxes, the error or conflict and the places with file,
  line and column.
- **RENAME-024** — **Settings** (decision). Kept between runs: whether the check boxes are folded away, Include comments and
  Include strings. OPTCSHARP-004 has two rows about rename: "Rename asynchronously" is left out there, and "Where
  should the rename UI be shown?" has only its value "Show UI Inline", which is what this spec describes, so the row is not
  shown.

## Measurements

By pixel runs in captures at 100% display scale, editor zoom 90% (rows of text 15 px tall).

| Item | Value |
|---|---|
| Box for a local variable, with check boxes | 200 × 111 px (x 239 to 438, y 843 to 953) |
| Border, fill | 1 px, #393939 above and below, #2E2E2E at the sides; #1F1F1F |
| Text field | 168 × 18 px, 6 px from the box's left edge and from its upper edge; border 1 px #7D7D7D |
| Selected text in the field | #337AB3 at the edge row, white text on the system's blue |
| Arrow button | its middle 15 px right of the field's right edge |
| Rows of check boxes | 20 px apart; boxes 14 px square, labels 20 px right of the box's left edge |
| Fill of the starting place before the first key | #81C1CD, name #016301, with a border #5E96AD |
| Fill of the other places before the first key | #535B57, name #016301 |
| Fill of the starting place while typing | #B6DCAC |
| Fill of the other places while typing | #ACD2BF |
| Frame of a place in conflict | 1 px #FF0000, dashed |
| Frame of a place with a name that is not valid | 1 px #FF0000, closed; fill #2F2F2F |

Captures: 2026-12-25-02-32-04.png (box on a local variable), 2026-12-25-02-32-07.png (while typing),
2026-12-25-02-32-47.png (class), 2026-12-25-02-32-55.png (method with an overload), 2026-12-25-02-33-14.png and
2026-12-25-02-39-00.png (conflicts), 2026-12-25-02-34-12.png (not valid), 2026-12-25-02-35-22.png (preview),
2026-12-25-02-35-45.png (folded away), 2026-12-25-02-36-09.png (after Enter), 2026-12-25-02-36-41.png and
2026-12-25-02-36-45.png (messages), 2026-12-25-02-38-54.png (no room below), 2026-12-25-02-39-49.png (type with another
name than its file).

## Edge cases

- A file with errors is renamed as well as the language service understands it.
- A name in a file of a project that did not load is not found and not changed.
- A read-only file: RENAME-019, the last point.
- A file that is not C#: the command is disabled, as other commands of the language service.
- Changes of names that the user makes by simply typing over a declaration, and the offer to carry them over, belong to
  [quick-actions.md](quick-actions.md).

## Out of scope

- Renaming a class with its file from the Solution Explorer: FILEOP-081.
- Suggestions for the new name.

## Open questions

1. Does a rename of a property written in XAML or Razor files change them? Not observed. Default: only C# files change.
2. How long may the box say that it searches in a large solution? Not observed. Default: until the answer or Esc.
