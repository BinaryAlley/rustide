# Undo and redo

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured; the drop-down lists only in
published pictures of the 2010 version
Observer: agent session, 2026-12-18
Sources: three operator-provided captures (not kept in the repository): the whole main window with Undo enabled and
Redo disabled, the toolbar with both disabled, and the open Edit menu after an edit;
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page dated 2026-10-15:
the keys of Undo and Redo, under the global shortcuts);
https://learn.microsoft.com/en-us/visualstudio/ide/writing-code-in-the-code-and-text-editor (page dated 2026-10-13:
what the two global commands do, and the color of the change mark after an undo);
https://learn.microsoft.com/en-us/visualstudio/ide/outlining (page dated 2026-10-08: undo and collapsed regions);
https://learn.microsoft.com/en-us/archive/blogs/zainnab/using-the-undo-and-redo-stack (2010, an older version: the
drop-down lists, with pictures);
https://learn.microsoft.com/en-us/archive/blogs/zainnab/undo-and-redo-global-actions (2010: the global commands, with
a picture of the Edit menu, and the author's replies to readers);
https://learn.microsoft.com/en-us/archive/blogs/zainnab/undo-quick-replace-and-replace-in-files (2010: undoing a
replacement in many files);
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2008/aa833158(v=vs.90) (2008: undoing a
rename of a database object, and the global row's label);
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2010/6kxxabwd(v=vs.100) (2010: undoing a
rename that also renamed the file);
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2015/extensibility/how-to-use-linked-undo-management
(2015, for the concept only: undo steps of several files tied together)

## Summary

**Undo** takes back the last change and **Redo** makes it again. They are the main toolbar's third group, after the save
buttons, and the Edit menu's second group. Each toolbar button has a drop-down list of the steps it can take back or
make again, so that a user can go many steps at once instead of pressing Ctrl+Z over and over. Next to them on the Edit
menu are **Undo Last Global Action** and **Redo Last Global Action**, for an action that changed several files at once,
such as a rename across the solution. This spec covers the buttons, the lists, what the commands act on, what they
leave behind, and the global commands. How the text editor divides edits into steps is EDITOR-069, EDITOR-100 and
EDITOR-128 in [../editor/text-editor.md](../editor/text-editor.md).

Each requirement names its source: **capture**, **published picture** (of the 2010 version), **public documentation**,
**operator**, or **inferred** (a reading of the evidence that a capture or the operator should confirm). What older
documentation says is taken as still valid where nothing newer contradicts it, which is itself inferred.

What every toolbar button has in common is in [main-window.md](main-window.md) (MAINWIN-012, MAINWIN-040 to
MAINWIN-043). The menu rows are in [menu-bar.md](menu-bar.md) (MENUBAR-028 to MENUBAR-032). Colors are in
[../theme/dark.md](../theme/dark.md) (THEMEDARK-140 to THEMEDARK-144). Positions are main window coordinates, as in
MAINWIN-003.

Words used below: a **step** is what one Undo takes back. A **history** is the steps of one document or text field, some
of which can be undone and some redone. A **global action** is one action that changed the text of several files.

## Requirements

### Buttons

- **UNDOREDO-001** — The toolbar's third group, between the separator after Save All and the next one, holds two split
  buttons (MAINWIN-040): **Undo**, then **Redo**, each with a drop-down part (capture). Each is 35 px wide; they touch
  each other, with no space between them. The group starts 4 px after the separator before it, and the next separator
  comes 3 px after Redo, as in the group before (capture; the buttons' edges are worked out from the glyphs and arrows).
- **UNDOREDO-002** — **Glyphs** (capture; Rustide's own drawings, see Icons): Undo is an arrow that curves over the top
  and back to the left, its head at the upper left and its tail at the bottom. Redo is the same arrow mirrored, its head
  at the upper right. Both are light gray (THEMEDARK-140), not blue like the glyphs before them.
- **UNDOREDO-003** — **Disabled**, the glyph and the drop-down arrow are both drawn in dark gray (capture;
  THEMEDARK-141), and neither part reacts to the pointer (MAINWIN-043). The two parts of a button are always enabled or
  disabled together (capture: enabled together on Undo, disabled together on both).
- **UNDOREDO-004** — Under the pointer, and while its list is open, a button looks as MAINWIN-040 and MAINWIN-041 say
  (inferred from the other split buttons).
- **UNDOREDO-005** — **Tooltips**: "Undo (Ctrl+Z)" and "Redo (Ctrl+Y)", for both parts of the button (inferred from the
  pattern of MAINWIN-042 and the shortcuts on the Edit menu).
- **UNDOREDO-006** — Clicking the glyph part undoes or redoes one step. Clicking the drop-down part opens the list
  (UNDOREDO-020) (public documentation). Neither moves the keyboard focus away from where the user works, and
  when the list closes the focus is back where it was (inferred, as FILECMD-005).

### One command, three ways

- **UNDOREDO-008** — The button, the Edit menu row and the shortcut run the same command, so they always act on the same
  history and are always enabled or disabled together (AGENTS.md rule 22; capture: with an edit made, the Undo row is
  enabled and the Redo row is not, like the buttons in the whole-window capture).
- **UNDOREDO-009** — **Keys**: Ctrl+Z and Alt+Backspace undo; Ctrl+Y, Ctrl+Shift+Z and Shift+Alt+Backspace redo (public
  documentation; EDITOR-069). They are global shortcuts: they work wherever the focus is in the main window (public
  documentation), and act on what UNDOREDO-010 says.

### What they act on

- **UNDOREDO-010** — Every document has a history of its own, and so has every text field (inferred), and the last line
  of the Immediate window, where one types without a text field (decision, 2026-12-26: IMMEDIATE-029). Undo and Redo act
  on:

  | Where the keyboard focus is | The history used | Source |
  |---|---|---|
  | in a document | that document's | capture |
  | in a text field, such as the Solution Explorer search box or the zoom box | the text field's (SESEARCH-008) | inferred |
  | in the sheet of the Immediate window | that of its last line, also when it is empty (IMMEDIATE-029) | decision, 2026-12-26 |
  | anywhere else in a tool window, such as the Solution Explorer tree | the active document's | operator, 2026-12-19; in the product both buttons are disabled then (observed) |
  | nowhere in particular, or in the menu strip or the toolbar | as before the focus went there | inferred |

  With no document open and no text field focused, there is nothing to act on.
- **UNDOREDO-011** — Both commands never touch a document other than the active one, except through a global action
  (UNDOREDO-046) (inferred).
- **UNDOREDO-012** — In a text field the commands do for its text, one line or several, what they do for a document: Undo takes
  back the last change and restores the selection there was before it, and Redo, with all its keys, makes the change
  again (inferred). The drop-down lists show the field's steps. Undoing in the search box is a change of its text, so
  the search follows it (SESEARCH-030) (inferred). *Revised (decision, 2026-12-30):* a run of typing is one step, as in
  a document (EDITOR-069), and not one for each character. The run ends when the caret moves other than by typing or
  something is selected, when anything else changes the text, and with Undo and Redo. Enter in a field with several
  lines, a text that arrives at once, and what an input method composes are steps of their own.
- **UNDOREDO-013** — **Enabled**: Undo when the history in use has at least one step to undo, Redo when it has at least
  one to redo; otherwise disabled (capture: both disabled with no document open; Undo enabled and Redo disabled after an
  edit; the rule is inferred). The buttons and rows follow at once:

  | What happens | Undo | Redo |
  |---|---|---|
  | A file is opened | disabled | disabled |
  | The first edit, even a single character | enabled | stays disabled |
  | Undo | enabled while steps are left | enabled |
  | Redo | enabled | enabled while steps are left |
  | A new edit after Undo | enabled | disabled: the undone steps are gone for good |
  | Another tab is activated | follows that document's history | the same |
  | The active document is closed | follows the document that becomes active, or disabled when none is left | the same |
  | The document is saved | unchanged: saving keeps the history | unchanged |
  | The focus enters or leaves a text field | follows UNDOREDO-010 | the same |

  (All inferred, apart from what the captures show.)
- **UNDOREDO-014** — Disabled, the commands do nothing and show no message, as NAVHIST-033 says for navigation. Only an
  agent gets a result that says the command did not run (inferred; AGENTS.md rule 30).
- **UNDOREDO-015** — Closing a document ends its history: opened again, it starts with nothing to undo (inferred). What
  global actions did to it is kept apart (UNDOREDO-051).
- **UNDOREDO-016** — An action that changes nothing adds no step and leaves the redo steps alone: moving the caret,
  selecting, copying, scrolling, zooming, saving, or Backspace at the start of the text (inferred).
- **UNDOREDO-017** — **No limit**: a history keeps every step since the document was opened (operator, 2026-12-18: no
  arbitrary limits on what is kept in memory). Recording a step costs the same however long the history is.

### The drop-down lists

- **UNDOREDO-020** — Clicking a button's drop-down part opens its list, hanging from the button as MAINWIN-041 says. The
  Undo list holds every step that can be undone, the most recent first. The Redo list holds every step that can be
  redone, the one Redo would make next first, so the row order is the order in which they would happen (observed). Below
  the rows is a **count line** (UNDOREDO-024) (published picture).
- **UNDOREDO-021** — **The rows**: each is one line of text naming the step (UNDOREDO-030), with no icon, no number and
  no shortcut (published picture). Steps with the same name are separate rows, also when they follow each other
  (published picture: "Delete Character To Left" five times in a row).
- **UNDOREDO-022** — **Selecting**: the selected rows are always the first row and every row down to a certain one,
  never a row on its own. When the list opens, the first row alone is selected (published picture). Moving the pointer
  over a row selects every row from the top down to it, and moving it up again selects fewer (published picture). When
  the pointer leaves the rows, the selection stays (observed).
- **UNDOREDO-023** — **Choosing**: a click on a row undoes or redoes all the selected steps at once and closes the list
  (public documentation). So a click on the first row does the same as the glyph part, and a click on the seventh the
  same as seven Ctrl+Z.
- **UNDOREDO-024** — **The count line** stays in view below the rows while they scroll. It says what a click would do,
  centered: "Undo 1 Action", "Undo 7 Actions", and in the other list "Redo 1 Action", "Redo 7 Actions" (observed). It
  changes with the selection. It is not a row: the pointer over it changes nothing, and a click on it does nothing and
  leaves the list open (inferred).
- **UNDOREDO-025** — **Size**: the list is 240 px wide, whatever its rows say; a name that does not fit ends with "..."
  (inferred; the published picture's list has a fixed width too, at an unknown scale). It shows up to ten rows and, with
  more steps, a scroll bar at its right side, in the look of the other scroll bars (published picture: ten rows and part
  of an eleventh, with a scroll bar). The product of today makes the list as wide as its widest name needs, 155 px for
  "Delete Character To Left", with 19 px rows, a 22 px count line and nine and a half rows before it scrolls; 1 px of
  toolbar stays between button and list (observed). With fewer steps it is as tall as they need (inferred). Rows are 22
  px tall, as in menus; their text starts 8 px from the list's left border, with no icon column; the count line is 24 px
  tall, under a 1 px line across the list (inferred).
- **UNDOREDO-026** — **Long histories**: the list reaches every step, however many there are, by scrolling (operator:
  no limits). It opens as quickly with 100,000 steps as with ten, so only the rows in view are built (AGENTS.md rules 24
  and 46; not an observation). The mouse wheel scrolls it, and the row that comes to lie under the pointer decides the
  selection (inferred).
- **UNDOREDO-027** — **Keyboard**: while the list is open it has the keyboard. Down and Up select one row more or less,
  Page Down and Page Up a visible page more or less, End every row and Home the first row only; the last selected row is
  scrolled into view. At least one row is always selected. Enter does what a click on the last selected row does
  (observed, except Page Down and Page Up).
- **UNDOREDO-028** — **Closing** without doing anything: Esc, a click outside the list, a click on the button's
  drop-down part, or the main window losing the focus (inferred, as for menus). The list also closes when the history it
  shows changes in another way, for example because an agent edits the document, so a click never undoes other steps
  than the ones the user saw (inferred).
- **UNDOREDO-029** — **Colors**: THEMEDARK-142 and THEMEDARK-143. The selected rows are one filled block, without a
  border around each row (published picture for the single block; decision: the product of today draws a border around
  each selected row, observed).

### The names of the steps

- **UNDOREDO-030** — A step is named after what made it, in our own words (AGENTS.md rule 15). The same name shows in
  both lists (inferred):

  | What made the step | Its name |
  |---|---|
  | Typing, also over a selection or with several carets (EDITOR-069, EDITOR-100) | Typing |
  | An opening bracket or quote that gets its closer (EDITOR-128) | Typing |
  | The closer inserted with it (EDITOR-124) | Closing Character |
  | A bracket pair put around the selection (EDITOR-124) | Surround Selection |
  | Enter (EDITOR-066) | New Line |
  | The braces laid out after Enter between them (EDITOR-127, the second of its two steps) | Brace Layout |
  | Backspace and Delete, with or without a selection | Delete |
  | Ctrl+Backspace and Ctrl+Delete | Delete Word |
  | Tab and Shift+Tab | Indent, Outdent |
  | Cut and Paste, with the keyboard, a menu or automation | Cut, Paste |
  | Text moved or copied by dragging it | Move Text, Copy Text |
  | An entry chosen from the completion list, with the `using` it adds (COMPLETION-023) | Completion |
  | An expression chosen from the list beside a search box (FINDFILES-075) | Expression |
  | Collapsing or expanding a region (EDITOR-019) | Collapse, Expand |
  | The formatting that follows typing or a paste (FORMAT-013) | Automatic Formatting |
  | Any other command that changes the text, such as Duplicate, Make Uppercase or Format Document | the command's label |
  | A global action | its own description (UNDOREDO-047) |

  The product's names differ: its older version says, for example, "Insert Text" and "Delete Character To Left"
  (published picture). The text itself is not shown, in the product (published picture) or in Rustide.
- **UNDOREDO-031** — One row is always exactly one step as EDITOR-069, EDITOR-100 and EDITOR-128 define it. So typing
  `(` and getting `()` gives two rows, from the top "Closing Character" and "Typing", and an edit with several carets
  gives one (inferred).

### What is left after undoing and redoing

- **UNDOREDO-035** — Undoing several steps at once leaves exactly what undoing them one by one would leave: the same
  text, carets, selections, history and saved state. The same holds for redoing (inferred). The undone steps become redo
  steps, so choosing the same number of rows in the other list goes back (inferred).
- **UNDOREDO-036** — **Carets and selections**: after Undo they are what they were just before the earliest step taken
  back, and after Redo what they were just after the latest step made again (EDITOR-069; for several steps inferred).
- **UNDOREDO-037** — **Scrolling**: when the primary caret is then outside the view, the view scrolls so that its line
  is in view; otherwise it stays still (inferred). A collapsed region that hides the caret is expanded (inferred).
  Several steps at once scroll once, to the final place, and the texts between are never shown (inferred).
- **UNDOREDO-038** — **Unsaved changes**: the document counts as saved when its history stands exactly where it stood at
  the last save, or at opening if it was never saved since. So undoing back to that point removes the "*" from the tab,
  and undoing or redoing past it puts the "*" back (inferred). When the saved point was among redo steps that a new edit
  threw away, no undo reaches it any more, and the document stays changed until it is saved, even if its text happens to
  equal the saved text (inferred). Text loaded again from disk is a saved point too (OUTSIDE-014). Undo never writes to
  disk by itself, except for a closed file (UNDOREDO-051).
- **UNDOREDO-039** — A step that only collapses or expands a region (EDITOR-019) does not count as a change for
  UNDOREDO-038 (inferred).
- **UNDOREDO-040** — For the navigation history, an undo or redo is an edit at the place where it leaves the caret
  (NAVHIST-020) (inferred).
- **UNDOREDO-041** — Undoing or redoing many steps at once colors and analyzes only the final text, and the window goes
  on responding meanwhile (AGENTS.md rule 24; not an observation).

### Global undo and redo

- **UNDOREDO-045** — **What a global action is**: one action of the user that changes the text of two or more files,
  such as renaming a class or namespace, or replacing text across the solution (public documentation). An action of that
  kind that happens to change one file only is an ordinary step of that file (inferred). These are **not** global
  actions:
  - the same command used in two files, one after the other; saving or closing several files (inferred);
  - **creating, deleting, moving or renaming files** in Solution Explorer. No public source says that the product's
    undo covers them, and for one case the documentation says that it does not: after a rename of a file that also
    renamed the class in it, Undo takes back the change in the code and leaves the file's new name (public
    documentation, 2010; observed, and it took the change back in the active document only, so that the other files kept
    the new class name). So in Rustide these operations are in neither history, and how they can be taken back is for
    their own spec to say (inferred; open question 3).
- **UNDOREDO-046** — **In each changed file** the global action is one step of that file's history, on top of the steps
  before it, and one row in the lists (public documentation, 2010: one entry stands for a replacement in all files).
  Plain **Undo** that reaches this step, in any of the files, takes back the **whole** action, in every file it changed,
  not only that file's part (public documentation, 2010: Ctrl+Z backs out all the changes of a replacement across the
  solution). Plain Redo makes it again in every file (inferred). Observed with a
  rename in two files, both open: Ctrl+Z in one takes it back in both.
- **UNDOREDO-047** — **Description**: the feature that makes a global action describes it in a few words, naming what
  changed, for example "Rename 'Customer' to 'Client'" (public documentation, 2008, for the form). The description is
  the step's name in the lists and is used in the menu rows and the question of UNDOREDO-050.
- **UNDOREDO-048** — **Undo Last Global Action** takes back the most recent global action that has not been undone, in
  every file it changed, whatever document is active or has the focus, also when none of the changed files is active or
  open (public documentation: the commands apply to global actions of the current session, even after the solution is
  closed). Used again, it takes back the one before it (inferred). **Redo Last Global Action** makes the one undone last
  again, in every file (public documentation).

  The difference to plain Undo: plain Undo takes back the last step of the active document, whatever it is; the global
  command goes straight to the last global action, past everything else.
- **UNDOREDO-049** — **When nothing was changed in the files since**, both ways do the same, without asking: the
  action is taken back in all its files (observed).
- **UNDOREDO-050** — **When some of the files were edited since**, their later steps lie on top of the action, and it
  cannot be taken back there without them. Rustide then asks before it changes anything (observed: the product warns
  that all later changes in the files of the action will be lost and offers Yes, the default, and No, with a check box
  that switches the question off; after Yes the later changes are gone). The question is a dialog drawn by Rustide, like
  the save prompt (EDITOR-121). It names the action, lists the files with later changes, and offers:

  | Button | What it does |
  |---|---|
  | Undo in All Files | takes back the action in every file, and in the listed files the later steps too |
  | Undo in This File Only | only after plain Undo: takes back this file's part and leaves the other files alone. From then on the action's parts are ordinary steps of their files, and it is no longer a global action |
  | Cancel, or Esc | changes nothing |

  Nothing is lost for good: the later steps become redo steps of their files. Redo asks in the same way, with "Redo"
  instead of "Undo", when the action is not the next redo step in every file. A new edit in a file after the undo throws
  away that file's redo steps (UNDOREDO-013), and with them the global action's redo in all files: Redo Last Global
  Action no longer offers it, and the parts left in the other files are ordinary redo steps (all inferred).
- **UNDOREDO-051** — **Saved, closed and changed files** (inferred, except where marked):
  - The product saves the files of a rename at once, the open ones too, and saves them again when the rename is taken
    back (observed). Rustide leaves open files unsaved (decision).
  - **Saved since**: no obstacle. An open file that is undone counts as changed again (UNDOREDO-038) and is not saved by
    the undo.
  - **Closed since**, or never opened: the action is taken back in the file on disk, which is written at once, since no
    open document holds the change (observed for both cases). For this Rustide keeps what the action changed for as long
    as it runs, also after the solution is closed (public documentation).
  - **Closed without saving**: the file on disk never got the action's change, so there is nothing to take back in it.
    It no longer belongs to the action.
  - **Changed on disk by another program, deleted or not writable**, while closed: the file is not touched. The command
    takes back nothing anywhere, and the status bar says which file prevents it and why (observed for a file changed by
    another program: a message box names the file, nothing is taken back, and afterwards the global row is disabled).
- **UNDOREDO-052** — **All or nothing**: after either command every file of the action has changed, or none has. If
  writing a file fails halfway, the files already changed are put back, and the status bar names the file that failed
  (inferred; public documentation, 2008: the updates are undone in one transaction).
- **UNDOREDO-053** — **Through the lists**: choosing rows that include a global action does for that step what
  UNDOREDO-046 to UNDOREDO-052 say and takes back the other chosen steps in this document only. A question is asked
  once, before anything changes, and Cancel leaves everything as it was (inferred).
- **UNDOREDO-054** — **Enabled**: Undo Last Global Action when there is a global action to take back, Redo Last Global
  Action when there is one to make again; otherwise disabled (capture: both disabled after ordinary edits, with Undo
  enabled; public documentation, 2008). They do not depend on the focus or the active document (inferred).
- **UNDOREDO-055** — **The rows' labels**: disabled, "Undo Last Global Action" and "Redo Last Global Action" (capture).
  Enabled, the row names the action: "Global Undo " or "Global Redo " and its description, for example "Global Undo
  Rename 'Customer' to 'Client'" (observed for Undo, where the product's description of a rename does not say what was
  renamed; Redo is inferred). The rows of plain Undo and
  Redo never change their label (capture for Undo with an edit made; otherwise inferred).
- **UNDOREDO-056** — The global commands have no shortcut and no toolbar button (capture of the Edit menu; public
  documentation, 2010: none by default, so that nobody runs them by accident).
- **UNDOREDO-057** — Files of closed documents are read and written away from the UI thread (AGENTS.md rule 24; not an
  observation), before any open document is changed. Meanwhile the status bar says that the action is being undone, and
  the user can go on working. If one of the action's open documents is edited in that time, the command stops, puts
  back the files it wrote, and says so in the status bar (inferred).

### Automation

- **UNDOREDO-060** — These commands also work headless and through MCP (AGENTS.md rules 22, 61 and 62; not an
  observation). The first two exist already:

  | Command | What it does |
  |---|---|
  | `edit.undo`, `edit.redo` | one step |
  | `edit.undo-steps`, `edit.redo-steps` | as many steps as `count` says, a whole number of 1 or more, at once |
  | `edit.undo-list`, `edit.redo-list` | open the list |
  | `edit.close-undo-list`, `edit.close-redo-list` | close it without doing anything |
  | `edit.undo-last-global-action`, `edit.redo-last-global-action` | UNDOREDO-048 |

- **UNDOREDO-061** — The first four commands take the optional `path` of an open document, as `edit.undo` does today.
  With it they act on that document, whatever is active or focused, and are refused only when that document has no such
  step. Without it they act as UNDOREDO-010 says.
- **UNDOREDO-062** — A `count` larger than the number of steps there are is refused, with a message that says how many
  there are, and nothing is undone. So is a `count` that is missing or not a whole number of 1 or more (AGENTS.md rule
  30).
- **UNDOREDO-063** — The steps can be read as two states, `shell.undo-steps` and `shell.redo-steps`. Both are long
  states ([reading-long-state.md](reading-long-state.md)): their list is `steps`, in the order of UNDOREDO-020, each
  with its name; `stepCount` is the number of steps there are and `firstStep` the position of the first one returned.
  Each also holds what the history belongs to (a document's path, a text field, a tool window, or nothing), whether the
  list is open, and how many rows are selected in it. They can be read whether or not the list is open. Of the steps of
  a tool window an agent gets only words that they are the user's (IMMEDIATE-029). Of the steps of a text field
  that are kept from an agent (DEBUGRUN-082) it gets only words that say so. The same words stand in the place of the
  name of a global action that has changed a file in a folder which is closed to agents (MCPOPTIONS-054), whether the
  file is open or not: as `globalAction`, among the steps of every document that the action has changed, and in the
  question of UNDOREDO-050. The label of its menu row is the one without a name for an agent (UNDOREDO-055), and the
  status bar tells the agent nothing of the action. The number of steps is told as always (decision, 2026-12-25).
- **UNDOREDO-064** — The toolbar's state lists both buttons with command, tooltip, whether each is enabled and
  `isImplemented`, as FILECMD-041 says. The Edit menu's state shows the rows with their current labels.
- **UNDOREDO-065** — An undo by an agent takes back the last step whoever made it: people and agents share one history
  (AGENTS.md rule 63). The question of UNDOREDO-050 can be read as state and answered with a command, as the save prompt
  is (inferred).

### What can be built now

- **UNDOREDO-070** — No feature of Rustide makes a global action yet: it has no rename and no replace across files, and
  its Solution Explorer commands for files (Rename, Delete, Cut, Paste, Remove) are registered as not implemented. So:

  | Requirements | When |
  |---|---|
  | UNDOREDO-001 to UNDOREDO-041 and UNDOREDO-060 to UNDOREDO-065, without what concerns global actions | now |
  | The two global rows on the Edit menu, as UNDOREDO-071 says | now |
  | UNDOREDO-045 to UNDOREDO-057, and what the other requirements say about global actions | with the first feature that makes one |
  | The names for collapsing, dragging text and formatting in UNDOREDO-030 | when those actions are steps |

- **UNDOREDO-071** — Until the first feature that makes a global action exists, `edit.undo-last-global-action` and
  `edit.redo-last-global-action` are registered as not implemented. Their rows are red (NOTDONE-001), with the red wash
  on their icons, and not merely dimmed. Dimmed would say "nothing to undo right now", while the truth is that the row
  can never do anything yet (AGENTS.md rule 30; operator's test of NOTDONE-005: "if I click it and nothing happens, it
  is red"; that the test applies to these rows is inferred, open question 2). Once the first such feature
  exists, the rows follow UNDOREDO-054 and are dimmed while there is nothing to take back.

## Icons

Rustide draws its own glyphs (AGENTS.md rule 16). The metaphor and colors may match; the drawing must be our own and
SHOULD differ in its details. Both are 16 px glyphs, exported at every supported scale.

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Undo | A thin light gray arrow: a straight diagonal tail from the bottom, a round bend at the upper right, and an open right-angled head at the upper left. | Our own curved arrow pointing left, for example a flat half ring with a solid triangular head and a short straight tail. |
| Redo | The same, mirrored. | Our Undo glyph mirrored. |
| Disabled | The same drawing in one dark gray (THEMEDARK-141). | As the toolbar's other disabled glyphs are made. |

The four Edit menu rows use the same two drawings: the global rows show the same glyphs as Undo and Redo (capture).

## Measurements

Sizes are image pixels at 100% display scaling (inferred). Colors are in `dark.md`.

| Item | Value | How measured |
|---|---|---|
| Separator before the group | 1 px at x 189, y 36–55 | pixel column, whole-window capture |
| Undo button | x 194–228 (35 px), y 34–57 | from the arrow's place, as on New Project |
| Undo glyph | x 199–210, y 39–52 (12 × 14 px) | pixel extents |
| Undo drop-down arrow | 6 × 3 px, x 220–225, y 45–47 | pixel extents |
| Redo button | x 229–263 (35 px) | from the arrow's place |
| Redo glyph | x 234–245, y 39–52 (12 × 14 px) | pixel extents |
| Redo drop-down arrow | 6 × 3 px, x 255–260, y 45–47 | pixel extents |
| Separator after the group | 1 px at x 267, y 36–55 | pixel column |
| List, opened, in the product | 155 × 129 px with five rows, 155 × 210 px with more than nine | window size, observed; UNDOREDO-025 gives Rustide's sizes |

The capture of the toolbar with both buttons disabled gives the same distances.

## Edge cases

- **No document open**: both buttons and all four Edit menu rows are disabled, or red where not implemented (capture for
  the buttons).
- **An empty document**: a file that is empty when opened has nothing to undo. One emptied by the user has (inferred).
- **A document that cannot be edited**: it gets no steps, so both commands are disabled. If it becomes read-only after
  edits, they stay disabled until it can be edited again, and its steps are kept (inferred).
- **A changed document closed with Don't Save**: its history goes with it (UNDOREDO-015).
- **One step that changes the whole file**, such as a paste over everything: one row like any other.
- **A document saved under a new name or renamed**: it keeps its history (inferred).
- **The completion list is open**: Undo closes it first (inferred, as NAVHIST's edge case for open lists).
- **A step is undone while a save of the document is running**: the save point is the text that was written, so the
  document counts as changed afterwards (inferred).

## Out of scope

- What ends a step of typing (EDITOR-069 and its question 13).
- The features that make global actions: rename and replace across files.
- Undo of file operations in Solution Explorer, and of changes to project files.
- The color of the change marks after an undo past a save: documented as orange, not measured (see EDITOR-007 and
  EDITOR-008 for the other colors).
- Keeping the history after a document is closed or Rustide is restarted.

## Open questions

Each has a default above; until it is answered, the default holds.

For the operator to decide:

1. With the keyboard focus in the Solution Explorer tree, Ctrl+Z and the buttons act on the active document
   (UNDOREDO-010). Is that wanted, or should they do nothing there? The product does nothing there: its buttons are
   disabled until the focus is back in the document (observed, 2026-12-18). *Answered (operator, 2026-12-19):* yes, they act on
   the active document.
2. Should the two global rows be red until rename or replace across files exists (the default, UNDOREDO-071), or dimmed?
3. Should deleting, moving and renaming files in Solution Explorer be undoable later, and with Ctrl+Z or only with the
   global commands? The default leaves them out of both histories (UNDOREDO-045).
4. When files were edited after a global action, Rustide asks (UNDOREDO-050). Is that wanted, or should it refuse?

For someone who can use the product, on our own sample solution:

5. The Undo list: its width, the number of rows, the colors, the names of the steps, and what the keyboard does. Type a
   word, press Enter, paste, press Backspace twice, then click the arrow beside Undo; capture it before moving the
   pointer and with the pointer on the third row. *Answered (observed, 2026-12-19):* UNDOREDO-022 to UNDOREDO-029. The
   names were "Insert Text", "Insert new line", "Paste" and twice "Delete Character To Left"; Rustide's are in
   UNDOREDO-030.
6. After an edit in Customer.cs, click a file in Solution Explorer once: are Undo and Redo on the toolbar still enabled,
   and what does Ctrl+Z do? The same with the caret in the search box after typing there. *Answered in part (observed,
   2026-12-18):* both buttons are disabled while the tree has the focus. *For the search box (observed, 2026-12-19):*
   both buttons and all four rows of the Edit menu are disabled there, and Ctrl+Z takes back the typing in the box.
7. Rename a class that two files use (Ctrl+R, Ctrl+R), with both files open. What do the global rows on the Edit menu
   say? Press Ctrl+Z in one file: is the other one undone too? *Answered (observed, 2026-12-19):* UNDOREDO-055 and
   UNDOREDO-046; it is.
8. The same rename, then type a word in the second file. Press Ctrl+Z in the first file; then repeat the whole and use
   Undo Last Global Action instead. Is there a message, and what happens to the typed word? *Answered for Ctrl+Z
   (observed, 2026-12-19):* UNDOREDO-050; there is a question, and the word is lost.
9. The same rename with the second file closed; once more with it open, saved and closed before the undo. Is it changed
   back, on disk or as an open unsaved file? What if another program changes it in between? *Answered (observed,
   2026-12-19):* UNDOREDO-051.
