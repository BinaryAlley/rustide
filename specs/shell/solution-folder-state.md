# What Rustide remembers about a solution

Observed in: not operated for this spec; two captured options of the options window name the behavior
Observer: none; the coordinating session wrote it from the operator's decisions of 2026-12-19
Sources: the operator (2026-12-19; for the windows 2026-12-30); two operator-provided captures of the page Projects and Solutions > General (not kept in the
repository); [../options/pages/projects-and-solutions.md](../options/pages/projects-and-solutions.md)

## Summary

Whoever opens a solution again wants to go on where they stopped: the same files open, at the same place. Rustide keeps
what it remembers about a solution in a hidden folder named `.rt` beside it (operator, 2026-12-19). The records of
builds are there too ([../build/up-to-date.md](../build/up-to-date.md)). This spec covers the folder and what comes back
when a solution is opened. Settings for the whole IDE are not in it; they stay where ADR 0004 puts them.

Each requirement names its **stage** and its source: **operator**, **capture** or **decision** (a choice of this
project, 2026-12-19).

| Stage | What the user gets |
|---|---|
| 1 | the folder, and the open documents with their places |
| 2 | the windows as they were: the tree of the Solution Explorer, Git Changes, and which groups are closed; the active configuration and platform, once they can be chosen |

## Requirements

### The folder

- **SOLSTATE-001** (stage 1) — **`.rt` is beside the solution file** (operator). In it, each solution has a folder with the
  name of its file, extension included, because several can be in one folder (decision).
- **SOLSTATE-002** (stage 1) — It is **hidden**: by its name, and on Windows by the attribute as well (operator). Rustide
  does not show it in the Solution Explorer, not with Show All Files either, does not search it and takes no change in it
  for an outside change (decision). That holds for every folder with this name. A search of the "current directory"
  finds nothing while the active document is in one. Such files never count as something a project reads, also if a
  project takes in every file below its folder; otherwise each build would be a reason for the next one (decision).
- **SOLSTATE-003** (stage 1) — **It stays out of Git by itself.** It holds a file `.gitignore` that leaves out everything
  in the folder, itself included. Rustide never changes the user's own `.gitignore` for this (decision).
- **SOLSTATE-004** (stage 1) — It is created when there is something to remember, not by opening a solution and looking
  around (decision). What is in it can be deleted at any time, also while the solution is open: Rustide then starts
  afresh and reports no error. Everything a user would miss is elsewhere, with the exception of SOLSTATE-010.
- **SOLSTATE-005** (stage 1) — **Only what this computer wrote is believed.** A solution from somebody else can bring such a
  folder. It must not be able to open files of the user or to claim that a project needs no build. So every file in it is
  marked with a secret that only this user's Rustide on this computer has. Without the right mark it counts as not there,
  silently, and is written anew. The same holds for one that is damaged, cut off or from a version of Rustide that this
  one does not understand (decision). A whole file with a right mark counts also when it was copied from another window or
  another solution of the same user: it can only bring back what is there, and names that do not exist are passed over
  (decision, 2026-12-30).
- **SOLSTATE-006** (stage 1) — **Agents cannot reach it**, whatever their permissions: it is closed like Rustide's settings
  folder (MCPOPTIONS-054), and so is the secret (decision). That holds for every folder with the name `.rt`, whatever
  solution it belongs to, as for `.git`. The text of a file in it stays closed to them also while the user has it open
  as a document, and the refusal says that they can neither read nor change it (decision, 2026-12-19). What an unfinished
  save holds is shown to them only in the state of its question, and only when they may read its file (FILECMD-043).
  Which states and answers that concerns is in MCPOPTIONS-054.
- **SOLSTATE-007** (stage 1) — **Where Rustide may not write**, for example on a read-only drive, nothing is remembered.
  There is no message; the log says it once (decision).
- **SOLSTATE-009** (stage 1) — **Links are not followed.** A solution from somebody else could bring `.rt` as a link to
  another folder of the user, and Rustide would write and delete there. If the folder, or anything in it that Rustide
  wants to use, is a link, nothing is remembered, as in SOLSTATE-007 (decision).
- **SOLSTATE-008** (stage 1) — Files in it are replaced as a whole, in the background (AGENTS.md rule 24). When two
  Rustides have the same solution open, the one that writes last counts (decision). A lock file with something in it,
  for example from an archive, neither blocks anything nor is changed. A solution's folder that is gone is not created
  again (decision).

- **SOLSTATE-010** (stage 1) — **Saves that are under way are in `.rt/saves`** (operator, 2026-12-20; FILECMD-044), for all
  solutions in the folder together. It is the one thing in `.rt` that a user would miss: after a crash it can hold the
  only copy of a text. So Rustide itself never clears it away, and SOLSTATE-005 does not hold for it: what is in it is
  checked by its own length and checksum, and can only become a file of this solution's folder (decision).
- **SOLSTATE-011** (stage 2) — **The expressions of the Watch windows are in `watches.json`** (decision, 2026-12-29), each with its window, as
  [../debugger/variables.md](../debugger/variables.md) says (VARIABLES-090, VARIABLES-119, VARIABLES-129). They are written after each change. An entry that makes no sense and what is
  beyond the limits is left out, and the rest comes back.
- **SOLSTATE-012** (stage 1) — **What was chosen in the NuGet windows is in `packages.json`** (decision, 2026-12-29): the source, and whether versions
  before a release count, as [../packages/nuget-window.md](../packages/nuget-window.md) says (NUGET-007). All NuGet windows of a solution share it.
- **SOLSTATE-013** (stage 1) — **Bookmarks and their folders are in `bookmarks.json`** (decision, 2026-12-29), as
  [../editor/bookmarks.md](../editor/bookmarks.md) says (BOOKMARK-050, BOOKMARK-051): where they stand in the files on the disk, with
  paths inside the solution's folder relative to it. What makes no sense and what is beyond the limits is left out.
- **SOLSTATE-014** (stage 1) — **Which projects are unloaded is in `unloaded-projects.json`** (decision, 2026-12-30), as
  [../solution-explorer/context-menus.md](../solution-explorer/context-menus.md) says (SECTX-055): the paths of their files, with those inside
  the solution's folder relative to it. It is written after each change, and gone when every project is loaded. A path that is no
  project of the solution any more is passed over.
- **SOLSTATE-015** (stage 1) — **The projects that show all their files are in `all-files.json`** (decision, 2026-12-30; SETOOL-026), with paths
  relative to the solution's folder. What is no project of the solution any more is left out. An unloaded project keeps its entry, so its
  files are all shown again once it is loaded.
- **SOLSTATE-016** (stage 2) — **What the windows showed is in the folder `windows`** (decision, 2026-12-30), one file for each window that takes
  part, such as `windows/solution-explorer.json` (SOLSTATE-040 to SOLSTATE-046). So one that is damaged costs nothing but its own window.
- **SOLSTATE-019** (stage 1) — **Which `#region` blocks the user has expanded is in `regions.json`** (operator, 2026-12-30), for each file, as
  [../editor/text-editor.md](../editor/text-editor.md) says (EDITOR-151, EDITOR-152); with the setting off, those that the user has collapsed. The
  rest is a decision of 2026-12-30:
  - Everything that the user expands while the solution is open belongs to it, also in files outside its folder. Paths inside the folder are
    relative to it. A file that is renamed or moved in Rustide takes what is remembered along.
  - It is written after each change, and gone when nothing is remembered any more. A document that is opened waits until it was read, and is
    then right from the first drawing on. A document that was open before the solution stays as it is.
  - What the user does while it is still being read goes before what it says: a block that is collapsed again by then is not
    expanded because of it, and what it says about a file that is renamed meanwhile goes along to the new name.
  - Limits: 10,000 blocks in a file, 2,000 files and 8 MiB in all. When there is more, the files go whose blocks were changed the longest
    ago; of a file with more, the blocks further down are left out. What makes no sense in the file is left out, and the rest counts.
  - It holds names of blocks and no other text of a file.
  - When an agent opened the solution, blocks start as in a file that was never seen, and nothing about them is written, as for the windows
    of SOLSTATE-040.

### Open documents

- **SOLSTATE-020** (stage 1) — **Opening a solution opens the documents again that were open when it was closed**
  (operator; capture): in the same order, pinned ones pinned, with the same one active. Where the tab of a newly opened
  document goes (DOCWELL-004) does not change that order. The focus is in the active one, unless the user has put it
  elsewhere meanwhile (decision).
- **SOLSTATE-021** (stage 1) — **Each is where it was**: carets and selections, and the scroll position both ways
  (operator for the scroll position). The place is remembered as lines and columns. If the file has changed since, each
  is as near as the new text allows, and the first visible line is the same number or the last there is (decision).
- **SOLSTATE-022** (stage 1) — **Quick, however many there are.** The tabs are there at once. The documents on screen are
  read first, the others afterwards in the background, a few at a time, and one that the user chooses is read next. None
  of the others is begun while the one chosen last is being read. Opening a solution takes no longer to the first usable document because forty others were open (decision).
- **SOLSTATE-023** (stage 1) — **A file that is gone** is left out. The status bar says once "3 files that were open no
  longer exist." or "Customer.cs no longer exists." (decision). One that cannot be read at the moment, because a drive is
  not there, is left out too, but remembered until the solution is closed with other documents. **The message names files
  to people only.** An agent that reads the status bar gets it for the files in its own folders (MCPOPTIONS-059), as if
  no others had been open. When there are none, it gets nothing of it, not even a number: it reads the message before.
  The same holds for files that can no longer be shown, also when no editor shows them any more, so that none of them was
  begun to be read: where such a file leads was found out when Rustide looked whether it is there (decision, 2026-12-25).
- **SOLSTATE-024** (stage 1) — **When it is remembered**: when the solution is closed, when Rustide exits, and within ten
  seconds after documents were opened, closed, moved or activated, so that a crash or a power cut loses little
  (decision). Scrolling and moving the caret alone are written with the next of these.
- **SOLSTATE-025** (stage 1) — **Not remembered**: text that was not saved, the steps of Undo, and documents that have no
  file, but for those of SOLSTATE-035 (decision).
- **SOLSTATE-026** (stage 1) — **The user goes first.** A document that the user opens while the others come back stays the
  active one. Coming back is no jump of the navigation history, and no step of it (decision).
- **SOLSTATE-027** (stage 1) — **Documents outside the solution's folder** come back as well. If an agent opened the
  solution, only documents in the folders it may use do (MCPOPTIONS-059), because it could read the others. Those are the
  folders that this agent has at the moment when it opens the solution, whatever another one has. Of a folder that is
  closed to agents nothing comes back, such as `.git` or `.rt` (MCPOPTIONS-054, GITBASE-098). Of a document that does not
  come back Rustide does not ask the disk or the network whether its file is there, and the agent is told nothing of it.
  For a second agent, a document that came back this way is like any other that an agent has opened (decision,
  2026-12-25). A Rustide
  without a window neither opens documents again nor changes what is remembered about them; records of builds it uses
  like any other (decision).
- **SOLSTATE-028** (stage 1) — **The order of use comes back too**: closing the active document leads to the one that was
  used before it, as before the solution was closed. If the document that was active does not come back, the one used
  before it is active (decision, 2026-12-24).
- **SOLSTATE-029** (stage 1) — **Which documents belong to a solution.** Closing a solution closes all documents
  (RECENTSLN-008), so only files that Rustide was started with can be open already when a solution opens, or files that
  the user opens while it is being read. Remembered with a solution are the documents that were opened or activated since
  it was opened, those that came back with it, and those inside its folder. One that only stayed open from before is not
  (decision, 2026-12-24, revised 2026-12-25).
- **SOLSTATE-030** (stage 1) — **Beside documents that are open already**, those that come back keep their order among
  themselves. The others stand where new tabs go (DOCWELL-004): in front of them, or after them when new tabs go to the
  right. That holds for the pinned ones and for the unpinned ones, each on their side. A document that is open already
  and was remembered takes its remembered place in the order and stays as it is otherwise: its text, its carets and its
  scroll position do not change. It is pinned if it is now or was then (decision, 2026-12-24).
- **SOLSTATE-031** (stage 1) — **What did not come back is not forgotten by that.** If an agent opened the solution, or the
  solution is closed before its documents were there again, what is remembered stays as it was (decision, 2026-12-24).
  When an agent opened it, nothing is remembered anew until it is closed, also not what a person opens or closes meanwhile
  (decision, 2026-12-25).
- **SOLSTATE-032** (stage 1) — **Limits**: at most 2,000 documents, the ones in front, and 100 carets in each; of a
  document with more carets the main one is remembered. The 2,000 are counted after everything is left out that may not
  come back (decision, 2026-12-25). If what is remembered takes more than 16 MiB, it counts as not
  there. In what is read, a document whose path makes no sense is left out, and one whose place makes no sense comes
  back at its start (decision, 2026-12-24).
- **SOLSTATE-033** (stage 1) — **A place that does not answer holds nothing up.** Rustide waits at most one second to learn
  whether the files outside the solution's folder are there. What is not known by then counts as a file that cannot be
  read at the moment (SOLSTATE-023) (decision, 2026-12-24).
- **SOLSTATE-034** (stage 1) — **What else comes back as it is for a new document**: the zoom, which is the last one used
  (EDITOR-139), collapsed regions other than `#region` blocks (SOLSTATE-019), and the split of an editor, of which the pane with the focus gives the
  place. A document that came back is colored by meaning once it is shown for the first time, so that hundreds of them
  do not keep the language service from the one on screen (decision, 2026-12-24).
- **SOLSTATE-035** (stage 1) — **Tabs that are no files** come back too when their feature can tell them in words and open
  them again from these, such as a comparison (COMPARE-016) (decision, 2026-12-27).
  - They keep their order among the files, are pinned or not as before, and take part in the order of use. Previews are
    left out, as with files (DOCWELL-054), and which of them belong to a solution is as for files (SOLSTATE-029).
  - Their tabs are there at once, with their titles. Only the one that is active is read; each of the others when it is
    shown for the first time. Until then it says "Opening...". When it cannot be opened, the tab says why, and tries again
    when it is shown the next time. Closing the tab gives the opening up, and one that is opened after the user has gone
    to another tab does not become the active one.
  - What is kept are names, ids, paths and options, and the place in the text (SOLSTATE-021), but nothing that a file or a
    repository holds. Paths inside the solution's folder are kept relative to it.
  - They are opened for the person. When an agent opened the solution, none of them comes back, and they stay remembered
    (SOLSTATE-031).
  - One whose feature is not there, or whose words make no sense, is left out without a word but in the log. At most 200
    come back, the ones in front, whatever order the file has them in.
  - A tab that was not opened yet closes with its solution and stays remembered. One that was opened stays open, as it
    does without this (RECENTSLN-008).
- **SOLSTATE-036** (stage 1) — **Documents that floated** float again, at their place and as large as they were
  (DOCWELL-067, DOCWELL-074), the tabs of SOLSTATE-035 too (operator, 2026-12-30). The place is kept with the document. A
  floating document is on screen, so it is read with the first ones (SOLSTATE-022). A place that makes no sense, such as one
  without a size, is left out, and the document comes back with a tab (decision). A file from before this has no places,
  and an older Rustide that reads a newer one opens those documents as tabs. A document that is open already when the
  solution opens stays where it is, floating or not (decision).
- **SOLSTATE-037** (stage 1) — **Groups of documents** (DOCWELL-077) come back: which there were, side by side or one
  above the other, how the room was shared, which tabs each had, and which one was in front in it (operator, 2026-12-30).
  They are in `document-groups.json`, which is there only while there are several groups (decision).
  - A group none of whose tabs comes back is left out, and the others take its room. A tab that no group names comes back in
    the first one (decision).
  - A tab that two groups name goes to the first of them (decision, 2026-12-30).
  - What the file says that makes no sense is left out. Without a file that makes sense, all tabs are in one group. An older
    Rustide does not read it, and shows all of them in one group too (decision).
  - If the well has several groups already when the solution opens, these stay, and the documents that come back go to the
    group with the focus. If it has one, the documents that are open already and were not remembered stand in the first group
    (decision).
  - Each document that is in front in its group is on screen, so it is read with the first ones (SOLSTATE-022).
  - The groups belong to the documents, not to the windows of SOLSTATE-040: they are read, brought back and written in one
    step with the documents and tabs that they name. So the rules of these hold for them: when an agent opened the
    solution, the documents that it may use come back in their groups, a group without any of them is left out, and
    nothing is written (SOLSTATE-027, SOLSTATE-031) (decision, 2026-12-30).

### The windows

- **SOLSTATE-040** (stage 2) — **The Solution Explorer** is as it was when the solution was closed (operator, 2026-12-30; capture: "Restore Solution
  Explorer project hierarchy state on solution load" is on): the nodes that were expanded are expanded again, those that were selected are
  selected, and the same row is the first in view.
  - Nodes that are gone are left out, and the others are not affected. What was expanded in a project that is unloaded or could not be loaded
    stays remembered (SECTX-056).
  - A project is not read earlier only because its node was expanded. What belongs to a project comes back once the project is loaded (decision).
  - Selecting a node this way opens nothing, not in the preview tab either (decision).
  - It is the whole tree that comes back. What was searched for and whether the filter for pending changes was on is not remembered (decision).
- **SOLSTATE-041** (stage 2) — **The user goes first** (decision, 2026-12-30, as SOLSTATE-026). What the user expands, selects or scrolls to while the
  tree comes back stays. As soon as the user presses a key or a mouse button in the Solution Explorer or turns the wheel there, the tree is not
  scrolled to the remembered row any more. From then on, the row that is the first in view stays the first until the solution is loaded, whatever
  comes in above it.
- **SOLSTATE-042** (stage 2) — **Git Changes** is as it was (operator, 2026-12-30): which sections and folders are collapsed, Stashes among them, what is
  selected in each section, and how far each list and the whole window are scrolled.
  - It belongs to the repository that was shown. When another one is shown, the window begins as it does without this (GITCHANGES-055). The
    repository is found again when it was moved together with the solution (decision).
  - It comes back once the repository was read, unless the user has expanded, collapsed or selected something there before (decision).
  - A folder that is new is expanded, and a selected file that is gone is not selected, as today. The text of the filter is not remembered
    (decision).
  - Whether the files show as a list or as a tree is a setting for all solutions (GITCHANGES-081), and the unfinished message is kept for each
    repository (GITCHANGES-031). Neither needs anything here.
- **SOLSTATE-043** (stage 2) — **Groups that were closed** are closed again in the Test Explorer, once their tests are there, in Bookmarks and in
  Breakpoints (operator, 2026-12-30, "etc"; which windows: decision). Test projects are found again when they were moved together with the
  solution (decision).
- **SOLSTATE-044** (stage 2) — **What the windows do not bring back** (decision, 2026-12-30): the results of searches, of builds and of tests, output, and
  the lists of errors and tasks come from work that is done again, and so do the selection and the place in them. Which window of a group is in
  front is kept with the layout, for all solutions (DOCK-049).
- **SOLSTATE-045** (stage 2) — **When and for whom** (decision, 2026-12-30): what the windows show is remembered when the solution is closed, when Rustide
  exits, and within ten seconds after something was expanded, collapsed or selected. Scrolling alone is written with the next of these. When an
  agent opened the solution, nothing comes back and nothing is remembered anew until it is closed (SOLSTATE-031). A Rustide without a window does
  neither. Nothing is created for windows that show what they show at first (SOLSTATE-004).
- **SOLSTATE-046** (stage 2) — **Limits** (decision, 2026-12-30): at most 50,000 expanded nodes with 8 MiB of names, the ones with the shortest keys, and 1,000
  selected ones, of more only the one selected last; in Git Changes 20,000 collapsed folders in each section; 20,000 closed groups in each other window. A file with more than 16 MiB
  counts as not there. In what is read, anything that makes no sense is left out. Names in it are only compared with what the solution and the
  repository have: nothing is opened, read or listed because it stands there.
- **SOLSTATE-047** (stage 2) — **It holds nothing up** (decision, 2026-12-30). What is remembered is read, worked out and written in the background, for 1,000
  projects with 20,000 expanded folders too. Opening a solution does not wait for it.

### Settings and automation

- **SOLSTATE-050** (stages 1 and 2) — `documents.reopen-with-solution` ("Reopen documents on solution load") and
  `solution-explorer.restore-expanded-nodes` ("Restore Solution Explorer project hierarchy state on solution load"), both
  on by default, as captured (OPTPROJ-001; AGENTS.md rule 57). Each comes with its behavior. While one is off, nothing
  comes back, but it is still remembered, so that switching it on is of use at once (decision).
- **SOLSTATE-051** (stage 1) — **Agents** see the documents that came back in `shell.documents` like all others. There is no
  command for this; closing and opening a solution need their permission as ever (ADR 0006).

## Measurements

None.

## Edge cases

- **The solution's folder is renamed or moved**: documents inside it are remembered relative to it, so they come back.
  The records of builds belong to a path and count as none (UPTODATE-015).
- **The solution's file is renamed**: it starts afresh; the old folder stays until somebody deletes it.
- **A copy of the solution on another computer** starts afresh (SOLSTATE-005).
- **`git clean` with ignored files** deletes the folder: as SOLSTATE-004.
- **The file was opened through the command line together with the solution**: it is the active one, the others come back
  beside it.
- **Hundreds of open documents**: all come back; tabs that do not fit are in the list (DOCWELL-017).
- **A file that cannot be shown as text any more**: as one that is gone, with "Customer.cs can no longer be shown."

## Out of scope

- Opening the last solution by itself when Rustide starts.
- Keeping unsaved text over an exit. Over a crash it is kept ([recovering-unsaved-work.md](recovering-unsaved-work.md)).
- The places of tool windows, which are the same for all solutions (DOCK-049).
- Breakpoints, which are kept in the user's own folder (BREAKPOINT-017).

## Open questions

For a session that may use the product, on our own sample solution:

1. Are the caret, the selection and the scroll position restored in each document, or only in the active one?
   **Observed 2026-12-30** (Visual Studio 2022; the program closed and started again, captures as in question 3): caret
   and scroll place in every document tried, the active one and one behind it, to the same line at the top; the
   selection in none, only the caret where it ended (2026-12-30-15-21-23.png and 2026-12-30-15-21-33.png before,
   2026-12-30-15-25-20.png and 2026-12-30-15-25-24.png after).
2. Does a document come back whose file was deleted meanwhile, and what is said about it?
   **Observed 2026-12-30** (Visual Studio 2022; the file deleted while the program was closed): its tab comes back at
   its place among the others, without a tab color, and nothing is said at the start (2026-12-30-15-25-24.png). Only
   when the tab is chosen its empty area says in the middle that the file of that project could not be opened, with the
   path and technical details below, which are no example for us. No question, no button; the tab stays until it is
   closed.
3. What does the product bring back when the program is closed and started again with the same solution (SOLSTATE-040)?
   **Observed 2026-12-30** (Visual Studio 2022, main window of 1920 × 1040 px at 100% display scale, dark theme; a
   sample of our own with three projects in a Git repository of its own; File > Exit, then started with the solution's
   file; captures in `plan/inspiration/observer-2026-12-30-afternoon/`, 2026-12-30-14-57-18.png and
   2026-12-30-14-56-42.png before, 2026-12-30-15-04-58.png and 2026-12-30-15-05-49.png after):

   | What | Comes back |
   |---|---|
   | Open documents, their order, the pinned one, the active one | yes |
   | The caret, in the active document and in one behind it | yes |
   | Expanded and collapsed regions of the active document | yes |
   | Solution Explorer: expanded projects and folders | yes |
   | Solution Explorer: expanded files (with their types) and Dependencies | no, collapsed |
   | Solution Explorer: the selected row | no, the first project is selected |
   | Solution Explorer: the scroll place | no, at the top |
   | Git Changes: the message that was begun | yes |
   | Git Changes: a folder that was collapsed | no, all are expanded |
   | Git Changes: the opened section "Stashes" | no, closed |
   | Git Changes: the selected file | no, none is selected |
   | The tool windows, which are pinned, and which tab is in front at the right and at the bottom | yes |
   | The text in the Output window and the chosen output | no, empty |
   | Test results above the tests, marks of the coverage | no |
   | Places for Navigate Backward | no, the button is dimmed |

   Whether the selection had come back later in another way was not followed. The scroll place of
   Git Changes was not tried, as its list was too short, nor closing only the solution. The Test Explorer was
   closed.
   Differs from SOLSTATE-040, by which the tree is at the same place again: only projects and folders were.
