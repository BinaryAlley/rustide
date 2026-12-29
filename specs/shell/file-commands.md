# File commands on the toolbar

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: two operator-provided captures of the toolbar (not kept in the repository): the group at rest, and the same
with the New Project drop-down list open; the operator's reading of the four tooltips; for the enabled states, four
earlier operator-provided captures that show the same buttons;
https://learn.microsoft.com/en-us/visualstudio/ide/create-new-project (page dated 2026-10-08: the New Project button,
File > New > Project);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page dated
2026-10-15: the four shortcuts and the name "Save selected items" for Ctrl+S);
https://learn.microsoft.com/en-us/visualstudio/extensibility/internals/saving-a-standard-document (page dated
2026-04-24: what Save and Save All apply to);
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2008/fwxk5dad(v=vs.90) (an older
version: an item never saved asks for a location);
https://learn.microsoft.com/en-us/answers/questions/852928/ (a question and answer page about a related Microsoft
product: the label "Save Selected Items" stands for several selected items);
https://devblogs.microsoft.com/visualstudio/suffer-from-ctrls-fatigue-we-have-a-feature-for-you/ (2022-03-21: a file
that cannot be written stays changed)

## Summary

The main toolbar's second group holds the everyday file commands: **New Project**, **Open File**, **Save Selected
Items** and **Save All**. A user reaches for them to start a project, open a file that may not belong to the solution,
and write changes to disk. Save Selected Items is the toolbar's plain "Save": while the user works in a document it
saves that document, and while the user works in Solution Explorer it saves what is selected there. This spec covers
the four buttons, when each is enabled, and what the two save commands save. The dialog that New Project opens is not
specified yet.

Each requirement names its source: **capture**, **public documentation**, **operator**, or **inferred** (a reading of
the evidence that a capture or the operator should confirm).

What every toolbar button has in common (size, look under the pointer, open drop-down, tooltip) is in
[main-window.md](main-window.md) (MAINWIN-012, MAINWIN-040 to MAINWIN-043). Colors are in
[../theme/dark.md](../theme/dark.md) (THEMEDARK-110 to THEMEDARK-113). Positions below are main window coordinates, as
in MAINWIN-003, recovered from the toolbar separators, and Customer.cs stands in for any file.

## Requirements

### Buttons

- **FILECMD-001** — The toolbar's second group, between two separators, holds four buttons in this order: **New
  Project** with a drop-down part, **Open File**, **Save Selected Items** and **Save All** (capture, operator). The
  buttons touch each other, with no space between them. The group starts 4 px after the separator before it, and the
  next separator comes 3 px after Save All (capture).
- **FILECMD-002** — New Project is a split button (MAINWIN-040), 35 px wide like Navigate Backward (capture). The other
  three are ordinary 22 px buttons without a drop-down part (capture).
- **FILECMD-003** — **Glyphs** (capture; colors THEMEDARK-110 to THEMEDARK-112; Rustide's own drawings, see Icons):
  - New Project: two overlapping upright window outlines, the front one lower and brighter, with a small gold star
    burst over the upper left corner;
  - Open File: an open gold folder with a small blue arrow that rises from it and bends to the right;
  - Save Selected Items: one blue floppy disk, outlined, with a faint blue tint inside;
  - Save All: the same disk, smaller, with the edge of a second, slightly darker disk showing behind it at the top
    right.
- **FILECMD-004** — **Tooltips** (operator; short labels, AGENTS.md rule 15; look and timing MAINWIN-042):

  | Button | Tooltip |
  |---|---|
  | New Project | "New Project (Ctrl+Shift+N)" |
  | Open File | "Open File (Ctrl+O)" |
  | Save Selected Items | the File menu row's label and the shortcut, for example "Save Customer.cs (Ctrl+S)" |
  | Save All | "Save All (Ctrl+Shift+S)" |

  The tooltip of Save Selected Items names what the command would save, following FILECMD-025, so it changes with the
  active document, the focus and the selection (operator, 2026-12-18). When the command applies to several items or to
  nothing, it is "Save Selected Items (Ctrl+S)" (inferred). The other three tooltips never change (inferred).
- **FILECMD-005** — **Same commands as the File menu.** Each button runs the same command as its File menu row, so both
  do the same, share the shortcut, and are enabled and disabled together (inferred): Open File is File > Open >
  File..., Save Selected Items is the "Save Customer.cs" row, and Save All is the "Save All" row (MENUBAR-020,
  MENUBAR-022). New Project is under File > New (public documentation). The four shortcuts are global: they work
  wherever the keyboard focus is in the main window (public documentation). Clicking a toolbar button does not move
  the focus, so it cannot change what Save Selected Items saves (inferred).

### New Project

- **FILECMD-010** — Clicking the glyph part of New Project, or pressing Ctrl+Shift+N, opens the dialog for creating a
  project (public documentation). Until that dialog has a spec, the command is not implemented: the button is drawn in
  the not-implemented red, its drop-down arrow included (NOTDONE-003), and running the command reports that it is not
  implemented (AGENTS.md rule 30).
- **FILECMD-011** — Clicking the drop-down part opens a list in the style of MAINWIN-041 (capture). The list holds one
  row: the New Project glyph, "New Project..." and the shortcut "Ctrl+Shift+N" (capture, with a solution open and no
  document). It runs the same command as the glyph part (inferred). While the command is not implemented, the list
  still opens, and its row is drawn in the red (NOTDONE-001).
- **FILECMD-012** — New Project is enabled with or without a solution or a document (capture with a solution
  open; without one, inferred), except while a build runs, a program is debugged or a project is being added or
  created (NEWPROJ-066, NEWPROJ-090).
- **FILECMD-013** — As long as the dialog is missing, the command creates only with parameters (NEWPROJ-089). Without them it
  still reports that it is not implemented, and its button and rows stay red (decision, 2026-12-26).

### Open File

- **FILECMD-015** — Open File shows the operating system's file picker and opens the chosen file, as EDITOR-079 says. It
  is always enabled (capture with a solution open; without one, inferred).

### Save Selected Items

- **FILECMD-020** — **What it applies to.** The documentation describes both the active document and the selected items
  as what Save works on. Rustide reads it so (inferred): while the keyboard focus is in Solution Explorer, the command
  applies to the items selected there; otherwise, in the editor or any other tool window, it applies to the active
  document. Selecting an item from automation does not move the focus, so an agent that wants to save what it selected
  activates Solution Explorer first, as a person does by clicking into it (inferred).
- **FILECMD-021** — **In a document.** The command saves the active document, as EDITOR-080 says.
- **FILECMD-022** — **In Solution Explorer.** The command saves every selected item that has unsaved changes and leaves
  everything else alone (public documentation: each selected item that has changes is saved). For each kind of item:
  - a file: its open document, if that has unsaved changes, even when another document is the active one;
  - a project: the project file's own unsaved changes and every changed document that belongs to the project
    (operator, 2026-12-18);
  - the solution: the solution file's own unsaved changes, and the changed files and documents of every project and
    solution folder in it (operator, 2026-12-18). A changed document that does not belong to the solution is not
    saved (inferred);
  - any other item, such as a folder, a solution folder or a dependency: nothing (inferred).

  The files of a project that failed to load are not known, so selecting it covers only its project file (inferred).

  Solution Explorer selects one item at a time until its own spec covers selecting several (tree.md, open question
  4); what is said here about several items applies from then on. An item selected in several places, such as a linked
  file, is saved once (inferred). Saving does not open, close or
  activate a document, and does not change the selection (inferred).
- **FILECMD-023** — **When it is enabled:**

  | Situation | Save Selected Items | Source |
  |---|---|---|
  | No document open, no item with unsaved changes selected | disabled | capture |
  | Active document changed | enabled | capture |
  | Active document unchanged | enabled | inferred from two captures in which the button is enabled while Undo is disabled, so nothing had been edited; the documentation says that Save needs unsaved changes, and the captures win |
  | Solution Explorer focused, the command would save at least one file (FILECMD-022) | enabled | public documentation; for what a project or solution contains, operator |
  | Solution Explorer focused, it would save nothing | disabled | public documentation |

  That no document was open in the first row's capture is read from the empty space where the tab strip would be; a
  solution was open, since the configuration box shows a value. What was selected in Solution Explorer is not visible.
  Changed documents in the background do not matter to this command (inferred).
- **FILECMD-024** — Running the command on an unchanged active document writes nothing and shows no message (public
  documentation: only changed items are saved). Disabled, its button and menu row are drawn disabled and Ctrl+S does
  nothing, with no message, as NAVHIST-033 says for navigation (inferred).
- **FILECMD-025** — **The File menu row's label** follows what the command applies to:
  - the active document, or a single item selected in Solution Explorer: "Save " and its name, for example "Save
    Customer.cs" (capture for a document, MENUBAR-020; inferred for a selected item);
  - several selected items: "Save Selected Items" (inferred from the related product's question and answer page);
  - nothing, which includes a selected item the command never saves, such as a folder: "Save Selected Items", disabled
    (inferred).

  A project or the solution is named by its file, for example "Save Shop.csproj" or "Save Shop.slnx", since a file is
  what gets written (inferred).

### Save All

- **FILECMD-030** — Save All saves every open document with unsaved changes, active or in the background, whatever is
  selected or focused (public documentation; EDITOR-080). It also saves the unsaved changes of the project files and
  the solution file (inferred). Unchanged files are not written (inferred).
- **FILECMD-031** — Save All is enabled whenever a solution or a document is open, also when nothing has unsaved changes
  (inferred from the capture: enabled with a solution open and no document open; whether the solution itself had
  unsaved changes cannot be seen). With neither open it is disabled (inferred). With nothing to save, running it writes
  nothing and shows no message (inferred). *Revised (observed 2026-12-24)*: it is always enabled, also with neither a
  solution nor a document open.

### Both save commands

- **FILECMD-035** — A file that cannot be written keeps its changes and its "*" (public documentation, said of saving
  automatically), and the user is told which file was not saved and why (inferred). The other files of the same command
  are still saved (inferred).
- **FILECMD-036** — A document that was never saved asks for a file name first (public documentation). If the user
  cancels that, the document stays open and changed, and the command goes on with the remaining files (inferred).
- **FILECMD-037** — Saving runs in the background, so typing never waits for the disk (AGENTS.md rule 24; not an
  observation). The buttons' states follow edits, saves, focus and selection as they change (inferred). Saves of one
  document go one after another, so that the newest text is the one in the file at the end (decision, 2026-12-20).
- **FILECMD-038** — **Saving changes the text of a file and nothing else** (decision, 2026-12-19). It holds for every file
  that Rustide writes over: documents, replacing in files, solution and settings files.
  - The file is either the old one or the new one as a whole, and nobody ever sees a part of one. A save that fails leaves
    the old one as it was, and nothing beside it.
  - On Windows the name can be missing for a moment while a save runs, because the system's own renaming leaves such a gap
    now and then (measured 2026-12-19: 1 to 200 ms, about once in 20,000 saves under load). After the save the new file is
    there. A power failure in that moment loses nothing, because FILECMD-042 finishes the save (operator, 2026-12-19).
  - A symbolic link stays one: the file that it leads to is written, also over several links.
  - Permissions and attributes stay: on Linux and macOS the permission bits, such as the one for running a script; on
    Windows the access rights and attributes, such as hidden, and the time of creation.
  - A file that is protected against writing is not written; the reason says so (FILECMD-035).
  - No other file is touched, whatever its name is.
- **FILECMD-042** — **A save that was cut off goes on by itself, as if it was never interrupted** (operator, 2026-12-19).
  When the power fails, or Rustide ends, in the middle of a save, the new text can lie on the disk under a temporary
  name (FILECMD-044), and the file itself can be missing.
  - The name of the temporary file tells which file it belongs to, whatever that file's name is, and for which state of the
    old file it was made.
  - **How a save goes** (operator, 2026-12-19): the new text is written to the temporary file and flushed to the disk; the
    temporary file is read again and compared with the text; only when it is complete, its **name gets a mark that says so**;
    then it is renamed to the file, and the mark is gone with the temporary name. So no mark is ever inside a file. When
    the comparison fails, the save fails and the old file stays as it was.
  - A file that another program changes while its save is being finished is not written over: the user decides, as in
    FILECMD-043 (decision, 2026-12-20).
  - After a crash the text is read again before it is used, and compared with the length and the checksum in the name. The
    system may answer the first reading from its memory, and this one comes from the disk (decision). A text that fits them
    is complete, also when the power failed just before the mark was set.
  - When Rustide opens the solution the next time, it finds such files and finishes the saves before it reads what they
    hold: the solution file, project files, documents, and its own settings. The same happens when a single file is opened.
  - A complete new text is never discarded. When the file is missing, or still as it was when the save began, the new text
    becomes the file, without a question. When somebody else has changed the file since, the user decides (FILECMD-043).
  - A temporary file that is not complete, because the power failed while it was being written, does not take the file's
    place, since it would damage it. It is not deleted either, and the Output window names it (decision).
  - When Rustide's own settings file is missing and only an incomplete temporary file lies beside it, the name of that file
    decides. If there was no settings file before, there are no settings, and saving them works. If there was one, reading
    and saving both fail, nothing is changed, and the message names the full path of the temporary file (decision).
  - A save that is just running, also in another Rustide, is not disturbed, although it looks the same for a moment.
  - Of several such files for one file the newest is finished first; an older one with another text is for the user to
    decide (FILECMD-043).
  - The pane "Files" of the Output window names each file whose save was finished, and the state `files.unfinished-saves`
    lists them as `{ path, temporaryPath, result }`, where `result` is `finished`, `incomplete`, `changed`,
    `stillRunning` or `failed`. A save that cannot be finished, for example because the file is protected against writing,
    has `failed`: both files stay, and the pane "Files" gives the reason (decision). Finding them must not hold up the opening of a large
    solution, nor the user interface (AGENTS.md rule 24).
- **FILECMD-044** — **Where the temporary file is** (operator, 2026-12-20): in the folder `.rt/saves` beside the open solution, so
  that neither Git nor other programs that watch the solution's folders get to see it
  ([solution-folder-state.md](solution-folder-state.md), SOLSTATE-010). The rest is decision, 2026-12-20:
  - That holds for every file whose real place, after following links, is in the solution's folder or below it, as it is for
    documents, project files and the solution file, and also for Replace in Files.
  - The temporary file is beside the file that is saved when there is no `.rt` to use: without an open solution, for a file
    elsewhere, such as Rustide's settings or a linked file, when the file is on another drive than `.rt`, and when `.rt`
    cannot be written or is a link. Everything in FILECMD-042 holds there too, and GITBASE-099 keeps it out of Git.
  - In `.rt/saves` the name or the folders below it also tell where the file is, relative to the solution's folder, however
    deep it is and however long its name is.
  - A new file has the access rights that it would have got in its own folder.
  - When a solution is opened, the saves in `.rt/saves` are finished first, before anything is read; that is one folder, so
    it costs nothing noticeable. The folders of the solution are looked through for other ones in the background. A project
    file that is missing is not reported as missing before its own folder was looked at for such a save; that costs
    nothing as long as none is missing. When one that was read already is renewed in the background, it is loaded again
    like after any change from outside. When a
    single file is opened without a solution, the nearest `.rt/saves` above it is looked at too, for this file only.
  - **A solution from somebody else can bring such a folder.** A save is only finished when the file's real place is below
    the folder that has the `.rt`; an absolute path, one with "..", and one that leads out through a link are left alone
    and named in the pane "Files" as `failed`.
  - **No save is ever finished into `.git` or `.rt`**, at any depth and in any spelling that the operating system takes for
    these names, and none whose file itself has such a name. A repository cannot bring files in `.git`, but it can bring
    `.rt/saves`, and a hook or a setting put into `.git` that way would run a program. This holds for temporary files
    beside their file too.
  - The folder is made by the first save and stays; after a save there is nothing left in it.
- **FILECMD-043** — **The user decides between two versions** (operator, 2026-12-19). When a save was cut off and the file was
  changed since by something else, a dialog says so in our own words: which file, that its last save was not finished, and
  that the file has changed meanwhile. It **shows the two versions side by side**, the file as it is now and the text that was
  being saved, with the lines that differ marked, and the user picks one.
  - **Losing data is never the default** (operator). The dialog has no choice that is made by itself: Esc, closing it, or
    ending Rustide changes nothing, both versions stay, and it asks again when the solution is opened the next time
    (decision).
  - It is drawn by Rustide and follows the theme. The solution opens meanwhile with the file as it is now, and takes the
    chosen version over afterwards. Several such files come one after the other, with their number (decision).
  - Only the user can answer it, no agent, because one of the two versions is given up by it (ADR 0006; decision).
  - The rest is decision, 2026-12-20. It is a question of the one dialog (QUESTION-001), of the kind
    `files.choose-version`, for the user only, and comes by itself when QUESTION-040 allows it. Questions of this kind are
    not gathered into one list (QUESTION-041): each file has its own, with a line such as "File 2 of 3" above the question.
  - **Texts:** the title "Unfinished Save"; "Shelf.cs was being saved when Rustide was interrupted, and the file has been
    changed since. Which version do you want to keep?"; the headings "The file as it is now" and "The text that was being
    saved", each with its date and time; the buttons "Keep the File as It Is", "Use the Text That Was Being Saved" and
    "Decide Later". The last one is the default and the way out, so a key pressed too early loses nothing.
  - **The version that is not chosen goes to the recycle bin**, under a name that a person understands, such as "Shelf (not
    chosen).cs", and the note says so. At every moment both versions are on the disk until the chosen one is the file and
    the other one is in the recycle bin. When it cannot be put there, the chosen one still becomes the file, the other one
    stays where it was with its temporary name, and the pane "Files" names it; it does not ask again. Where there is no
    recycle bin at all, that is so too, and the note says it before. So nothing is ever deleted for good.
  - So that "Restore" of the recycle bin brings it back beside the file, it gets its readable name there for a moment and
    goes to the recycle bin from that place. When the name is taken, a number is added, as in "Shelf (not chosen 2).cs".
    If Rustide is cut off in that moment, it stays there (decision, 2026-12-20).
  - **Comparison:** whole lines, with a gap where the other side has none, so that equal lines are beside each other. Lines
    that differ have the theme's colors for added and removed lines and a sign at the edge. Both sides scroll together, and
    their text can be selected and copied, not changed. F8 and Shift+F8, and buttons for them, go to the next and the
    previous difference; it opens at the first one. When only the encoding, the byte order mark or the kind of line ends
    differs, the headings say so.
  - What is no text, or larger than the editor's limit for large files once it has one, is shown by its size, date and the
    reason. The comparison is computed in the background, and the buttons work before it is there.
  - When one of the two has changed while the dialog was open, nothing is done and it is shown anew with what is true now
    (QUESTION-022). When both are equal by then, the save counts as finished without a question. When the file is open with
    unsaved edits, the chosen version goes to the disk, and the document asks as after any change from outside.
  - Agents read in the state of the question which file it is and how many follow, and both texts, in parts, as far as they
    may read the file itself. Without a window nothing is asked, and `files.unfinished-saves` goes on saying `changed`.

### Close

- **FILECMD-046** — **File > Close** closes the active document exactly as the close button of its tab does, with the same
  question about unsaved changes (EDITOR-081, EDITOR-121) (decision, 2026-12-25). It is enabled while a document is active.
  Ctrl+F4 stays the shortcut of the same action for documents, and the row shows none (operator's capture of the menu).

### Save As

Everything here is decision, 2026-12-25, where nothing else is said.

- **FILECMD-047** — **File > Save As...** asks for a file with the operating system's own save dialog and writes the active
  document there. It is enabled while a document is active; for a document without a text, such as a window in a tab, it
  fails and says so. The dialog suggests the document's name and starts in the folder of its file. For a document without
  a file that is the folder of the open solution, or the user's own folder when none is open. When the dialog is canceled,
  nothing changes and nothing is said. When it cannot be opened, the status bar says why.
- **FILECMD-048** — **What is written** is the text with its unsaved changes, in the encoding and with the line endings that
  the document has, as every save writes a file (FILECMD-037, FILECMD-038). **The old file stays as it was on the disk.** That
  a file exists already is asked by the system's dialog, so Rustide does not ask again; it is replaced by the new text. When
  the chosen file is the document's own, it is an ordinary save, with its question (OUTSIDE-040).
- **FILECMD-049** — **Afterwards the document is that of the new file**, in the same tab, at the same place, with its carets
  and with everything that can be undone:
  - the tab's name, color and tooltip, the window title and `shell.documents` say so, and it has no unsaved changes;
  - the ending of the new name decides the language: coloring, regions, completion and everything else of it;
  - changes from outside are looked for in the new file, and no longer in the old one;
  - its breakpoints are in the new file, at the same statements, and none are left in the old one, whose text they do not
    fit any more;
  - a copy of unsaved changes (RECOVER-001) is that of the new file;
  - places in lists that are in the old file, such as the results of a search, are where they are in the text on the disk.

  The new file is not added to a project by hand. A project whose files are found by a pattern finds it by itself: the tree
  shows it at once, as a file made in the Solution Explorer (FILEOP-012), and the language services know it as a part of its
  project before the document is that of the new file (FILEOP-192) (decision, 2026-12-26). What is selected in the tree
  stays selected. This also holds for a new document that gets its file (FILECMD-051), and when the file was written but
  the document could not become its own, since the file is there then.
- **FILECMD-050** — **What cannot be done** changes nothing, neither the document nor a file, and the status bar names the file
  and the reason: a file that is write-protected, a folder that is not there or may not be written to, and **a file that is open
  in another tab**, since two documents would be about one file then. The document stays that of its old file, with its changes.
  Only what the coding conventions had done to its text by then stays, as one step for Undo (CONVENTION-045).
- **FILECMD-051** — **A new document without a file** is saved through the same dialog (FILECMD-036) by Save, by Save All, and by
  "Save" in the questions before a document, the solution or Rustide closes. Several come one dialog after the other, after the
  documents that have a file. Canceling the dialog cancels the closing: everything that is still open stays open, and what
  was saved before stays saved. Builds leave such a document alone (BUILD-020).
- **FILECMD-052** — **Agents never get the dialog.** `file.save-as` takes the parameter `path`, an absolute path; an agent that
  leaves it out is refused.
  - The path has to be in a folder that the agent may use, as for saving (MCPOPTIONS-054, MCPOPTIONS-059), and so does the
    document's own file. A new document of the user without a file is not the agent's to save.
  - **Writing over a file that is there** needs Delete Files, as "Save My Version" does (OUTSIDE-102). Without it the save is
    refused and the file stays as it is, also when it appears only while Rustide is about to write. A path that is given
    without the dialog by the user is refused in the same way, since nobody was asked.
  - **However the path is spelled** (decision, 2026-12-25): what counts is where it leads, through links, parent segments and
    other spellings of a name. A path that leads outside is refused with the same words whatever is there (MCPOPTIONS-062). On
    Windows a name that is that of no ordinary file is refused, and the document keeps its changes: one that Windows keeps
    for a device, or one that names a part of a file behind a colon. On other systems these are ordinary names, and a colon
    is a letter like any other.
  - **It is asked again right before the writing** (decision, 2026-12-25) whether MCP and the permissions are still on, and
    whether the path still leads into a folder of the agent. If not, nothing is written, the document stays that of its old
    file, and the status bar names the file and the reason. When MCP itself was switched off, that is the reason, and no
    permission is named, also when a file is there that would be replaced (MCPOPTIONS-043). A save whose
    agent has ended its connection meanwhile keeps the limits of the agent.
  - **What is written counts as written by an agent** as MCPOPTIONS-061 says.
  - The answer is "started", and how it ended is read as state (FILECMD-045).
  - Save, Save All and the questions leave a new document without a file unsaved for an agent, and say so.

- **FILECMD-053** — **What a person cannot open and an agent reads** (decision, 2026-12-26), as FILEOP-217 has it for new
  items. When a person opens a file that is outside the agent's folders and no editor in Rustide can show it, or its path leads
  nowhere, the status bar names it to the person. An agent reads "The file could not be opened." or "The file could not be
  found." there. For a file in its folders it reads what the person reads. When a person's Save or Save As fails for a file
  outside the agent's folders (FILECMD-035, FILECMD-050), the agent reads "The file could not be saved." in the same way.
  So it is when files are saved before a build, a start or a test run, whoever asked for it, and one of them cannot be: the status
  bar, the output, `build.status` and every other state of what was asked for name no file outside the agent's folders to it, and
  say "A file could not be saved." with their usual words around it. If files in its folders could not be saved either, those are
  named with their reasons, and "Another file could not be saved." or "Other files could not be saved." follows. The folders of
  whoever reads count, at the moment of reading, so that what an agent has read once can be withheld later. A file in a folder
  that is closed to agents (MCPOPTIONS-054) counts as outside, also in the solution's folder.

### Automation

- **FILECMD-040** — All four commands, and opening and closing the New Project list, also work headless and through MCP
  (AGENTS.md rules 22, 61 and 62; not an observation). Open File also takes a path, so that an agent needs no picker.
  A save command run while disabled gets a result saying it did not run (AGENTS.md rule 30, as NAVHIST-033). Saving
  finishes after the command returns (FILECMD-037), so its outcome is read as state: the open documents' state tells
  which still have unsaved changes, and the status bar's state carries the message about a file that could not be
  written (FILECMD-035).
- **FILECMD-045** — **An agent is never told that a save is complete when that is not known** (AGENTS.md rule 30; decision,
  2026-12-25). Save Selected Items, Save All and the save command of the peek view (PEEK-028) answer an agent with "started"
  and a number as soon as there is something to write, and with "completed" only when nothing has to be saved. A file that
  the agent may not save is named in the result, as before (MCPOPTIONS-054).
  - How it ended is read as state: `shell.documents` tells which documents still have unsaved changes, `shell.status-bar`
    has the message that all is saved or what could not be written and why (FILECMD-035), and `shell.question` has the
    question that is asked when another program has changed a file (OUTSIDE-041); nothing is written to that file before
    the answer. The number only tells one save from another.
  - The descriptions of these commands say so, so that an agent learns there where to look. The answer to a question is
    completed once it is taken; the description of `window.answer-question` says that saving goes on afterwards.
  - For people nothing changes: they see the same as before.
- **FILECMD-041** — The toolbar's state lists the four buttons with their command, tooltip, whether each is enabled and
  `isImplemented` (NOTDONE-006), and the New Project list's rows. The File menu's state carries the Save row's current
  label (FILECMD-025) (AGENTS.md rule 61; not an observation).

## Icons

Rustide draws its own glyphs (AGENTS.md rule 16). The metaphor and colors may match; the drawing must be our own and
SHOULD differ in its details. All are 16 px glyphs, exported at every supported scale.

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| New Project | Two overlapping window outlines in two grays, and a gold eight-ray star burst at the upper left. | Our own overlapping windows and star, for example with a title line in the front window and a four-point star. |
| Open File | An open gold folder with a muted tan front, and a blue arrow bending right above it. | Our own open folder and arrow, with its own proportions. |
| Save Selected Items | A blue outlined floppy disk with a cut upper right corner, a shutter at the top and a label at the bottom. | Our own floppy disk, for example with a different shutter and label. |
| Save All | A smaller floppy disk, with the top and right edge of a second one behind it. | Our own Save disk, doubled. |
| Disabled Save Selected Items and Save All | The same drawing in dark grays (THEMEDARK-113; capture for the single disk, inferred for Save All). | As the toolbar's other disabled glyphs are made. |

The File menu rows "Save Customer.cs" and "Save All" show floppy disks too (MENUBAR-020) and use the same drawings. The
menu's "File..." row shows a plain open folder without the arrow (MENUBAR-022).

## Measurements

Sizes are image pixels at 100% display scaling (inferred). Colors are in `dark.md`.

| Item | Value | How measured |
|---|---|---|
| Separator before the group | 1 px at x 80, y 36–55 | pixel column |
| New Project button | x 85–119 (35 px), y 34–57 | border of the open button |
| New Project glyph | x 89–104, y 38–53 (16 × 16 px) | pixel extents |
| New Project drop-down arrow | 6 × 3 px, x 111–116, y 45–47 | pixel extents |
| Open File button | x 120–141 (22 px) | from the button pitch |
| Open File glyph | x 124–137, y 38–51 (14 × 14 px) | pixel extents |
| Save Selected Items button | x 142–163 (22 px) | from the button pitch |
| Save Selected Items glyph | x 146–159, y 39–52 (14 × 14 px) | pixel extents |
| Save All button | x 164–185 (22 px) | from the button pitch |
| Save All glyph | x 168–181, y 39–52 (14 × 14 px); the front disk is 12 × 12 px at its lower left | pixel extents |
| Separator after the group | 1 px at x 189, y 36–55 | pixel column |
| New Project list | x 86–320 (235 px), y 57–84 (28 px), including the 1 px border; one 22 px row | pixel row and column |
| New Project list row | icon 7 px, label 35 px from the left border; shortcut 38 px after the label; right border 20 px after the shortcut, as in the menus (MENUBAR-010, MENUBAR-011) | glyph extents |

## Edge cases

- **No solution and no document open**: New Project and Open File are enabled; both save buttons are disabled
  (inferred). *Revised (observed 2026-12-24)*: Save All is enabled (FILECMD-031).
- **Only background documents changed**: Save Selected Items follows FILECMD-023 and does not save them; Save All does.
- **Solution Explorer focused with nothing selected**: the command applies to nothing and is disabled (inferred).
- **A changed file is selected in Solution Explorer while another changed document is active**: with the focus in
  Solution Explorer, Ctrl+S saves the selected file only (FILECMD-020, inferred).

## Out of scope

- The New Project dialog, specified in [new-project.md](new-project.md), and the contents of the File > New submenu.
- Saving automatically, and formatting on save.
- Choosing another encoding in the dialog of Save As.
- The save prompt on closing (EDITOR-121).
- The toolbar's other groups.

## Open questions

1. *Answered (operator, 2026-12-18):* the tooltip names the file, such as "Save Customer.cs (Ctrl+S)" (FILECMD-004).
2. *Answered (operator, 2026-12-18):* with the project or the solution selected, the changed files in it are saved too
   (FILECMD-022).
