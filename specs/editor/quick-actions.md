# Quick actions

Observed in: Visual Studio 2022 (version not recorded), Windows 10, dark theme, 100% scale, editor zoom 90%
Observer: agent session, 2026-12-25; open questions also 2026-12-27 and 2026-12-28
Sources: a sample solution of our own with two projects; public documentation
(https://learn.microsoft.com/en-us/visualstudio/ide/quick-actions); for the messages, the public interface and the MIT-licensed
source of Roslyn 5.12.0 (https://github.com/dotnet/roslyn). The captures named are kept in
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

  In detail (measured in 2026-12-25-02-58-02.png; decisions of 2026-12-28 where marked):
  - *Place*: the box stays where SYMINFO-020 puts it, and the glyph stands 8 px left of it with the same upper edge. Where the box is above its line, the glyph has the
    same lower edge (decision). At the edges of the window the box leaves room for the glyph, also before that is there, so that nothing moves when it comes (decision). It is
    as large as at a zoom of 100%, as its box is (decision). The link is 10 px below the last message.
  - *When*: the actions are asked for as soon as the box is open with an error, a warning or a suggestion in it, so only for a pointer that has rested, and the request is cancelled when the box goes (decision). The
    box does not wait for the answer. Glyph and link come when the answer has a fix for something that is marked at the pointer; which glyph it is follows from QUICKACT-001. With
    refactorings only, or with fixes for another part of the line, there is neither (decision).
  - *Opening*: a click on the glyph or on the link runs `edit.quick-actions`, which opens the menu for that place as long as the box is open, also when the answer is still on its way. When it is
    known that there is no fix, the command is about the caret (decision). The box closes when the menu opens; the glyph stays until the menu has closed, without its tooltip, which would cover the first row (decision). The view does not scroll to the caret.
  - *An answer without a fix for the pointer* (decision, 2026-12-28): when the menu was asked for before the answer was there and that has no fix for what is marked at the pointer, the menu opens for the caret as if the pointer were not there;
    "No quick actions here" is said only when the caret has none either. The box stays open until a menu opens. That there is no fix is known only for that answer: it is asked again when the language
    services know more, and after a request that failed or was cancelled. A fix counts when the pointer is in the marked part that it is for, not when that part only touches or lies inside another one.
  - *The caret* stays where it is, and so does the glyph in its margin. The actions at the caret are asked for again when the box, or the menu of the pointer, has gone, since the
    language host only knows its last list (QUICKACT-024) (decision). A command that waits for an answer, an open menu and an action that is being applied are not disturbed by a pointer that rests
    somewhere (decision).
  - The box that `edit.quick-info` opens has neither glyph nor link: its place is the caret, which has the glyph in the margin (decision).
  - *State*: `quickActionsAtPointer` of a document has the form of `quickActions` (QUICKACT-018), and the `position` that it is for, in bytes. It is `null` while there is no glyph at the pointer. `quickActions` stays that of the
    caret, so that a pointer that rests somewhere takes nothing away from an agent. The numbers of a list at the pointer can be used until the text changes, also when the box has gone (decision).

### The menu

- **QUICKACT-006** — **Opening** (observed). `edit.quick-actions` opens the menu at the caret: Ctrl+., Alt+Enter, the first
  row of the context menu (EDCTX-001), or the glyph. It appears below the glyph; when the box of QUICKACT-005 is open, below
  the glyph at the pointer, for that place. When there is nothing to offer nothing opens (observed); Rustide then says "No quick
  actions here" in the status bar (decision, AGENTS.md rule 30). While the answer is on its way the editor stays
  usable, and moving the caret or Esc gives the request up (decision). When the keyboard has gone to another place than it had when the
  menu was asked for, such as another box or tab, the answer opens nothing and leaves the keyboard where it is (decision, 2026-12-28).
- **QUICKACT-007** — **Rows** (observed). One row for each action, in groups with thin lines between them. A group holds actions of
  one kind, such as "Generate Equals(object)" and "Generate Equals and GetHashCode". Order: fixes for errors and warnings,
  refactorings, fixes for suggestions, "Suppress or configure issues". A row whose action has variants has an arrow and opens
  a submenu ("Introduce constant": for this place, for all occurrences, as a local constant, ...).
  - The refactorings of one place come as in the captures: "Use implicit type", "Move declaration near reference", "Inline temporary variable"
    (observed 2026-12-25). Of several namespaces with the type, that of `System` comes first, then the others by the alphabet; behind them, with more
    than one, "Fully qualify" with a submenu in the same order (observed 2026-12-28).
  - A fix stands once in the menu when it is offered for several errors of one kind at one place, such as "Implement interface" for each missing member. For another
    interface on the same line it has its own row (decision, 2026-12-28).
  - Other refactorings come as Roslyn's providers ask for, except where a menu was seen in another order: "Introduce parameter" before "Use implicit type"
    (2026-12-25-02-59-21.png). "Use explicit type" has the place of "Use implicit type" (inferred).
- **QUICKACT-008** — **What is offered where** (observed). Fixes are offered for what is marked anywhere on the caret's line,
  refactorings for the code directly at the caret: at the start of a field's line there were fewer rows than on its name.
  With a selection the refactorings are those for the selected code (inferred).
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

  In detail (observed 2026-12-28, question 5; decisions where marked):
  - Its left edge is the menu's right one, and its upper edge that of the menu's first row, whichever row is selected. Near the lower edge of the window it
    moves up as far as it has to.
  - It is as wide as its longest line needs, at least 410 px at 100%, and as high as the change needs. Where the window ends, the code gets
    scroll bars, while the heading and the links stay in view. Unlike the product it does not go over the title bar (decision).
  - Its changes are asked for when a row has been selected for 200 ms, so that going through the rows asks for nothing (decision). When another row is
    selected the old one goes at once. Until the answer is there the menu stands alone; nothing blinks and nothing waits.
  - A row with a submenu has none. A row whose action turns out to change nothing or not to be possible (QUICKACT-025) has none either, and is disabled
    (QUICKACT-027).
  - A change of several files shows each file's name above its lines, the active file first (decision). At most 2,000 lines are shown, then a line
    says how many are left out (decision). A line is cut after 1,000 columns (decision).
  - The indentation that all shown lines of a file have in common is left out (observed), and the code has the zoom of the editor (observed).
  - The id is a link when the diagnostic has an address of help, and a plain text otherwise (decision). Only a whole address that begins with
    `https://` or `http://`, names a computer and has no space, quotation mark or control character counts as one (decision, 2026-12-28). The link runs `edit.open-quick-action-help`, which
    opens the page in the browser and leaves the menu open. It starts a program, so an agent needs the permission **Run Programs** (decision).
  - The button that unfolds a long message is called "Show more", and "Show less" afterwards (decision).
  - What the preview got is used when the row is chosen, so nothing is worked out twice (QUICKACT-026).
- **QUICKACT-011** — **Preview Changes** (observed) opens a dialog named so: the action's name, a tree of the files and changes, a
  view "Preview Code Changes:" with the file as it would be, and the buttons Apply (default) and Cancel. Selecting a change
  shows its place. The product draws it white; Rustide draws it in the theme (decision).

  In detail (observed 2026-12-28, question 6; decisions of 2026-12-28 where marked):
  - *Opening*: the link "Preview changes" stands at the bottom of the preview box and stays in view when the code scrolls. Right goes from the row to the first link of
    the box, which is the one to the help when there is one, and from there to the next; Left goes the same way back and then to the row (decision for the order). The link
    that the keys are at is underlined, and Enter or a click opens the dialog. The menu closes. The dialog can also be opened for an action whose preview is not there: its changes are asked for first, and Esc gives that up
    (decision). When they turn out to be nothing or not possible, or the text has changed by then, no dialog opens and the status bar says why (decision).
  - *Tree*: "Changes", below it a row for each file, the active one first, and below that a row for each changed place with its first line of text without its
    indentation, cut after 1,000 characters, or "(empty lines)" when it has no text (decision for both). Lines that follow each other and are changed are one place. When a file changes only in how its lines end,
    those lines are the changed ones (decision, 2026-12-28). All is unfolded and the first row is selected; a row can be folded (decision). There are no
    check boxes here; the dialog of rename has them (RENAME-038). A long row is not cut, and the tree scrolls to the side.
  - *Code*: the whole file as it would be, in an editor that cannot be changed. Every changed place is on dark blue in a thin gray frame, line by line, from the first
    character that is no space to the end of the line; an empty line has no mark. A place where text only goes away has the first line of that as its row, and no
    mark in the code (decision).
  - *Going to a place*: the caret of the code goes to the start of the selected place, which scrolls to the middle when it is out of view and stays otherwise. "Changes"
    shows the first place of the first file, and the row of a file its first place (decision). Long lines are not wrapped, since the editor cannot do that yet; the code
    scrolls to the side (decision).
  - *Keys*: the focus begins in the tree. Tab goes to the code, Apply, Cancel and back to the tree, Shift+Tab the other way. Enter applies from the tree and from the code (decision
    for the code), Esc cancels and goes back to the text, not to the menu.
  - *Window*: 544 x 404 px at first, resizable. Space that is added goes to the code (decision). It has no help button, since there is no help to open (decision).
  - *Apply* does what choosing the action does (QUICKACT-012) and closes the dialog. When a file has changed while the dialog was open, nothing is changed and the status bar says
    why, as for any other action whose text has moved on (decision). The dialog closes then too, since what it shows is not true any more.
  - *Commands* (decision): `edit.preview-quick-action-changes` opens it, with the numbers that `edit.apply-quick-action` takes; `edit.select-previewed-change` selects the row with
    the number `row`; `edit.toggle-previewed-change` folds or unfolds it; `edit.apply-previewed-changes` and `edit.cancel-previewed-changes` are the buttons. None needs a
    permission (QUICKACT-018). One dialog is open at a time.
  - *State* (decision): `editor.previewed-changes` has the `title`, the `heading`, the `rows` of the tree with their number, depth, kind, text, whether they are folded and, for a place, its
    first and last line; the selected `row`; and `code` with the `path` and the `text` of the file that is shown and the `line` of its caret. It is `null` while no dialog is
    open. When one of the files is closed to the agent that reads it, it has only the `title` and `isClosedToYou`, and that agent cannot select a row or apply (QUICKACT-030). It can cancel.
  - *Outlining* works in the code of the dialog as in an editor: a region can be collapsed there, and selecting a place in it opens it (decision, 2026-12-28).
  - *An agent and a closed file* (decision, 2026-12-28): when one of the files that would change is closed to the agent that asks for the dialog, no dialog opens. That is decided from the paths, links resolved, before any of the files is
    read, so the refusal is the same whether the file is there or not: "The action changes a file that you may not use.", without its name. What the agent reads is then `null`, as without a dialog. A dialog that was opened by a
    person, or before the limits of the agent changed, is closed to it as *State* says.
  - *When it cannot be shown* (decision, 2026-12-28): a person is told the name and the reason. An agent that reads that later, and may not use the file, reads a sentence without the name, the same whatever the reason.
  - *Another one* (decision, 2026-12-28): while the dialog is open, opening it for another action is refused with a reason, for a person and an agent, as FILEOP-032 has it. One whose
    changes were still asked for by then does not open either. So the dialog on the screen never changes under whoever is about to press Enter.
  - *Whose limits count* (decision, 2026-12-28): those of whoever reads, selects or applies, at that moment, never of whoever opened the dialog. A person can apply what an agent
    has opened. A dialog that an agent has asked for does not open any more when MCP is switched off or the connection of the agent ends before its changes are there; one that is open
    stays, since it belongs to the screen. Links are resolved anew at Apply; what the dialog shows is judged by where its text was read from. What a closed dialog refuses is told in the same words whichever row is named, so that an agent does not learn how many there are.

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

  When several namespaces have the missing type there is one `using` row for each (inferred).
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
  one as a list of changes by file; and applies it by `edit.apply-quick-action`, which takes the numbers of the list and of the action from the state (decision), with the same outcomes and undo. No
  permission is needed, since undo takes it back and nothing is saved; QUICKACT-030 has the exceptions. While a preview is on the screen, `preview` in the
  state of the document has the `action`, its `files` with `path` and `lines` (`change`: `same`, `removed`, `added` or `gap`, and `text`), and
  `omittedLineCount` (decision). `edit.select-quick-action` (stage 2) takes the same numbers and selects that row of the open menu, a submenu's row
  too, which shows its preview; it needs no permission (decision, 2026-12-28).
- **QUICKACT-019** — **Settings** (decision). "Show preview for rename tracking" (OPTCSHARP-004, on as seen) shows the preview of
  QUICKACT-015's row; its stage is with this feature. No other setting of `specs/options/` belongs to the glyph or the menu.
- **QUICKACT-020** — **Files without a language service** have no glyph, and the command is disabled (decision).

### Stages

- **QUICKACT-021** — **What comes when** (decision, 2026-12-25). What a stage does not have yet is not drawn and not listed for agents (AGENTS.md rule 30).

  | Stage | What |
  |---|---|
  | 1 | the glyph and the menu with submenus; fixes for errors and warnings of the compiler, "Remove unnecessary usings", and refactorings without a dialog, all as far as they only change the text of C# files (QUICKACT-027); applying in one undo step; automation |
  | 2 | the preview beside the row (QUICKACT-010) and the dialog (QUICKACT-011), which rename uses too (RENAME-025); glyph and link at the pointer (QUICKACT-005); the box for a new name after an action that makes one, such as Extract Method |
  | 3 | fixes for suggestions of analyzers, such as "Add readonly modifier", with the stage of [diagnostics.md](diagnostics.md) that runs analyzers; Fix all (QUICKACT-013) |
  | 4 | a name typed over (QUICKACT-015), after stage 1 of [rename.md](rename.md) |
  | 5 | actions that make, move or rename files: a generated type in a file of its own, moving a type to its file |

  From the table of QUICKACT-014, stage 1 has every row but the last two, and "Generate type" without its variant for a new file. An agent that asks for a preview gets the list of changes from stage 1 on.

### Messages of the language host

All of this is a decision (2026-12-25; AGENTS.md rules 25, 26, 46 and 48). Places are offsets in UTF-16 code units. Unknown fields are refused, and every
request is answered exactly once, a cancelled one too.

- **QUICKACT-022** — `quickActionsRequest` asks what is offered. It has `requestId`, `path`, `version`, and `start` and `end`: the selection, or twice the place of the caret or the
  pointer. The host finds the line for the fixes itself: that of `end` (QUICKACT-008).
- **QUICKACT-023** — `quickActionsResponse` has `requestId` and an `outcome`, whose `kind` is `cancelled`, also for a version that the host does not have and for a document that is not open;
  `failed` with a `message`, for a place outside the text, inside a character or with its end before its start; or `listed`, with
  - `list`: a number that the host has not used before since it started;
  - `actions`, in the order of the menu (QUICKACT-007), none when nothing is offered. An action has `action`, its number in the list; `title`, as Roslyn gives it; `group`, a number that is the same for neighbors without a line between them; `kind`: `error`,
    `warning`, `suggestion` or `refactoring`; `diagnostic`, with `id`, `message`, `start` and `end`, or `null` for a refactoring; `fixAllScopes`, any of `document`, `project`, `solution`,
    `containingMember` and `containingType`; and `children`, actions of the same form. One with children only opens its submenu and cannot be applied.

  A list has at most 200 actions, children counted, in three levels; a title at most 1,000 and a message 10,000 code units. The host leaves out or cuts what is beyond, and logs it. The glyph
  follows from the kinds (QUICKACT-001), so nothing else is asked for it.
- **QUICKACT-024** — **A list lives** in the host until the next `quickActionsRequest` for the same document, or until that document changes or closes. So it is not kept
  for longer than the menu can use it.
- **QUICKACT-025** — `quickActionChangesRequest` asks what an action changes, for the preview and for applying. It has `requestId`, `path`, `version`, `list`, `action` and `fixAll`: `null` or one of the action's scopes.
  `quickActionChangesResponse` has `requestId` and an `outcome`, whose `kind` is one of:
  - `changes`, with `files` (`path`, `version`, `textHash` and `edits`, as RENAME-029 and RENAME-030 have them), `warnings`: at most 20 sentences that Roslyn attaches to the change, such as that it
    may change what the code means, and `newName`: `null`, or `path` and `position`, in the text after the change, of a name for which the box of rename opens;
  - `nothing`: the code stays as it is;
  - `notPossible`, with `reason`: `files` (it would make, remove or rename files), `project` (it would change a project, its references or a file that is not C#), `other` (it does something besides changing the solution) or
    `tooMany` (more than 100,000 edits or 10,000 files);
  - `expired`: the list or the action is not known, or the solution has changed since the list was made. The frontend then asks for the list again and takes the action with the same title, kind and diagnostic id, once; if there is none, or more than one, the
    status bar says "This action does not fit the code any more." (QUICKACT-012);
  - `cancelled` or `failed`, as above.

  In detail (decisions, 2026-12-27): an action with children, and a scope in `fixAll` that the action does not offer, are answered with `failed`; a list used with the path of another
  document with `expired`. A file in `files` that has both `version` and `textHash`, or neither, or a hash of another form, can be read, and the frontend refuses the answer (QUICKACT-028).
  `group` and the number of an action have 32 bits, that of a list 64. Rename has no messages yet; its `files` will be of the same type.
- **QUICKACT-026** — **Cancelling and order.** At most one `quickActionsRequest` and one `quickActionChangesRequest` are under way in the window; a new one cancels the one before it. Moving the caret,
  changing the text and Esc cancel both. The host is told at once, also when the request of the glyph is the one that is waited for; after Esc the glyph is asked for again only when the caret moves, the
  text changes or the language services know more (decision, 2026-12-28). Enter on a row uses the answer of its preview if it is there. The host works on them in the background and gives way to
  completion, classification and diagnostics. When the host stops, glyph and menu go.
- **QUICKACT-027** — **How the host does it**, with the public interface of Roslyn 5.12 and nothing of an IDE above it:
  - Roslyn's fixes and refactorings are not public classes, but they are exported as the public `CodeFixProvider` and `CodeRefactoringProvider`. The host builds one container of
    `System.Composition` from `MefHostServices.DefaultAssemblies`, gives it to its workspaces through `MefHostServices.Create`, and takes the providers for C# source files from it with the
    public data of their export attributes. No reflection into Roslyn is needed.
  - It gives a fix provider the diagnostics of the line whose ids it names in `FixableDiagnosticIds`, through `CodeFixContext`, and a refactoring provider the selection, through `CodeRefactoringContext`. The compiler's own
    diagnostics are enough for stage 1. For unneeded using directives the compiler reports CS8019; the host tells the provider that removes them of a diagnostic with the id which that provider names. An error, a warning or anything weaker gives the `kind`; CS8019
    counts as a suggestion.
  - The changes come from `CodeAction.GetOperationsAsync`, which also simplifies and formats. Only one `ApplyChangesOperation` is taken, compared with the solution before by `Solution.GetChanges`. `OpenDocumentOperation` is
    ignored; any other operation makes the action `notPossible`.
  - **Left out of the list**: every `CodeActionWithOptions`, since it needs a dialog (Extract Interface, Change Signature, Pull Members Up and others); whatever suppresses or configures; and the actions of the providers known to make, move or rename files, unless their changes, worked out before they are listed, only
    touch texts. The host has the names of those providers, as exported, in one place. A `notPossible` that is met all the same is a gap to close there; the row then says so and stays disabled in this menu.
  - Installing packages and adding references are not offered: they need services that the public packages do not have.
  - A provider that throws is left out for this request, with a line in the log; the others go on.
  - A file in several projects is handled as in RENAME-031.
- **QUICKACT-028** — **Applying** uses the mechanism of RENAME-032, with one difference: a file that is not open is first read and opened in the background, compared with its `textHash`, and then changed as an open document, unsaved (QUICKACT-012). So
  nothing is written on disk. When it does not go through, no document is changed, those opened for it are closed again, and the status bar names the file and the reason.
  - An action that would open more than 100 files is not applied: "This would open 140 files. Choose a smaller scope." (decision; open question 3).
  - The step is called after the action's title.
  - The caret stays at its place in the code (QUICKACT-012). With `newName` the box of rename opens there afterwards; its rename is a step of its own.
    In detail (decisions, 2026-12-29):
    - The caret goes to the start of the name, and the box opens as with F2 (RENAME-004), also after Apply in the dialog Preview Changes. Esc keeps the name that the action has made.
    - The host takes the place from the public annotation of Roslyn that marks the name to rename (`RenameAnnotation`). Of several marked places it tells one in the file that the action was asked for, if there is one there, and the first in the text otherwise.
      Where Roslyn marks none, `newName` is `null` and no box opens.
    - It opens only for a person, in the document in which the action was chosen, and only while that has the text that the action made. An agent that applies an action gets no box, since nobody
      asked for one; it can use `edit.rename`. When the name is in another file, no box opens and no document is brought to the front.
    - A box that cannot open, for example because the solution is being loaded, is no failure of the action.
    - An answer whose `newName` has a path that is none of its `files`, or a place outside the new text of the document asked about, is refused as a whole.
  - The frontend refuses an answer as RENAME-033 says. An unknown `kind`, scope or `reason` cannot be read at all, as in the other messages, and counts as an error of the host. In a list it refuses a number that comes twice, a place outside the text and what is beyond the limits; there is then no glyph, and the log has the reason.
- **QUICKACT-029** — **A name typed over** (stage 4). The frontend remembers the old name when a name in a declaration is changed by typing. `renameTypedRequest` has `requestId`, `path`, `version`, `start` and `end` of the
  name as it stands now, and `oldName`. The host puts the old name back in a copy of the solution and renames there. `renameTypedResponse` has the outcomes of RENAME-029, with all edits in the offsets of the version that was sent and
  none for the typed name itself. It is asked for with the other actions of the place, and the row is shown for `renamed` with at least one edit.
- **QUICKACT-030** — **Agents** (decision, 2026-12-25). `edit.apply-quick-action` needs no permission (QUICKACT-018), since every change is unsaved in an open document. It is refused as a whole, before a file is opened or changed, when one lies outside the agent's
  folders, links resolved first, or is closed to agents (FINDFILES-064); so is the preview, which would show its text. The answer names no such file. When MCP is switched off, or the
  agent's connection ends, before the change is made, the action is given up and nothing changes: it has not started to change anything, so nothing is left halfway (MCPOPTIONS-041; decision, 2026-12-28). This is looked at
  a last time right before the first document changes, after all files have been read and opened; those opened for the action are closed again. An action of stage 5 needs **Rename and Move Files** when it moves or renames a file; making a new one is
  harmless (FILEOP-211). What went wrong with an action can name a closed file, in words of ours or of the language service: an agent then reads,
  everywhere, a sentence without its name, judged when it reads, as FILECMD-053 has it, and also when a person had started the action (decision, 2026-12-28). A name typed over writes closed files as a rename does and needs what RENAME-034 says.

## Measurements

At 100% scale and the dark theme. A color stands for a theme token (AGENTS.md rule 23).

| What | Value |
|---|---|
| Glyph | 13 x 14 px, its left edge 90 px from the left of the window, 27 px left of the outlining glyph's middle |
| Glyph with the pointer on it or the menu open | box of 31 x 20 px with the arrow, ground `#2e2e2e`, frame 1 px `#3d3d3d` |
| Glyph at the pointer | framed as above; 8 px between it and the box with the message, whose upper edge it shares; the link 25 px below the line of the message |
| Bulb | outline and filament yellow, brightest pixel `#c3af7e`; foot gray; error mark `#cd4c55` with a dark cross |
| Screwdriver | handle blue, brightest pixel `#4988b8`; blade gray |
| Menu | ground `#2e2e2e`, frame 1 px `#3d3d3d`, text in the menus' color, a light gray; rows about 22 px high, 19 to 20 px inside a group |
| Selected row | `#3d3d3d`; its framed arrow 20 px square, frame 1 px `#6456bf` |
| Preview box | ground `#2e2e2e` with the code on `#1f1f1f`; 370 px wide here, wider for long lines; stands against the menu's right edge, 1 px lower |
| Link | `#83beeb` |
| Whole line removed or added | `#3c0000`, `#265e4d` |
| Line changed in part, removed or added | `#2d0000`, `#15352c`; its changed words `#3c0000` framed `#ff6666`, and `#265e4d` framed `#76923c` |
| Preview Changes dialog | 544 x 404 px at first, can be resized; tree 523 x 105 px, code 523 x 170 px, both 10 px from the edges; buttons 86 x 24 px, 7 px apart |
| Changed place in its code | dark blue ground `#1a1a3a`, frame 1 px `#646464` |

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
- The right side of a comparison is the document itself (COMPARE-049): actions are offered and applied there as in its tab. The first change gives a document without a
  tab its own tab behind the comparison, and the keyboard stays in the comparison (decision, 2026-12-28).
- A menu taller than the room below opens upward, and scrolls when neither side is enough (inferred).
- What the language services know can change while the menu is open, as when a solution has loaded. The menu stays with the actions that it has, and they are asked
  for again when it has closed (decision).
- An action that would change nothing any more is not offered (inferred).

## Out of scope

- "Suppress or configure issues": a submenu that puts `#pragma warning disable` around the code or sets a severity in
  `.editorconfig`. A round of its own.
- Actions that need a dialog, such as Extract base class; Remove and Sort Usings as a command ([sort-usings.md](sort-usings.md)); code cleanup.
- Everything of an assistant service.

## Open questions

1. How do several namespaces with the same type name show? Not observed. Default: a row for each, sorted, those of the solution's
   own projects first.
   **Observed 2026-12-28:** a row for each, as the default says, but in another order: the namespace of `System` first, then the
   solution's own by the alphabet: `using System.IO.Compression;`, `using Pebble.Shore.Dry;`, `using Pebble.Shore.Wet;`
   (2026-12-28-00-35-31.png). Only these three were tried; a package's namespace was not among them. Differs from the default (own projects first).
   After them, in the same group, one row "Fully qualify 'ZipFile'" with a submenu of the three types in the same order, written as short as the place
   allows: `System.IO.Compression.ZipFile`, `Dry.ZipFile`, `Wet.ZipFile` (2026-12-28-00-42-55.png). With one candidate it is a row of its own
   (QUICKACT-014).
2. Why did the glyph not come after some mouse clicks in the product? Default: QUICKACT-003, always.
   **Observed 2026-12-28:** apparently because the pointer was on marked code (inferred from the tries). On text without a mark the glyph came after every click (7 of 7 where there was
   something to offer), 0.7 to 1.0 s after it, as after a key (0.9 to 1.0 s, three times each, upper limits). After a click on a word with an error the
   glyph of the box at the pointer (QUICKACT-005) came instead, and the one in the margin was missing in 6 of 8 tries; it did not come later either when the
   pointer was moved away at once, in 5.5 s of waiting (2026-12-28-00-41-50.png, 2026-12-28-00-41-53.png). On `return` in `return text;` there was no glyph
   and no menu: nothing to offer. The default, always, stays possible; the product looks like it has one glyph at a time.
3. What should a Fix all do that changes hundreds of files that are not open? QUICKACT-012 opens each one, unsaved. Default: refuse above 100
   (QUICKACT-028). The alternative is to write them on disk at once, as rename and Replace in Files do, with the permission Change Closed Files for agents.
4. What do the menu and its preview show for a suggestion beside a refactoring without a diagnostic?
   **Observed 2026-12-27:** Ctrl+. on an `if` with a return in it gave two rows, "Convert to conditional expression" and
   "Invert if", the first one selected and its preview open at once. The preview of the first has a heading with an
   icon, the id IDE0046 as a link and the message, then the changed lines, "Preview changes" and "Fix all occurrences
   in:" with Document, Project, Solution, Containing Member and Containing Type (2026-12-27-09-31-42.png). That of the
   second has neither heading nor "Fix all" (2026-12-27-09-31-45.png). Near the lower edge of the window the preview
   stood higher than its row, to stay inside. No difference from the requirements was seen. The captures are kept in
   `plan/inspiration/observer-2026-12-27/`.
5. Where is the preview, how big is it, when does it come, and what does it show for a long change?
   **Observed 2026-12-28**, zoom 100%:
   - *Place*: it begins at the menu's right edge, sharing the 1 px frame, and its upper edge is that of the menu's **first row**, also when the second row is
     selected (2026-12-28-00-35-32.png). For a submenu it stands beside the submenu in the same way (2026-12-28-00-42-55.png).
   - *Size*: as wide as the longest line needs, at least about 410 px here with a heading (412 x 143 px for one added using directive with an empty line).
     A line of 170 characters made it 1370 px wide, over the Solution Explorer, without wrapping (2026-12-28-00-39-10.png). As high as the
     change needs, up to about the height of the window, which was maximized.
   - *Long change* ("Implement interface" with 13 members): the box reached from the top of the window down to the status bar at least, over title bar and toolbar, with a vertical
     scroll bar for the code; the heading above and "Preview changes" below stay in view (2026-12-28-00-35-40.png). Added lines are all shown, not shortened.
   - *When*: the menu was there 0.2 s after Ctrl+., the preview 0.85 to 1.25 s after it (six times). When another row is selected, the old
     preview goes at once and the new one comes 1.0 to 1.7 s later (three times); between them the menu stands alone.
   - *Rows with a submenu* had none 0.6 s after they were selected; no longer wait was tried (2026-12-28-00-42-51.png).
   - *Colors*: frame `#424242`, ground `#2e2e2e`, code on `#1e1e1e`, whole added lines `#265e4d`, a changed line `#15352c` with its changed parts on `#265e4d` framed
     `#76923c`, the removed parts on `#3c0000` framed `#ff6666` with a 2 px frame. Below the heading a light line of 1 px, `#a0a0a0`. As the table of
     measurements has them, except for the frame (`#3d3d3d` there).
   - A refactoring has no heading: the box begins with the code (2026-12-28-00-37-49.png). As QUICKACT-010 has it.
6. What is in the dialog behind "Preview changes", and which keys work?
   **Observed 2026-12-28:**
   - *Opening*: Right on the row, which underlines the link, and Enter. The menu closes; Esc goes back to the code, not to the menu.
   - *Layout* at first 544 x 404 px (outer frame less shadow), resizable by a grip at the lower right: title bar 30 px with "Preview Changes", a help button `?` and
     a cross; the action's name; the tree, 523 x 105 px; "Preview Code Changes:"; the code, 523 x 170 px, with line numbers, outlining, both scroll bars and the place of the
     caret at its lower right; Apply (default) and Cancel at the lower right, 86 x 24 px each, 7 px apart (2026-12-28-00-37-05.png).
   - *Tree*: "Changes", below it a row for each file with its icon, below that a row for each changed place with its first line of text. All unfolded, the first row selected.
     **No check boxes**: they are only in the dialogs of rename (2026-12-28-00-38-49.png) and Fix all. As QUICKACT-011 and QUICKACT-013 have it. A long
     row is not cut; the tree gets a horizontal scroll bar.
   - *Code*: the file as it would be, long lines wrapped, with every changed place on dark blue with a thin gray frame. Selecting a place in the tree scrolls the code to it, with
     some lines above it (2026-12-28-00-37-24.png).
   - *Keys*: the focus begins in the tree, where the arrow keys move; Tab goes to the code, Apply, Cancel and back to the tree; Enter in the tree applies; Esc cancels.
   - After Apply the caret stood at its place in the code.
7. What happens after "Extract method"?
   **Observed 2026-12-28:** three lines were selected; the menu had "Extract method" and "Extract local function".
   - The change is made at once with the name `NewMethod`, and the **box of rename** opens at the **call**, not at the new method: 221 x 123 px, its left edge at the name's, 5 px
     below its line. The name is selected in the box, so typing replaces it. It is the same box as in [rename.md](rename.md), RENAME-006 and what follows: field, arrow button, how many
     places in how many files, "Include comments", "Include strings", the line about the keys (2026-12-28-00-37-59.png). The name typed shows in the
     code at once, at both places (2026-12-28-00-38-01.png).
   - *Enter* renames, and the caret stands behind the name at the call. The product saved the file by that, as after every rename; before it the file was changed and not saved
     (2026-12-28-00-38-04.png). Rustide does not save (UNDOREDO-051).
   - *Esc* closes the box and **leaves the extracted method**, called `NewMethod` (2026-12-28-00-38-34.png).
   - *Shift+Enter* opens "Preview Changes - Rename" with a check box in every row (2026-12-28-00-38-49.png); Esc there goes back to the box with the typed name
     (2026-12-28-00-38-52.png).
   - *Undo*: the first takes the renaming back, the second the extraction. Two steps, as QUICKACT-028 has it.

Not looked at: Fix all over many files (left out on purpose) and how the box of a very long message unfolds. The captures of questions 1, 2 and 5 to 7 are in
`plan/inspiration/observer-2026-12-28/`.
