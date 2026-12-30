# Rename

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scale, editor zoom 90%
Observer: agent session, 2026-12-25
Sources: a sample solution of our own with two projects; public documentation of the rename refactoring in Visual Studio
(https://learn.microsoft.com/en-us/visualstudio/ide/reference/refactoring-rename-move); for the messages, the public interface
and the MIT-licensed source of Roslyn 5.12.0 (https://github.com/dotnet/roslyn). The captures named are kept in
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
  - **While the solution is loading** (decision, 2026-12-28) nothing is renamed, since uses in projects that are not there yet would be missed and the code would be broken without a word: no box opens, and the status bar, or
    the answer to an agent, says "The solution is still loading. Rename when it is there." So it is until the language host has every project that can be loaded, also when the solution is loaded again in the middle of a
    rename, which gives that up.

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

  In detail (decisions, 2026-12-28):
  - Every editor takes part that shows the text the places were found in: each open document, both panes of a split one, Peek Definition and the document's side of a comparison. A document that is opened meanwhile
    follows, unless its text is another one than that searched.
  - The new name is drawn as it is in the field, without the white space around it and without the sign of RENAME-014, which comes with Enter, as does what RENAME-017 writes in full. Of a text longer than a name may
    be, the first 512 code units are drawn.
  - The name at a place is one thing meanwhile: a click goes to its nearer end, and a caret inside the old name shows behind the new one. All that stands behind it on the line moves along: text, marks, wavy lines, selections and tabs.
    The view can be scrolled as far right as the longer lines need. It is not made narrower for a shorter name.
  - The tab gets its mark, and the lines with places get bars of changed lines that are not saved, in the margin and in the scroll bar, from the first key on and until the field has the old name again. Saving, closing and what
    `isDirty` and `changeMarks` tell go by the document, which has not changed.
- **RENAME-012** — **Marks** (observed; colors under Measurements). Every place that will change has a fill behind the name
  and the name in dark green: before the first key grey, and the place where the rename was started bright blue; after it
  light green, the first place a slightly different green than the others. Comments and strings are marked only while they
  are included. Before the first key the product also marks the same letters elsewhere, even inside longer words: that is
  its marking of text that equals the selection, no part of this feature (inferred).

  In detail (decisions, 2026-12-28): the marks come with the answer about the places. The colors of "while typing" stay once something was typed, also when that is the old name again. The marks of the symbol at the caret
  (SYMHIGH-001) are not shown in an editor that has these marks. An empty name has no mark, as it has no width.
- **RENAME-013** — **Not a valid name** (observed). For a text that cannot be a name, such as `1a`, every place gets a red
  frame and keeps the color that it has as code, row 2 of the box says so, and Enter and Shift+Enter do nothing; the box stays open. White space before and behind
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

  The dialog can be made larger. Rustide draws it in the theme (decision). RENAME-038 has the details.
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
  collides. An agent's rename is refused as a whole when it would change a file outside the folders the agent may use, or
  without the permissions of RENAME-034.
  In detail (decisions, 2026-12-28): it renames at the caret. A single `@` before the name is not part of it, and an empty name is not valid here. What is surely no name (RENAME-035) is refused at once, and an open rename stays. A name that stays the same changes nothing and is no
  failure. A collision says "Nothing was renamed: 'Hamper' is already used in 'Basket.cs' (line 3)." with at most ten places, for a person too. Text that is edited before the answer is there stops the
  rename with the message of RENAME-032, and starting another rename gives up the one before, unless its files are being changed already.
  An open rename is state: the old and the new name, the numbers, the check boxes, the error or conflict and the places with file,
  line and column.
- **RENAME-035** — **The box in detail** (decisions, 2026-12-28).
  - **Which name.** With several carets or a selection it is the name at the main caret; the others change nothing. In a collapsed region the box lies below the row that stands for it. In Peek Definition and wherever
    else a document is edited inside another view, the box lies in that view. The texts of a comparison cannot be renamed in yet, as RENAME-032's change of several files cannot go through a comparison: the command says so.
    A document that is not on the screen has no box: "The document is not on the screen."
  - **Before the answer.** Where no word is at the caret, or one that begins with a digit, no box opens. Everything else opens it, and an answer of RENAME-003 closes it again with the message. Row 3 says "Searching for
    the places..." until then. Where the language's name differs from the word, as at `[Mark]` (RENAME-027), the field takes the language's name unless something was typed.
  - **While typing.** An Enter that still waits for an answer is dropped by the next key. Only what is surely no name is told without the language: white space or an ASCII sign other than `_` in it, a digit
    first, or more than 512 code units.
  - **Enter** asks at once for what is not known yet. If the rename then stops (RENAME-032), the box stays with the new name.
  - **Row 2** has a warning mark for a name that is taken, and an error mark for one that is not valid.
  - **What gives it up**, besides RENAME-018: the keyboard going to another editor, the document being saved under another name, the solution being loaded again (RENAME-004) and the end of the language host (RENAME-033).
    The first Undo in the editor only gives up the rename, and takes nothing back; its keys do so also in a document that has nothing to take back. When another document changes, or the language services know more, the places are asked for again.
  - **Place.** Where the view scrolls away from the name, the box stays at the edge of the text area that is nearest to it.
  - **Commands.** `edit.set-new-name` with `name` types into the box, or fails and leaves what is there when that has more than 512 code units, `edit.apply-rename` is Enter and `edit.cancel-rename` is Esc. They act on the open rename of the window and fail with "No rename is open." without one. Enter
    in the box renames in spite of a conflict for a person only; an agent's `edit.apply-rename` fails as RENAME-034 says, and needs the same permissions. A box that an agent opens does not take the keyboard,
    and Enter in the text is a line break then, which gives the rename up: nobody confirms an agent's rename without having asked for it. Esc and Undo give it up as they do one's own.
  - **State** `editor.rename`, a long state whose list is `places`: `path`, `oldName`, `newName`, `isSearching`, `isValid`, `isBeingMade`, `referenceCount` and `fileCount` as row 3 has them, `conflictCount` and `hasMoreConflicts` (`null` and false until the conflicts are known), `placeCount` and
    `firstPlace`, and `hasOmittedPlaces` for places and conflicts in files the agent may not read, which no number counts for it. `arePlacesListed` is false until the lines were looked up, which is done before an agent reads. A place in a closed file that has another text by then has no line.
    What is drawn is told by `drawnName`, the text in place of the name, or `null` while the text's own is drawn; `marks`, which is `none`, `start`, `typing` or `invalid`; and `drawnIn`, with `path`, `placeCount` and
    `conflictCount` for each file whose places an editor shows now, without those that the agent may not read.
- **RENAME-036** — **The check boxes in detail** (stage 2; decisions, 2026-12-28).
  - Include overload(s) is shown once the answer says that there are overloads (RENAME-027); with `always` it is on and disabled. Until the answer is there, only the other two are shown.
  - A change of a box asks for the places again at once. Until they are there, row 3 says that places are being searched, what is drawn stays, and an Enter waits for the new answer. The new name, its marks and the keyboard stay.
  - **Commands.** `edit.set-rename-options` has the optional `includeOverloads`, `includeComments` and `includeStrings`, each `true` or `false`, and changes those that are given; without any it fails. `edit.toggle-rename-options` is the arrow. Like
    `edit.set-new-name` they act on the open rename and need no permission. Include overload(s) fails with the reason where its box is not shown or is disabled.
  - **State** `editor.rename` has `includeOverloads`, `includeComments`, `includeStrings`, `overloads` (`none`, `optional` or `always`, `null` while searching) and `areOptionsShown`.
  - Only what a person changes in the box or by a command is kept for the next rename. What an agent changes, and the arguments of `edit.rename`, count for that rename alone. An agent's rename starts with all three off.
- **RENAME-037** — **The type's file in detail** (stage 3; decisions, 2026-12-29).
  - **The new file name** is the new name, without `@`, and the extension of the old one. Only the last extension counts: `Basket.Part.cs` is not the file of `Basket`. The file keeps its folder.
  - **When the box is off and disabled**, besides RENAME-008 and RENAME-021: a file or folder of the new name is there, unless only the letter case changes (FILEOP-076); the name is one that no file may have (FILEOP-075), such as `Con`;
    the file itself is a link (a link to a folder above it is followed, and changes nothing here); a project of the solution names the file in an entry of its own, because Rustide does not change project files yet (FILEOP-091); or the document has never been saved. The disk is asked away from
    the UI thread, with the places and again for each new name. Only what the user sees is off then: when the name is free again, the box is as the user left it.
  - **At Enter** all of this is checked again. What has come in the way since stops the whole rename as RENAME-032 says: "Nothing was renamed: 'Hamper.cs' already exists."
  - **In the change** the file is renamed after the closed files were written and before the first open document changes. If it cannot be renamed, everything written is put back. A new name never replaces a file, also not one that another
    program makes at that moment. An open document goes along as FILEOP-078 says and stays unsaved.
  - **Undo and Redo** (RENAME-022, UNDOREDO-052) rename the file back and again together with the texts, all or nothing. A file that is in the way, or one that is not there any more, stops them, and the status bar names it.
    A document that was saved under another name since is not touched; the action then stops with the reason. The question of UNDOREDO-050 is
    `edit.take-steps-with-rename` then, or `edit.take-steps-in-closed-files-with-rename` when files that are not open are written too; answering it for all files needs the permissions named below under Agents.
  - **Who hears of it**: Git with both names (FILEOP-191), breakpoints and bookmarks, the language services (FILEOP-192) and the watcher, for which it is Rustide's own (FILEOP-193). The Solution Explorer shows the new name, and a selected file stays selected.
  - **Commands.** `renameFile` of `edit.rename`, and of `edit.set-rename-options` (RENAME-036), is `true` or `false`. Without it `edit.rename` renames the file where the box would be on. `true` where the box would be disabled fails with the
    reason, and nothing is renamed. The state `editor.rename` has `renameFile`: `kind`, which is `none`, `same` or `different`, `isOn`, `isEnabled` and `newPath`.
  - **Agents** need Rename and Move Files as soon as the file would be renamed (RENAME-034). Without it the rename is refused as a whole, and the message says that `renameFile` `false` leaves the file's name alone. The new path must lie in the
    agent's folders too. That a file of the new name exists is told only for folders that the agent may read.
  - **Smaller decisions** (2026-12-29):
    - With an empty new name, or one that surely is none, the box is about the name that the file has. While a new name is looked at, the box stays as it was drawn, and an Enter waits for the answer.
    - A project file that is not there names nothing. One that cannot be read counts as naming the file. Of a project that was never evaluated only its own file is looked at, not what it imports.
    - `edit.rename` without `newName` opens the box with it on or off as `renameFile` says; that the file cannot be renamed is not known then, and is no failure. `edit.set-rename-options` with `renameFile` `false` never
      fails for the file, and `true` is taken while the new name is looked at.
    - `renameFile` in the state is `null` in all four parts while the places are searched, and in all but `kind` while the new name is looked at and for an agent that may not use the new path. `newPath` is `null` unless
      `kind` is `same`.
    - Where the new path is a link that leads out of an agent's folders, its rename is refused as one that would change a file there.
    - While the pending changes filter or a search is shown in the Solution Explorer, a renamed file can lose the selection to the node beside it.
- **RENAME-038** — **The preview in detail** (stage 4; decisions, 2026-12-29, except where marked). It is the dialog of QUICKACT-011, which has everything that is not said here: keys, sizes, the code, folding, what an agent reads.
  - **Opening.** Shift+Enter works wherever Enter does, and like it asks at once for what is not known yet. The next key in the field, Esc and Enter give a preview up that is not open yet. With an empty name or the old one there is
    nothing to preview: the box stays, and the status bar says "There is no new name to preview." With a name that is not valid it does nothing but say so, as Enter does. When the changes cannot be shown, no dialog opens, the box stays, and the status bar has the reason.
  - **Tree.** The first row has the old name with the icon of the command, and not the full name with the icon of its kind: the messages of the language host tell neither. Below it are the files, the one with the box first, and one row for each
    line on which something changes, from the top, by the line in the old text. A file that two paths lead to has one row and is changed once.
  - **Check boxes** stand between the arrow and the icon (observed). A row with only some of what is below it ticked has a filled square; a click there ticks all of it. Space does the same for the selected row. A click on a box does not select the row.
  - **The code** shows each file with all of its changes, ticked or not.
  - **The type's file** (RENAME-021) has no row of its own (none is seen in the captures). When it will be renamed, its row says "Basket.cs → Hamper.cs". It is renamed if at least one line in it is ticked, and keeps its name otherwise.
  - **A name that is taken** (RENAME-016) is told below the heading, with a warning mark: "The name is already used here. Apply renames anyway."
  - **Apply** renames what is ticked, in one step that Undo takes back as a whole, and closes the dialog and the box. With nothing ticked nothing is changed, the dialog stays, and the status bar says "Nothing is ticked, so nothing would change."
    When the open rename is not the one any more that the dialog shows, because its text, name or check boxes are others or it was given up, nothing is renamed and the status bar says so. A file that has changed since stops the rename as RENAME-032 says. The dialog
    closes in both cases, since what it shows is not true any more, and the box stays if it is still open.
  - **Cancel and Esc** go back to the box with the typed name and the keyboard in it. The keyboard in the dialog's code does not give the rename up.
  - **Commands.** `edit.preview-rename` is Shift+Enter and acts on the open rename of the window. `edit.tick-previewed-change` ticks the row `row`, or takes its tick away: as `ticked` says, `true` or `false`, and without it as a click does. It fails in a dialog without
    check boxes. Neither needs a permission.
  - **State** `editor.previewed-changes` has for this dialog besides: `isTicked` for each row, `null` where only some of it is ticked; `newPath` for a file that will be renamed; and `warning`, the sentence about a name that is taken, or `null`.
  - **Agents.** The limits are those of QUICKACT-030 and RENAME-034. No dialog opens for an agent when one of the files, or the new path of one, is outside its folders, links resolved, or closed to it; that is decided before a file is read, and no name is told.
    Apply needs the same permissions as `edit.apply-rename`, for what is ticked, and fails at any conflict, whichever lines are ticked.
- **RENAME-024** — **Settings** (decision). Kept between runs: whether the check boxes are folded away, Include comments and
  Include strings, as `rename.show-options` (on), `rename.include-comments` (off) and `rename.include-strings` (off), which are on no page of the options window. OPTCSHARP-004 has two rows about rename: "Rename asynchronously" is left out there, and "Where
  should the rename UI be shown?" has only its value "Show UI Inline", which is what this spec describes, so the row is not
  shown.

### Stages

- **RENAME-025** — **What comes when** (decision, 2026-12-25). What a stage does not have yet is not drawn, and an argument of
  RENAME-023 for it fails and says so (AGENTS.md rule 30).

  | Stage | What |
  |---|---|
  | 1 | F2, the box with the field and rows 2 and 3, the preview at the places in open documents, Enter in all files, one undo step, the messages of RENAME-003, conflicts told in row 2 (RENAME-016), automation |
  | 2 | the arrow button and the check boxes for overloads, comments and strings, with their settings (RENAME-007 to RENAME-009, RENAME-024); the dashed frames of RENAME-016 |
  | 3 | the type's file (RENAME-021) and its part in the undo step |
  | 4 | the dialog Preview Changes (RENAME-020), which [quick-actions.md](quick-actions.md) uses too |

  The messages below have the fields for all stages from the start.

### Messages of the language host

All of this is a decision (2026-12-25; AGENTS.md rules 25, 26, 46 and 48). Places are offsets in UTF-16 code units. Unknown fields are
refused, as in every message, and every request is answered exactly once, a cancelled one too.

- **RENAME-026** — `renamePlacesRequest` asks what a rename at a place would change. It has `requestId`, `path`, `version` and `position`, as
  `symbolLocationRequest` has, and `includeOverloads`, `includeComments` and `includeStrings`. The frontend sends it when the box opens, and again
  when a check box changes or when another open document with places was changed.
- **RENAME-027** — `renamePlacesResponse` has `requestId` and an `outcome`, whose `kind` is one of:
  - `found`, with
    - `name`: the present name without `@`, and `start` and `end`: where it stands at the position asked about;
    - `overloads`: `none`, `optional`, or `always` where the name stands for all of them, as in `nameof(Add)`; the box is then on and disabled;
    - `typeFile`: `null` for anything but a type, otherwise `same` or `different`, comparing its name with that of the file asked about (RENAME-008);
    - `files`: one entry for each file that would change, each file once, with `path`, `version`, `textHash` (RENAME-030) and `places`, in order
      and not overlapping. A place has `start`, `end` and `kind`: `code`, `comment` or `string`. The number of places is the number of row 3;
  - `notRenamable`, with `reason`: `noName`, or `library` with `name` (the two texts of RENAME-003);
  - `tooMany`: more than 100,000 places or 10,000 files. Nothing is shown in part, since a rename in part would break the code. The status bar says
    "Too many places to rename at once.";
  - `cancelled`, also for a version that the host does not have and for a document that is not open;
  - `failed`, with a `message`: a position outside the text or inside a character, or a reason of RENAME-031.

  In detail (decisions, 2026-12-28):
  - `name` of `notRenamable` is always written, and `null` for `noName`. A `library` without a name can be read, and the frontend refuses it.
  - A place is the whole name as it is written, with its `@`; `start` and `end` are always those of one of the places. At `[Mark]` the `name` is that of the class, `MarkAttribute`,
    and the place is what is written there. For a namespace of several parts it is the part alone.
  - Each word in a comment or a string is a place of its own. A name that a documentation comment refers to, as in `<see cref="Basket"/>`, is `code`: it changes in any case.
  - With `always` the places are those of all overloads, whatever `includeOverloads` says. A method without overloads, and anything but a method, has `none`.
  - A type parameter, an alias and a namespace are no types for `typeFile`; at a constructor or finalizer it is told for the type.
  - `var` is a keyword, and so `noName`, as are `value` in a setter, a discard and code that `#if` leaves out.
  - `tooMany` is decided by counting the uses before the language service works out a change. That takes seconds for 100,000 places, where the change takes many minutes.
- **RENAME-028** — `renameRequest` asks for the edits. It has the fields of `renamePlacesRequest` and `newName`, without white space around it and
  without `@`, of at most 512 code units; a longer one is `failed`. It is sent 250 ms after the last key, to know the conflicts, and at Enter unless the answer for just
  this name, these check boxes and these versions is there already. It is never sent for an empty or unchanged name.
- **RENAME-029** — `renameResponse` has `requestId` and an `outcome`, whose `kind` is `tooMany`, `notRenamable`, `cancelled` or `failed` as above, or
  - `invalidName`: the name cannot be one (RENAME-013). This is also the answer for `var`, `dynamic`, `unmanaged` and `notnull`, which the
    language service does not take as names. The frontend checks the form of a name itself with every key, so that the red frames do not wait; the host has the last word;
  - `renamed`, with `files` (`path`, `version`, `textHash` and `edits`, in order and not overlapping; an edit has `start`, `end` and `text`), and
    `conflicts`: at most 1,000 places in the texts *before* the rename, each with `path`, `start` and `end`, and `hasMoreConflicts`. The edits are complete, with `@` before a keyword
    (RENAME-014), names written in full (RENAME-017) and the short form of an attribute's name, so the frontend makes none of its own.

  In detail (decisions, 2026-12-28): there is one edit for each place of RENAME-027, which lies inside it, and beside them only those that write another name in full (RENAME-017). The changes that the language
  service tells may span several places or half a declaration, so the host splits them. An empty new name, and one with white space around it or with `@`, is `invalidName`. The present
  name gives `renamed` without files and conflicts.
- **RENAME-030** — **Which text is meant.** For an open document `version` is the version that the host used and `textHash` is `null`. For any other file `version` is `null`
  and `textHash` is the SHA-256, in lower-case hexadecimal, of the text in UTF-8 without a signature, with its line ends as they are. An entry with both or neither can be read, and the frontend refuses the answer, as for quick actions (QUICKACT-025).

  So that the host knows closed files as they are:
  - `sourceFilesChangedNotification` has `paths`: files that are not open and whose content on disk changed, by Rustide (a rename, a replacement, an undo) or by
    another program (OUTSIDE-001). The host reads those it has again, away from its message loop, and ignores the others. A path of an open document is ignored too: its text comes from the frontend.
  - When a document is closed, the host goes back to the file's text on disk. Until now it kept the last text of the editor, also one that
    was thrown away.
  - A request waits for files that are being read. Should a change have been missed all the same, the hash does not fit, and RENAME-032 stops the rename.
- **RENAME-031** — **How the host does it** with the public interface of Roslyn 5.12:
  - **What may be renamed** it decides itself, because the public call does not tell. It refuses as `noName`: keywords, what has no symbol or an unknown one, elements of tuples,
    operators, indexers, external aliases, and what no source declares though it is no library's. It refuses as `library` a symbol that is not in source, and a member that belongs
    together with one that is not, such as an override of `ToString` (RENAME-002).
  - **The edits** are the difference between the solution and what `Renamer.RenameSymbolAsync` makes of it, taken with `Solution.GetChanges` and `Document.GetTextChangesAsync`.
    The option that renames the file stays off; the frontend does that (RENAME-021).
  - **The places** come from the same call with a name that stands nowhere in the solution, and that ends with `Attribute` if the old one does: what this changes is what a rename changes, comments and strings included.
    So the number in the box and the edits cannot disagree. Test cases compare them.
  - **Conflicts**: the call solves what it can, and returns a solution for the rest without a word about it. The host therefore looks for them itself in the documents that changed
    and those that already had the new name: a renamed place that no longer means the renamed symbol; a use of the new name that meant something else before and now means another thing;
    and an error of the compiler that was not there before. In the last case the place is that of the error, mapped back. This can miss a conflict in a document that has neither name; the compiler then reports it after the rename.
  - **One file in several projects** or for several target frameworks is told once. If its edits differ between them, the answer is `failed` with "This file means different things in two projects."
    An edit that only some of the projects have is no difference where the others leave that code out by `#if`: the file then gets the edits of all of them (decision, 2026-12-28), so a
    project for several target frameworks is renamed everywhere. The answer is `failed` only when code that is active in two of them is changed differently, or in one and not in the other.
  - Files made by source generators are never told: they are made anew from the changed code.
  - The language service does not see a documentation comment directly below a `//` line, so names in it stay as they are (known, 2026-12-28).
  - The search runs in the background, gives way to completion and what else typing needs, and ends at once when it is cancelled.
- **RENAME-032** — **How the frontend changes the files.** One mechanism, shared by rename and quick actions and built from the one that undoes global actions (UNDOREDO-052, UNDOREDO-057), makes a prepared change in
  all files or in none:
  1. For an agent, the folders and permissions are checked first (RENAME-034).
  2. No other change of several files may have one of the files in hand. Away from the UI thread, closed files are read; links are resolved, and a file that is reached by two paths, or that is open under another path, is changed once if the
     edits are the same, and otherwise stops the rename.
  3. The text of each closed file must have the hash, and each open document the version, that the answer names. A closed file must be writable and at most 64 MB large, before and after.
  4. The closed files are written, with their encoding and signature. If one cannot be, those already written are put back.
  5. In one turn of the UI thread the open documents are checked again and changed, unsaved, each in one step. If one was edited meanwhile, no document is changed and the closed files are put back.
  6. The change is recorded once as a global action, and the host is told of the written files (RENAME-030).

  A rename that stops changes nothing, the box stays open with the new name, and the status bar names the file and the reason: "Nothing was renamed: 'Basket.cs' has changed since it was searched.", "... is
  write-protected.", "... cannot be written.". The places are then asked for again. If a file cannot be put back, the message names it too. An open document that is write-protected is changed like any other, since saving it asks (OUTSIDE-043).
  In detail (decisions, 2026-12-28):
  - Everything that can be known before is checked before the first file is written, in the open documents too: also that the file's encoding has every character of the new text, that the file is read as
    that text afterwards, since it could not be put back otherwise, and that nothing keeps it from being opened for writing.
  - Several files are written at the same time, on at most eight threads and at most half of the processors. Each is replaced as a whole and only while it holds the text that was read, so a file that another
    program writes meanwhile keeps that program's text.
  - Until it ends, an editor that opens one of the closed files waits, and Rustide does not end. A document that is closed meanwhile stops it, as one that is edited does.
  - If Rustide is killed or the power fails in the middle, some files can have the change and others not. Each has its earlier text or the new one, never a part of it.
  - A closed file whose text would stay the same is not written.
  - A message names at most ten files that could not be put back, and says how many more there are.
- **RENAME-033** — **What the frontend refuses.** An answer is used as a whole or not at all. It is refused, with the reason in the log, if a path is not absolute or
  comes twice, an entry has a version that was not sent, or a place or edit is outside its text, inside a character, out of order or overlapping another; for closed files the last is
  checked when they are read. So is one with more than the limits of RENAME-027, or whose file asked about does not have the name's own place. The status bar then says "The rename could not be worked out."
  - An answer that nobody waits for is ignored. There is at most one `renamePlacesRequest` and one `renameRequest` under way in the window; a new one cancels the one before it.
  - When the host stops, the rename is given up and the status bar says so. No file was touched, since files change only after the whole answer is there.
- **RENAME-034** — **Agents** (decision, 2026-12-25). `edit.rename` with a `newName`
  - needs the permission **Change Closed Files** if a file that is not open would be written, as replacing in files does (FINDFILES-063), and **Rename and Move Files** if the type's file would be renamed
    (FILEOP-211). Renaming in open documents alone needs none, since undo takes it back;
  - is refused as a whole, before anything changes, without a permission it needs or when a file lies outside the agent's folders, links resolved first, or is closed to agents (FINDFILES-064). The answer
    says how many files that are, but names none outside the folders;
  - fails for `invalidName` and for any conflict, naming up to 10 places inside the folders. The first two points come first, so that a conflict tells nothing about other files.

  The state of an open rename leaves out the places in files the agent may not read, and says that it does.

  Taking such a rename back needs the same permissions if it writes or renames a closed file (FINDFILES-059).

  In detail (decisions, 2026-12-28), following QUICKACT-030 and MCPOPTIONS-041:
  - What counts is what holds when the answer is there and the files are about to be changed, not when the agent asked: its folders, where links lead, its permissions, and which files are open.
  - When MCP is switched off, the permission is taken away or the agent's connection ends before Rustide begins to write, the rename is given up and nothing changes. This is looked at once more after the closed files
    have been read, and what is taken away after that still counts for the permission and for MCP until the first file begins to be written, even when the writing has to wait for its turn. From then on the
    rename goes on to its end or puts back what it wrote: either every file has the change or none has.
  - What went wrong with a rename can name a file that the agent may not use, also when a person had started it. An agent then reads, everywhere, a sentence without its name, judged when it reads, and the same one whether the file is
    there or not. A conflict in such a file is one "at other places".
  - Redo needs what undo needs. Both are refused when a file of the rename lies outside the agent's folders, whoever renamed.

## Measurements

By pixel runs in captures at 100% display scale, editor zoom 90% (rows of text 15 px tall).

| Item | Value |
|---|---|
| Box for a local variable, with check boxes | 200 × 111 px (x 239 to 438, y 843 to 953) |
| Border, fill | 1 px, #393939 above and below, #2E2E2E at the sides; #1F1F1F |
| Text field | 168 × 18 px, 6 px from the box's left edge and from its upper edge; border 1 px #7D7D7D |
| Selected text in the field | #337AB3 at the edge row, white text on the system's blue |
| Arrow button | its middle 10 px right of the field's right edge and 15 px left of the box's |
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
3. What is seen when a method is renamed that is used in several files, some of them not open?
   **Observed 2026-12-27:** as RENAME-020 and the requirements of the box say. Ctrl+R, Ctrl+R opens the box described there;
   it said "Rename will update 7 references in 4 files." where the hint above the method counted 6 references, because
   the declaration counts here (2026-12-27-09-30-56.png). While typing, the name at the declaration follows, and the
   open document and the comparison that shows it count as changed (2026-12-27-09-30-58.png). Shift+Enter lists the
   files that are not open too, each place with a check box (2026-12-27-09-31-17.png). Cancel and then Esc in the box
   brought the old name back and left no file changed. Enter was not pressed. The captures are kept in
   `plan/inspiration/observer-2026-12-27/`.
