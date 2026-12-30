# Changes made outside Rustide

Observed in: Visual Studio 2022 (version not recorded), Windows, for three captured options and, where a requirement
says "observed", in use with our own sample solution in a Git repository; everything else comes from public
documentation and decisions
Observer: agent session, 2026-12-18
Sources: two operator-provided captures of the options window (not kept in the repository), the pages Environment >
Documents and Projects and Solutions > General;
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2019/ide/reference/documents-environment-options-dialog-box
(what the options of the first page do);
https://learn.microsoft.com/en-us/archive/blogs/zainnab/detect-when-a-file-is-changed-outside-the-environment (2010, an
older version);
https://learn.microsoft.com/en-us/visualstudio/msbuild/visual-studio-integration-msbuild (page dated 2026-10-20: project
files changed while loaded);
https://github.com/dotnet/project-system/blob/main/docs/feature-comparison.md (MIT; what the project system of
SDK-style projects does by itself);
https://learn.microsoft.com/en-us/dotnet/core/project-sdk/overview (page dated 2026-07-01: which files belong to a
project);
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2010/0ebzhwsk(v=vs.100) (files added on
disk to a project that lists its files)

## Summary

Files change under an open IDE all the time: another editor saves one, a formatter runs, an agent edits files in a
terminal, Git switches the branch and replaces thousands at once. Rustide follows by itself. Documents without unsaved
edits show the new text at once, the tree shows the new files, and projects are read again. Only where the user's own
unsaved edits are at stake does it ask, and it never loses an edit silently. This spec covers open documents, saving,
write-protected files, the solution's own files and the tree, whoever made the change, Git run by Rustide included.

Each requirement names its **stage** in brackets after its id, and its source: **capture**, **observed** (seen in the
product in use), **public documentation**, **operator**, **inferred** or **decision** (a choice of this project).

Words used below: a document's **base** is the content of its file that Rustide last read or wrote for it. A document
**has unsaved edits** when its history does not stand at its save point (UNDOREDO-038). An **outside change** makes the
file differ from the base and was not made by saving the document.

## Stages

| Stage | Name | What the user gets | Needs |
|---|---|---|---|
| 1 | Open documents follow | documents without unsaved edits show what is on disk; the others are safe, and saving asks before it overwrites | the question dialog, stage 1 |
| 2 | Asked at the right time | the question about unsaved edits comes by itself; deleted and renamed files; write-protected files | the question dialog, stage 2 |
| 3 | The tree and the projects follow | files that appear and go, project and solution files | |
| 4 | Options | the choices of OUTSIDE-090 on their page of the options window | that page's spec |

Stages 1 and 2 are what stage 2 of the Git specs waits for (GITBASE-052). Stage 3 does not need them.

## Requirements

### Noticing

- **OUTSIDE-001** (stage 1) — **One watcher for all of Rustide.** Documents, the tree, the projects and Git learn of
  changes on disk from one service (AGENTS.md rule 58). It watches the solution's folder, the repository's folder
  (GITBASE-011), the folders of the solution's projects and solution items, and those of open documents that lie
  elsewhere (decision). A folder that lies inside another one it watches is not watched a second time, because Windows
  refuses to rename a folder that has a watched one somewhere below it (measured, 2026-12-18; OUTSIDE-007).
- **OUTSIDE-002** (stage 1) — **Checked again** when a document is activated, before it is saved, and, for all open
  documents, when the main window becomes active: Rustide compares the file's time and size with those of the base and
  reads it only if they differ. So a change is found also where the system reports none, as on some network drives
  (decision).
- **OUTSIDE-003** (stage 1) — When the operating system reports that it lost changes, because there were too many at
  once, everything watched is compared again in the background instead of missing some (decision, as GITBASE-017).
- **OUTSIDE-004** (stage 1) — **Content counts, not time.** A file whose time changed but whose content equals the base
  has not changed: nothing happens, and nobody is asked. What Rustide itself writes is no outside change (decision).
- **OUTSIDE-005** (stage 1) — **Not halfway.** A file is read once it has stayed the same for 0.2 seconds, and at the
  latest two seconds after the first change. A file that was deleted counts as gone only when it is still missing after
  one second, because many programs save by deleting the old file and renaming a new one. A file that cannot be read
  because the other program holds it is tried again for two seconds, then at the next change or activation (decision).
- **OUTSIDE-006** (stage 1) — Rustide never keeps another program from writing, renaming or deleting a file because it
  has the file open or is reading it (decision).
- **OUTSIDE-007** (stage 1) — **Everything inside the solution's folder can be renamed, moved and deleted by any program
  while the solution is open**, files and folders alike, also a folder that holds projects or open documents, and Rustide
  follows (operator, 2026-12-18). So nothing of Rustide stays in the way: no watched folder below another one, no file
  kept open, and no process that keeps running with its working directory in there, such as the language host (decision).
  Only the folders above the solution's, and above the repository's when that is larger, cannot be renamed on Windows
  while they are watched. The product is stricter: with it open, the folder above the solution's, the solution's own
  folder and a folder that holds project folders could not be renamed, while a project's folder and the folders inside a
  project could (observed).

### A document without unsaved edits

- **OUTSIDE-010** (stage 1) — **It shows the new text by itself**, without a question or message (public documentation;
  capture: "Reload modified files unless there are unsaved changes" is on). It does so also while Rustide is not the
  active window (decision; the product shows it after about one second while it is active, and otherwise only when its
  window is activated again, observed). The tab gets no "*", since the text is what is on disk (observed).
- **OUTSIDE-011** (stage 1) — **Only what differs is replaced.** The new text is compared with the old one in the
  background, and the differences are applied to the document as edits. So everything that stands on unchanged text
  stays where it is: the carets and selections, collapsed regions, the places of the navigation history (NAVHIST-023),
  and, later, breakpoints and bookmarks (decision). A place exactly where text is inserted goes along with the text
  behind it when it is at the start of a line, so lines added above push it down. Everywhere else, and at the end of the
  file, it stays with the text before it (decision, 2026-12-19).
- **OUTSIDE-012** (stage 1) — **The caret** inside replaced text goes to the same line and column of the new text, or as
  near as it gets. **The view** does not scroll: the first visible line that still exists stays at its place on the
  screen. If none does, the line number counts (decision; the product does the same, also with lines added above the
  view, observed).
- **OUTSIDE-013** (stage 1) — **It is one step of the document's history**, called "Load from Disk" in the list of steps
  (UNDOREDO-030). Undo brings the text from before back, as an unsaved change with its "*"; Redo goes to the loaded text
  again (decision; observed in the product too, but there every load is a step of its own; GITCHANGES-063 says the same
  for Undo Changes). Like every new edit it ends what could be redone
  (UNDOREDO-013). Several loads in a row with no edit between them are one step, so that a file that is written every
  second does not fill the history.
- **OUTSIDE-014** (stage 1) — **The save point** is then the loaded text: the document counts as saved there
  (decision; it adds to UNDOREDO-038).
- **OUTSIDE-015** (stage 1) — Loading is no jump for the navigation history and never takes the focus, activates a tab
  or closes a question, menu or list. Only two lists close: the completion list when the loaded change touches the text
  it belongs to, and the list of steps of Undo or Redo of this document, because its steps are no longer right (decision).
- **OUTSIDE-016** (stage 1) — The file's encoding and kind of line breaks are taken from the disk with the text, and
  undoing the step brings the old ones back (decision).
- **OUTSIDE-017** (stage 1) — **A file that cannot be shown any more**, because it now holds no text or is too large for
  memory, leaves the document as it was. It then counts as a file whose versions differ (OUTSIDE-022), and the status
  bar names the file and the reason (decision).

### A document with unsaved edits

- **OUTSIDE-020** (stage 2) — **Nothing is replaced, and Rustide asks** which version to keep (public documentation: a
  message; the option of OUTSIDE-010 does not cover such files). The question is the dialog of
  [question-dialog.md](question-dialog.md) (decision for everything in the table; the product's message names one file
  with its path, asks whether to load it and lose the edits, and has Yes, Yes to All, No and No to All, with No as the
  default, observed):

  | Part | Text |
  |---|---|
  | Title | "Files Changed on Disk" |
  | Question | "Another program changed this file, and you have unsaved edits in it. Which version do you want to keep?", or "Another program changed these files, and you have unsaved edits in them. Which versions do you want to keep?" |
  | List | the files, each with its folder |
  | Note | "If you load the files from disk, Undo brings your edits back as long as the files stay open." |
  | Buttons | "Load from Disk" and "Keep My Edits", the default and the way out |

- **OUTSIDE-021** (stage 2) — **When it comes.** Rustide asks by itself, so it waits as QUESTION-040 says, until the
  main window, or that of a floating document, is active and the user is not typing. One question lists all files that wait (QUESTION-041). Files of tabs
  in the background are in it too, so that the user decides once and not at every tab (decision). The product asks at
  once, even between two keystrokes, with one message after the other, the active document first (observed).
- **OUTSIDE-022** (stage 1) — **Until it is decided**, the document stays as it is, with its "*", and can be edited
  further. Its versions **differ**: `shell.documents` says so (OUTSIDE-100), and saving it asks (OUTSIDE-040). In stage
  1, before the question exists, every such document is left like this, and the status bar says "Customer.cs was
  changed by another program. Your unsaved edits are kept." (decision).
  - A document without unsaved edits gets there too while loading by itself is switched off (OUTSIDE-090). The status bar
    then says "Customer.cs was changed by another program. Rustide still shows the earlier version."
  - If the user undoes the edits until the document stands at its save point, the versions go on differing and nothing is
    loaded at that moment, because that would take away the edits that Redo can still bring back. The next outside
    change is loaded (decisions, 2026-12-19).
- **OUTSIDE-023** (stage 1, wherever the question of OUTSIDE-020 is asked) — **Keep My Edits** leaves the document alone, and the user has decided: the version on disk
  is the new base, and the next save writes over it without asking again. Only a later outside change asks again
  (decision; the product asks a second time when the file is saved, with No as the default, and No then opens Save As,
  observed). **When an agent gives this answer, it only closes the question**: the versions go on differing, and saving
  asks. Otherwise an agent could replace the other program's version without the permission that "Save My Version" needs
  (decision, 2026-12-19).
- **OUTSIDE-024** (stage 1, as OUTSIDE-023) — **Load from Disk** replaces the text as OUTSIDE-011 to OUTSIDE-016 say. The edits are not
  lost for good: the step before holds them, and Undo brings them back (decision; observed in the product too). It is
  the only answer that takes edits out of the document. Given while documents are being closed or Rustide exits, it loads
  them, and closing goes on, since nothing is unsaved then; if one cannot be loaded (OUTSIDE-017), closing stops
  (decision, 2026-12-19). A build, a start or a Git command that waits for the answer goes on in the same way: its files
  are on disk, as the other program wrote them. The newest version is loaded, also when the file changed again while the
  question was open, because the version on disk is what was asked for. A file that was deleted meanwhile cannot be
  loaded: the document keeps its edits, the status bar says so, and nothing that waited goes on (decisions, 2026-12-25).
- **OUTSIDE-025** (stage 1) — **The same text on both sides.** If the document's text, unsaved edits included, equals
  the new content of the file, nobody is asked: the document counts as saved and loses its "*" (decision).
- **OUTSIDE-026** (stage 1) — If the user types while the new text is being read, the document has unsaved edits and is
  treated so; a result computed for an older version of the text is never applied over the typing (AGENTS.md rule 25).

### Deleted and renamed files

- **OUTSIDE-030** (stage 2) — **The file is gone.** Its document stays open with its whole text and counts as changed,
  with its "*", also without unsaved edits, because the document now holds the only copy (decision, as GITBASE-052). The
  product instead closes the tab without a question, even when the document has unsaved edits, which are then lost, and
  does not open it again when the file comes back (observed in an SDK-style project). Rustide does not copy that.
  The status bar says "Customer.cs no longer exists on disk. Save it to write it again." (decision). No question is
  asked. In stage 1 the document keeps its text and its `diskState`, and saving writes the file again without asking.
- **OUTSIDE-031** (stage 1) — **Saving** such a document writes the file again, with its folders if they are gone too, and
  asks nothing, because nothing is replaced.
  Closing it shows the save prompt like any changed document, so that the text is not lost by accident (decision).
- **OUTSIDE-032** (stage 2) — **The file comes back.** With the content of the base, the document is what it was before,
  as after switching to another branch and back. With another content it is an ordinary outside change: the document
  follows, or Rustide asks if it has unsaved edits (decision).
- **OUTSIDE-033** (stage 2) — **Renamed or moved by another program.** When the system reports the old and the new name
  together, the old file is still missing after the second of OUTSIDE-005 and the new one has the content of the base,
  the document goes along: it has the new path and name, and keeps its edits, history, tab and places (NAVHIST-038). The
  same holds for all documents below a renamed folder. In every other case a rename is a file that is gone and another
  that appeared (decision; the product closes the tabs of a renamed folder's files, observed).
- **OUTSIDE-034** (stage 2) — A name that changes only in its letter case, on a system where that is the same file,
  changes the document's name and nothing else (decision).

### Saving

- **OUTSIDE-040** (stage 1) — **Rustide looks before it writes.** If the file on disk is not the base, because
  another program changed it and the user has not decided about that version (OUTSIDE-023), nothing is written and
  Rustide asks (decision):

  | Part | Text |
  |---|---|
  | Title | "Save Changed Files" |
  | Question | "Another program changed this file after you opened or last saved it. Saving replaces that version with yours, and it cannot be brought back.", or "Another program changed these files after you opened or last saved them. Saving replaces those versions with yours, and they cannot be brought back." |
  | List | the files, each with its folder |
  | Buttons | "Save My Version", "Load from Disk" (OUTSIDE-024) and "Cancel", the default and the way out |

  Every way of saving looks and asks like this: the save commands, closing, exiting, building, starting and Git commands.
  What decides is what the file holds, not when it was written. Other line breaks, another signature at its start or
  another encoding are another version, although the text reads the same, because saving would undo them; a file that was
  written again with the same content is still the base. A file that holds exactly what saving would write is not
  written, and the document counts as saved (OUTSIDE-025). A changed file that cannot be read, or a folder in its place,
  is no reason to ask: nothing is written, whatever saved first does not go on, the edits stay, and the status bar names
  the file and the reason (decisions, 2026-12-25).
- **OUTSIDE-041** (stage 1) — **Several files at once**, as with Save All: the files without this conflict are saved
  first, then one question covers the others (decision). When saving was part of closing or exiting, Cancel also stops
  that, and the documents stay open. It is the same when a build or a Git command saves the documents first: it starts
  only after the question was answered, and Cancel means that it does not start (decision, 2026-12-19). Until the answer
  nothing of it has begun. After Cancel a build has the state of one that could not begin (BUILD-070) (decision,
  2026-12-25).
- **OUTSIDE-042** (stage 1) — The check and the write follow each other directly, and the new file takes the old one's
  place in one step. A change in the instant between them cannot be ruled out (decision).
- **OUTSIDE-046** (stage 1) — **"Save My Version" is an answer about the versions that were on disk when Rustide asked.**
  A file that changed again before the answer is not replaced, and Rustide asks again, about the files that changed again
  only; the others are saved. A file that was deleted meanwhile is written again (OUTSIDE-031). While the question is
  open, another command that would save such a file writes nothing over it and leaves the question as it is (decisions,
  2026-12-25).
- **OUTSIDE-043** (stage 2) — **Write-protected files can be edited**, and the user is told when saving (capture: "Allow
  editing of read-only files; warn when attempting to save" is on). The first edit says in the status bar "Customer.cs
  is write-protected on disk." (decision). Saving asks (decision; the product opens Save As at once, observed):

  | Part | Text |
  |---|---|
  | Title | "Save Write-Protected Files" |
  | Question | "This file is write-protected. Do you want to remove the protection and save it?" (for several: "These files are", "them") |
  | List | the files, each with its folder |
  | Buttons | "Remove Protection and Save", "Save As...", which is there for a single file and does what FILECMD-047 says, and "Cancel", the default and the way out |

- **OUTSIDE-044** (stage 2) — If the protection cannot be removed, or the file belongs to someone else, the save fails
  as FILECMD-035 says: the edits stay, and the status bar names the file and the reason. Only the write-protection mark
  of the file is taken away, never access rules of the system (decision). When a file becomes write-protected or loses
  the protection, nothing else changes.
- **OUTSIDE-045** (stage 2) — **A write-protected file is marked**: its tab has a small padlock after the name, and the
  window title "[Read Only]" after it (observed). In a Git repository the product also asks at the first keystroke
  whether to remove the protection, with OK as the default; Cancel leaves the text as it was and the next keystroke asks
  again (observed). Rustide does not ask there, as OUTSIDE-043 says; open question 12.

### Many files at once

- **OUTSIDE-050** (stage 1) — **A branch switch with thousands of files** is handled together: changes that arrive
  close to each other are collected, and a file that changed several times is read once (decision). Only files with an
  open document are read for the documents; closed ones are not.
- **OUTSIDE-051** (stage 1) — **In which order.** The documents on screen come first, then the other open ones. A
  document that is activated before its turn is taken next, so the user never looks at an old text longer than needed
  (decision).
- **OUTSIDE-052** (stage 2) — Files that Git, run by Rustide, is going to replace were asked about before (GITBASE-051).
  Whatever it changes after that is treated like any outside change, with at most one question after the operation has
  ended, not one while it runs (decision).
- **OUTSIDE-053** (stage 1) — **Typing is never slowed down.** Watching, reading, comparing and evaluating run away from
  the UI thread, which only takes over finished edits, in each frame one document and then more until 4 milliseconds
  have passed (AGENTS.md rule 24). Targets
  for `perf/budgets.toml` (decision; none was measured on the product):

  | What | Target |
  |---|---|
  | Keystroke to painted frame while 10,000 files of the solution change | within 16 ms, as always |
  | From another program's save to the new text of the visible document | 0.5 seconds, the pause of OUTSIDE-005 included |
  | 100 open documents that all changed, until the last one is up to date | 2 seconds |
  | UI thread work for a new tree of 100,000 rows | within one frame |
  | From a new file on disk to its row in the tree, one project | 2 seconds |

### The tree follows

- **OUTSIDE-060** (stage 3) — **SDK-style projects show what is on disk** (public documentation: the tree is refreshed
  to reflect the file system). A file that appears in the project's folder and matches the project's patterns gets its
  row, one that goes loses it, without a question (public documentation for the patterns; observed: new, renamed and
  deleted files and folders show within 0.2 to 0.4 seconds). A new folder without any file gets no row until a file is
  in it (observed). Which files belong to the
  project is always the project evaluation's answer, never a guess of the tree (decision).
- **OUTSIDE-061** (stage 3) — **Projects that list their files** show the files they list. A new file on disk does not
  join them (public documentation); it only shows with Show All Files (SETOOL-008). A listed file that is missing on
  disk keeps its row, marked with a small warning triangle and dimmer text (THEMEDARK-282); opening it says in the
  status bar that the file does not exist (decision; the product draws a dotted file outline
  with a small red cross, keeps the text as it is, shows a red cross as the Git mark, and does nothing on a double
  click, observed). The same holds for solution items and for files that an SDK-style project names one by one.
- **OUTSIDE-062** (stage 3) — **Nothing jumps.** Rows are added and removed in place: expanded nodes stay expanded, the
  selection stays, and the rows on screen keep their place as far as possible. If the selected item goes, its next
  sibling is selected, else the previous one, else its parent, without opening anything (observed for the kept
  selection and the next sibling, decision for the rest). A file that is
  replaced keeps its node and what is expanded under it. In detail (decision, 2026-12-26):
  - Siblings that went at the same time are passed over. When the parent is gone too, as a folder is whose last file went,
    the same rule holds for the parent, and so on up to the solution.
  - Nothing is expanded or collapsed for it: beside an item inside a collapsed node the selection stays inside that node.
  - It holds only for what is known to be gone. While the project of the selected item is not read yet, or could not be
    read, nothing is selected but the item is remembered, and it is selected again when it is back.
- **OUTSIDE-063** (stage 3) — A rename on disk is a row that goes and one that comes. If the system reported both names
  together, the node keeps its selection and expansion under the new name (decision; in the product a renamed folder is
  collapsed afterwards and the selection moves to its next sibling, observed).
- **OUTSIDE-064** (stage 3) — While a search or the pending changes filter (SETOOL-011) is shown, its rows follow in
  the same way, also when only the state of the files in Git has changed: an item that is no longer among its rows
  counts as gone there (decision; for the filter 2026-12-26). While a name is being edited in the tree (FILEOP-070),
  rows change around it, and the edit goes on unless its item has gone.
- **OUTSIDE-065** (stage 3) — Changes in folders that no project shows, above all build output and package folders,
  cause no evaluation, and a build does not make the tree flicker (decision).
- **OUTSIDE-066** (stage 3) — **What a Git operation of Rustide adds and removes** (all of it a decision, 2026-12-26). The
  files that DIAG-016 names after an operation are compared with the projects, in the background, without reading the
  solution again:
  - A file that is on the disk and that a pattern of a project takes joins that project, one that is gone leaves it. The
    tree shows this at once, as the expected change of FILEOP-012, and only the projects that changed are read again. A
    file that a project names one by one stays, as OUTSIDE-061 says, and so does everything in a project without
    patterns. A file of which nobody can tell whether it is there, such as one on a drive that is gone, changes nothing.
  - The language services hear of the new source files as FILEOP-192 says. For the files that are gone DIAG-015 is enough.
  - **With more than 1,000 new source files** the whole solution is read again instead, by the language services too,
    because telling each of them takes longer then (measured, 2026-12-26: 0.1 seconds for 1,000 files and 22 for 10,000,
    where reading a small solution with these files again took 3). The tree shows the expected change at once all the
    same. Files that were only changed or removed, however many, never cause this.
  - While the solution loads the files wait, and they are compared once it is loaded. When a project was read again
    during the comparison, the files are compared once more.
  - Nobody has asked for this reading, so it is Rustide's own, whoever started the operation (MCPOPTIONS-065).
  - What another program does, Git in a terminal included, is noticed only in the folders of projects that show all their files
    (SETOOL-024; 2026-12-30), and there it only lets files join and leave projects. The watcher that comes later (OUTSIDE-001) hands
    its files over in the same way.

### Project and solution files

- **OUTSIDE-070** (stage 3) — **A project file changed on disk is read again without a question** (observed; public
  documentation: the project system of SDK-style projects reloads project files and the files they import by themselves.
  For older projects the product asks; Rustide treats all alike, decision). So are the files it imports, such as
  `Directory.Build.props` and `Directory.Packages.props`, for every project that uses them. Several changes within half
  a second make one evaluation per project.
  *How it is found, for the changes of a Git operation of Rustide* (decision, 2026-12-26):
  - The files that OUTSIDE-066 compares are also compared, in the background, with the files that each project was made
    from when it was last read, those included that were looked for and were not there. A project of which nobody knows
    these files, such as one that could not be read, is read again when its own file changed or one that a build takes by
    its name (MCPOPTIONS-061), other than the solution file and the files of the other projects.
  - Only these projects are evaluated, and then the language services load the solution again, once for all of them.
  - Nobody has asked for this reading, so it is Rustide's own (MCPOPTIONS-065). While the solution loads it waits.
  - Not yet so: changes by other programs, and saving such a file in an editor of Rustide, cause no reading
    (OUTSIDE-001). An `.editorconfig` file, `global.json` and `NuGet.config` count only when the solution is loaded again,
    unless a project names them itself. What such a file says about typing and saving counts at once (CONVENTION-060).
- **OUTSIDE-071** (stage 3) — **The old contents stay until the new ones are there.** The project's rows are then
  changed as OUTSIDE-062 says, and the language services get the new files and references. Open documents stay open,
  also when they no longer belong to the project (decision).
- **OUTSIDE-072** (stage 3) — **A project file that cannot be evaluated**, for example with conflict markers in it,
  keeps its last contents in the tree. Its node is marked like a project that failed to load, and the status bar says
  which file is wrong and why. It is tried again at the next change (decision).
  In detail (decision, 2026-12-26): the node has the text and the icon of SETREE-042 and counts as not loaded, but keeps
  its place, its key and the rows below it, and has no row that repeats its text. Commands that need the project as it is
  are refused as for one that failed to load. An evaluation that gives no answer at all, because the language host
  stopped, changes nothing.
  A file that a project imports and that is broken does not count as such a failure: the project is read without it, as
  when the solution is opened, and nothing says so yet.
- **OUTSIDE-073** (stage 3) — **The solution file** is read again in the same way, without a question: projects and
  solution folders appear, go or move, and all others keep their state (decision). The product asks "Reload" or
  "Ignore", with Reload as the default; it then opens the solution again: the tabs and the expanded nodes come back, the
  undo and navigation histories are gone, and the startup project is selected (observed). A solution file that cannot be
  read leaves the tree as it is, with a message in the status bar.
  In detail (decision, 2026-12-26):
  - Only the new projects are read, and those that the file builds as something else in the active configuration and
    platform now (BUILDCONFIG-024). The startup project and the active configuration and platform stay as long as the
    file still has them; else the ones that a solution opened for the first time would have take their place. A startup
    project that comes back is the startup project again, unless another one was chosen.
  - The configurations are those of the file, unless some were changed in Rustide and are not saved yet: these stay, and
    saving them goes by BUILDCONFIG-053.
  - The new projects are neither selected nor expanded.
- **OUTSIDE-074** (stage 3) — **A solution or project file that is gone**: the solution stays open as it was. The
  project is marked as failed, with the reason. Until the file is back, commands that would write it are refused with a
  message (decision).
- **OUTSIDE-075** (stage 3) — **An open document of such a file** is treated like any document. If it has unsaved edits,
  the tree still follows the file on disk, not the edits (decision, as GITBASE-012).
- **OUTSIDE-076** (stage 3) — When Rustide itself changes a project or solution file, it is read before and only written
  if it is still the version the change was computed for; else the change is computed again (decision). How it is
  changed is in [../solution-explorer/file-operations.md](../solution-explorer/file-operations.md) (FILEOP-090).

### Options

- **OUTSIDE-090** (each option in the stage that builds what it controls) — **The page Environment > Documents** of the product has these options about outside
  changes (capture, with the values seen): "Detect when file is changed outside the environment" (on), below it "Reload
  modified files unless there are unsaved changes" (on), and "Allow editing of read-only files; warn when attempting to
  save" (on). All three are on by default. Each is a setting that is built
  together with the behavior it controls, also while the page is missing (operator, 2026-12-18; AGENTS.md rule 57). The
  first two are `documents.detect-outside-changes` and `documents.load-changed-files` (decision).

### Automation

- **OUTSIDE-100** (stage 1) — **State.** Each document in `shell.documents` has `diskState`: `same`, `differs`
  (OUTSIDE-022) or, from stage 2 on, `missing` (OUTSIDE-030), and from stage 2 on `isWriteProtected`. The tree's rows
  say `isMissing` for a listed file that is not on disk (stage 3) (AGENTS.md rule 61).
- **OUTSIDE-101** (stage 1) — **Command `file.load-from-disk`**: loads the version on disk into an open document. It
  has no row in any menu that was seen, so it has none in Rustide either; people reach it through the command search
  when that exists (decision). With unsaved edits it asks first, with the question of OUTSIDE-020. Disabled while
  `diskState` is not `differs`.
- **OUTSIDE-102** (stages 1 and 2) — **What each command and answer needs** when an agent gives it (ADR 0006):

  | Command or answer | For an agent |
  |---|---|
  | `file.load-from-disk` with the optional `path` | harmless; its question's answers as below |
  | `file.save`, `file.save-all` | harmless; they can meet the questions of OUTSIDE-040 and OUTSIDE-043 |
  | `file.save-as` | harmless for a new file; over a file that is there: Delete Files (FILECMD-052) |
  | "Keep My Edits" (`keep`), "Cancel" | harmless, because `keep` decides nothing for an agent (OUTSIDE-023) |
  | "Load from Disk" (`load`), in every question | Discard Unsaved Work |
  | "Save My Version" (`save-mine`) | Delete Files: a file that exists is replaced by another |
  | "Remove Protection and Save" (`remove-protection`) | Delete Files |
  | "Save My Version" and "Load from Disk" in the question that comes before exiting | Exit Rustide too, because Rustide exits after them, whoever wanted to exit (QUESTION-062) |
  | "Save My Version" and "Load from Disk" in the question that comes before the solution closes or another one opens | Open Solutions too, whoever wanted that (RECENTSLN-012) |

  "Save My Version" to a question that lists a file which the agent may not change is refused as a whole, and the question
  stays open for the user (QUESTION-070, MCPOPTIONS-059) (decision, 2026-12-25). "Load from Disk" writes no file and does
  what OUTSIDE-105 says; what waited for the answer goes on only when every file was loaded.
- **OUTSIDE-105** (stage 1, wherever a question has the answer "Load from Disk") — **An agent's "Load from Disk" reaches
  only what the agent may change** (MCPOPTIONS-054, MCPOPTIONS-055, MCPOPTIONS-059; decision, 2026-12-23). The text is
  replaced on behalf of whoever gave the answer, also where that happens after the answer has returned. A document that
  the agent may not change, because its file is outside the folders the agent may use or in a folder that is closed to
  agents, stays exactly as it is, with its unsaved edits. The other documents of the question are loaded as OUTSIDE-024
  says. The agent is told which files were left alone and why: the status bar, whose text the result of the answer
  carries, names each of them with its path, then " was not loaded from disk: " and the sentence that an agent gets
  wherever it tries to change that file, such as the one of MCPOPTIONS-059 or of MCPOPTIONS-054, several of them
  separated by "; ". For the documents left alone the answer decides nothing, as an agent's "Keep My Edits"
  (OUTSIDE-023): the question is closed, their versions go on differing (OUTSIDE-100), saving asks (OUTSIDE-040), and
  the user decides.
- **OUTSIDE-103** (stage 1) — The kinds of question are `documents.changed-on-disk`, `documents.save-over-changes`, the
  same question before exiting as `documents.save-over-changes-before-exit` and before the solution closes as
  `documents.save-over-changes-before-closing-solution`, because its answers need more of an agent (OUTSIDE-102), and
  `documents.save-write-protected` (QUESTION-050). Without a window Rustide never asks the first by itself
  (QUESTION-043): an agent reads `diskState` and runs `file.load-from-disk` or saves.
- **OUTSIDE-104** (stage 1) — An agent's other programs, which edit files next to Rustide, are outside programs like any
  other. The folders an agent may use (AGENTS.md rule 63) do not limit what Rustide itself watches and reads for the
  user.

## Icons

| Icon | Rustide's drawing |
|---|---|
| A listed file that is missing | the file's icon with a small warning triangle of our own over its lower left corner, gold (THEMEDARK-282) |

## Measurements

None; no capture shows any of this. The times are decisions.

## Edge cases

- **The other program adds lines to the end of an open log file**: the lines appear; the view stays, also at the end of
  the text (decision; following the end is out of scope).
- **The change is only line breaks or the encoding**: the text looks the same and gets no step in the history, but what
  the bottom bar shows follows (decision).
- **The user has undone edits and could redo them** when the document is loaded again: those redo steps go, as with any
  edit (OUTSIDE-013).
- **The same file is open under two paths**: paths that differ only by `.`, `..`, the kind of slash or, where the disk
  makes no difference, upper and lower case are one document, whichever way the file was opened (decision, 2026-12-19). Through a
  link, both are the same document where the system can tell (inferred), from stage 2 on: where the path leads is found
  out in the background while the file is read, and when that file is open already, its document comes to the front and
  the new tab goes away again (decision, 2026-12-19).
- **A network drive goes away**: files that cannot be reached are not files that are gone. Documents stay as they are,
  and the status bar says that the folder cannot be reached (decision).
- **The folder of the solution is renamed or deleted**: as OUTSIDE-074 and OUTSIDE-030, for everything in it.
- **The computer wakes up, or Rustide was not active for days**: OUTSIDE-002 finds what changed.
- **An outside change arrives while the save prompt is open**: "Save" then meets OUTSIDE-040.
- **The completion list, a search or a build is running**: nothing is interrupted.
- **Settings files of Rustide** that are open as documents follow like any other; what is in force is ADR 0004's matter.

## Out of scope

- Merging the user's edits with the other program's, and comparing both versions before deciding. A "Compare" button
  joins the question once comparing files exists (GITLINK-010).
- Keeping unsaved text over an exit, and saving automatically. Over a crash it is kept
  ([recovering-unsaved-work.md](recovering-unsaved-work.md)).
- Following the end of a growing file.
- Folders opened without a solution.
- The look of projects that failed to load, and unloading and reloading projects by hand.

## Open questions

For the operator to decide:

1. After a file was loaded again from disk, Ctrl+Z brings the old text back as an unsaved change (OUTSIDE-013). Is that
   wanted? *Answered (operator, 2026-12-18):* yes, so that nothing can be lost.

For a session that may use the product, on our own sample solution, with a copy of it that can be thrown away:

2. Open Customer.cs, do not edit it, place the caret in the middle and scroll. In a terminal, replace one word near the
   top, without going back to the product. Does the text change at once or when the product's window becomes active?
   Where are the caret and the view? What do the Undo button and Ctrl+Z do? *Answered (observed, 2026-12-18):* when the
   window becomes active, or after about a second if it is (OUTSIDE-010); caret and view stay at their text
   (OUTSIDE-012); Undo is enabled and brings the old text back as an unsaved change (OUTSIDE-013).
3. Type a word in Customer.cs, do not save, change the file in a terminal, go back. Capture the message: title, buttons,
   default. Choose to keep, then press Ctrl+S: is there another message? Repeat and choose to reload, then press Ctrl+Z.
   *Answered (observed, 2026-12-18):* OUTSIDE-020, OUTSIDE-023 and OUTSIDE-024.
4. The same with three changed documents with unsaved edits at once: one message or three? Is there a button for all?
   *Answered (observed, 2026-12-18):* one message per document, with buttons for all (OUTSIDE-021).
5. With Customer.cs open and not edited, delete it in a terminal; then with an unsaved edit. What does the tab show?
   What do Ctrl+S and closing do? Put the file back: what changes? *Answered (observed, 2026-12-18):* the tab closes at
   once in both cases, without a question; nothing opens it again (OUTSIDE-030).
6. Add an empty line to `Sample.Library.csproj` in a terminal, then a new project folder to `SampleSolution.slnx` and to
   `SampleSolution.sln`. For each: is there a message, and are open documents still open afterwards? *Answered
   (observed, 2026-12-18, the `.slnx` on 2026-12-19):* OUTSIDE-070 and OUTSIDE-073; both solution files alike.
7. Make Customer.cs read-only in its properties, type a word, press Ctrl+S. Capture the message. *Answered (observed,
   2026-12-18):* OUTSIDE-043 and OUTSIDE-045.
8. In an older project that lists its files, rename a listed file on disk. Capture its row in the tree, and open it.
   *Answered (observed, 2026-12-19):* OUTSIDE-061.
9. Create `Order.cs` in the folder Models in a terminal: how long until it shows in the tree? Is the selection kept?
   Then delete it while it is selected: what is selected afterwards? *Answered (observed, 2026-12-18):* about 0.3
   seconds; the selection is kept; the next sibling (OUTSIDE-060, OUTSIDE-062).

10. An AI agent changes a project or solution file of the open solution. Should Rustide read it again by itself, although a
   solution can run commands? *Answered (operator, 2026-12-18):* no, it asks the person first, unless the permission
   Open Solutions is on; then it reads it again at once (ADR 0006).
11. With the sample solution open, rename the folder above the solution's folder in Explorer, then the solution's folder
    itself, then a project's folder inside it. Which of them does Windows refuse, and what does the product show then?
    Also create, rename and delete a file and a folder in a project: how soon does the tree follow? *Answered (observed,
    2026-12-18):* the folder above, the solution's folder and the folder `src` that holds the projects cannot be
    renamed; the folders of a project and everything in them can (OUTSIDE-007). The product shows no message. While the
    folder of a project is gone, its row stays and only its Git mark changes. The tree follows within 0.4 seconds
    (OUTSIDE-060).

For the operator to decide:

12. Should Rustide, like the product in a Git repository, ask at the first keystroke in a write-protected file whether
    to remove the protection? Default: no; it says so in the status bar and asks when saving (OUTSIDE-043).
