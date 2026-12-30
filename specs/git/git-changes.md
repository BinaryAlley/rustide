# Git Changes window

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18; a second session, 2026-12-19, marked "observed"
Sources: operator-provided captures of the product (not kept in the repository): the window docked, at rest,
with 119 changed files and nothing staged; its commit drop-down, section menu, file context menu, file tooltip and the
tooltip of Stage All, each open once; https://learn.microsoft.com/en-us/visualstudio/version-control/git-make-commit
and https://learn.microsoft.com/en-us/visualstudio/version-control/git-manage-repository (pages dated 2026-10-08) with
their published screenshots; https://learn.microsoft.com/en-us/azure/devops/repos/git/undo (page dated 2025-02-18),
with its published screenshots of the context menus; https://git-scm.com/docs/git-status

## Summary

Git Changes is the tool window where a user sees which files have changed since the last commit, chooses what goes into
the next one, writes its message and commits. It stays open beside Solution Explorer while working. This spec covers
the window's layout, its sections and trees, staging, committing, amending and undoing changes. The branch box's list
is in [branches.md](branches.md), the buttons that talk to a server and the "..." menu beside them in
[fetch-pull-push.md](fetch-pull-push.md), merges in [conflicts.md](conflicts.md) and the Stashes section in
[stashes.md](stashes.md). How the state stays current, how operations run and what is asked before work is lost is in
[shared-behavior.md](shared-behavior.md), which also explains the stages, the sources and the example names.

Colors are in [../theme/dark.md](../theme/dark.md) (THEMEDARK-160 to THEMEDARK-171 and THEMEDARK-184). Positions are
image pixels from the pane's left and top border in the main capture, a pane 448 px wide.

## Requirements

### Window and layout

- **GITCHANGES-001** (stage 1) — The tool window's title is "Git Changes - " and the repository's name, for example
  "Git Changes - Shop" (capture). Its tab reads "Git Changes" only (capture). Without a repository the title is "Git
  Changes" (decision; the product says "Git Changes - 0 Repositories", observed).
- **GITCHANGES-002** (stage 1) — **View > Git Changes** and Ctrl+0, Ctrl+G show it (MENUBAR-024, public documentation).
  By default it is a tab of Solution Explorer's pane, after Solution Explorer (capture; inferred as a default).
  Showing it by command puts the focus into the message box (inferred).
- **GITCHANGES-003** (stage 1) — From top to bottom the window shows (capture):
  1. the message bar, only while there is a message (GITBASE-034);
  2. the branch box and five buttons on one line: Fetch, Pull, Push, Sync and "..." (GITREMOTE-001);
  3. the line with the outgoing and incoming commits (GITCHANGES-022);
  4. the message box (GITCHANGES-030);
  5. the Commit button and the Amend check box (GITCHANGES-034, GITCHANGES-070);
  6. the sections, each with a header that expands and collapses it, in this order: "Related Items"; "Unmerged
     Changes", only while there are conflicts (GITCONFLICT-010); "Staged Changes", only while something is staged;
     "Changes"; "Stashes" (observed, capture for Related Items). In a repository whose server is no code hosting
     service, the product shows neither Related Items nor the strip with the "#" button (observed).
  With something staged, the sections stand one under the other with 18 px between the last row and the next header, and
  Stashes follows the last one at once (observed).
- **GITCHANGES-004** (stage 1) — The first five parts stay in place. The expanded sections share the rest of the
  height: Changes fills what is left above Stashes, whose header sits at the bottom of the window while it is collapsed
  (capture). With two trees open they share the room by the number of their rows, and neither gets less than three rows
  if it has that many (inferred). When the window is too low for that, it scrolls as a whole (public documentation: a
  published screenshot shows a scroll bar over the whole window).
- **GITCHANGES-005** (stage 1) — A wider or narrower window changes the width of the branch box, the message box and
  the trees; the buttons keep their size and stay at the right (inferred). Below 250 px the window's content keeps that
  width and is cut at the right (decision).
- **GITCHANGES-006** (stage 1) — **A section's header** is a chevron as in the tree of Solution Explorer (SETREE-009),
  the section's name in near-white and, when it holds something, the number of files in parentheses: "Changes (119)"
  (capture). While the pointer is on it, a 1 px light line runs along its top, over the whole width of the window
  (observed). It cannot be dragged. At the right end are its buttons: "+" (Stage All) and "..." for Changes (capture),
  "−" (Unstage All) and "..." for Staged Changes (observed). The "+" and "−" are there only while the section holds
  something (public documentation; the product kept the "+" of an empty section, observed). Clicking the chevron or the
  name expands or collapses the section (inferred); which are expanded is remembered with the solution
  (SOLSTATE-042). Changes and Staged Changes start expanded, Related Items and Stashes collapsed (inferred from the
  capture).
- **GITCHANGES-007** (stage 1) — **A header button under the pointer** gets a lighter fill and a 1 px border, 18 × 18
  px (capture; THEMEDARK-168). All buttons of the window have tooltips with the look and timing of MAINWIN-042: "Stage
  All" (capture), "Fetch", "Pull", "Push", "Sync (Pull then Push)", "Unstage All", "Options" for the "..." of a section,
  "Additional operations" for the one beside Sync, and "Stage", "Undo Changes" and "Unstage" for the buttons of a row
  (observed). The branch box and the Commit button have none; Amend says in a sentence that it changes the latest commit
  of the branch (observed). A shortcut follows in parentheses where there is one.
- **GITCHANGES-008** (stage 7) — **Related Items** lists the issues the message refers to; expanded and empty it shows
  a line that says the message mentions none (capture). Rustide words it: "The message refers to no issues." It needs a
  code hosting service, so until then the header is drawn in the not-implemented red (NOTDONE-004) and does not expand.
  The "#" button at the lower right of the message box, which inserts a reference to an issue (capture, public
  documentation), is treated the same.

### Without changes, without a repository

- **GITCHANGES-010** (stage 1) — **No usable repository** (GITBASE-004). The window then holds no controls but a short
  text at its top and, where something can be done, a link under it (decision; for a solution in no
  repository the product has two short texts with a button each, "Create Git Repository..." and "Clone Repository...",
  and a link to its help, observed):

  | State | Text | Link |
  |---|---|---|
  | No solution open | "Open a solution to see its changes." | "Open a Project or Solution" |
  | The solution is in no repository | "This solution is not in a Git repository." | "Create Git Repository..." (stage 7, red until then) |
  | Git is not installed | "Git was not found on this computer. Install it, then choose Try Again." | "Try Again" |
  | Git is too old | "Rustide needs Git (version) or later. This computer has (version)." | "Try Again" |
  | The repository cannot be read | "The repository could not be read." and Git's message, unchanged | "Try Again" |

- **GITCHANGES-011** (stage 1) — While the first state is being read, the window shows its controls disabled and
  "Reading changes..." in the Changes section (decision). Not knowing is never shown as "no changes".
- **GITCHANGES-012** (stage 1) — **No changes**: the Changes section has no number, no "+" and no tree, but one line
  that says so (public documentation: published screenshot). Rustide words it: "Nothing has changed since the last
  commit." With staged files and no others it reads "All changes are staged." With nothing staged either, the Commit
  button is disabled (public documentation: published screenshot).

### Branch line

- **GITCHANGES-020** (stage 1) — **The branch box** shows the current branch's name in near-white, 7 px from its left
  edge, and at the right a part with a drop-down arrow, 15 px wide, behind a 1 px divider (capture; THEMEDARK-163). A
  name that is too long is shortened in the middle with "..." (inferred, as in the list, GITBRANCH-006); its tooltip is
  the whole name. Without a branch it shows the short id of the commit and "(detached)", for example "1a2b3c4d
  (detached)" (decision; the product writes "Detached at" and the id, observed). Clicking it opens the branch picker
  (stage 3, GITBRANCH-001); until then the arrow is red (GITBASE-070).
- **GITCHANGES-022** (stage 1) — **Outgoing and incoming.** Under the branch box: a glyph of two arrows, one up and one
  down, then the number of outgoing and of incoming commits, such as "120 / 0", then the underlined link "View all
  commits" (capture). Outgoing are the commits the server does not have yet; incoming are those that were fetched but
  are not in the branch yet (public documentation). For a branch that follows none on the server, outgoing counts the
  commits that are on no server branch, and incoming is 0 (inferred from the capture, see GITREMOTE-010). The numbers
  are the full ones here, while the status bar stops at 99 (capture). The tooltip, also of the link, says "120
  outgoing / 0 incoming commits" (observed). In a repository without remotes the line shows only the link (inferred).
  While a merge or the like is in progress, the line shows that instead (GITCONFLICT-002).
- **GITCHANGES-023** (stage 6) — "View all commits" opens the Git Repository window at the current branch (public
  documentation). Until stage 6 the link is drawn in the red.

### Message and commit

- **GITCHANGES-030** (stage 1) — **The message box** takes several lines: Enter starts a new line, long lines wrap, and
  a scroll bar appears when the text is higher than the box (inferred). Empty, it shows "Enter a message <Required>" in
  gray (capture). It has the keys, selection, undo and context menu of Rustide's other text fields (decision). Below
  the text, inside the same border, is a strip 24 px tall with the "#" button at its right end (capture,
  GITCHANGES-008).
- **GITCHANGES-031** (stage 1) — The text typed there stays while the user switches branches, files or windows, until
  it is committed (inferred). An unfinished message is kept for each repository over a restart, in the folder
  `commit-messages` inside Rustide's configuration folder (ADR 0004), never in the repository, and deleted with the commit
  (decision, 2026-12-19).
- **GITCHANGES-032** (stage 1) — The message is committed as typed, except that spaces at line ends and empty lines at
  the start and end are removed. A line that starts with "#" is part of the message, not a comment (inferred; a
  published screenshot shows a message that starts with "#").
- **GITCHANGES-034** (stage 1) — **The Commit button** is a split button. Its label says what it does:

  | Situation | Label | What it commits | Source |
  |---|---|---|---|
  | Nothing is staged | "Commit All" | every file listed in Changes, new ones included (GITCHANGES-036) | capture |
  | Something is staged | "Commit Staged" | what is staged, and nothing else | public documentation |

  Ctrl+Enter does the same (capture: the shortcut shown in the button's menu), from anywhere in the window (inferred).
- **GITCHANGES-035** (stage 1) — **When it is enabled:** there is something to commit, no file is in conflict and no
  operation is running (public documentation: disabled in published screenshots without changes and with conflicts). An
  empty message does not disable it (capture: enabled with 119 changes and an empty message). Pressed with an empty
  message, or one of spaces only, it commits nothing: the message box gets the focus and the message bar says "Type a
  message for the commit first." (decision). In the product the box gets a pale red border, and a line appears between
  it and the button, a red disc with an exclamation mark and "Required field.", which moves the rest of the window down
  by 22 px; it goes when there is text or Amend is ticked (observed).
- **GITCHANGES-036** (stage 1) — **Commit All includes new files.** The documentation names `git commit -a` as the same
  thing, which leaves out files that Git does not know yet. The section lists files with the letter A and counts them,
  so Rustide commits all that is listed (inferred, open question 1). The setting `git.commit-all-includes-new-files`, on
  by default, changes that. Off: new files stay as they are, the label and its menu are the same, and when there is
  nothing but new files, the button is disabled and its tooltip says that new files have to be staged first (decision,
  2026-12-18; AGENTS.md rule 57).
- **GITCHANGES-037** (stage 1) — **Step by step**, pressing the button with a message:
  1. unsaved documents are dealt with (GITBASE-050);
  2. for Commit All, the files are staged and committed as one step: when the commit fails, nothing is staged that was
     not staged before (decision);
  3. the user's hooks run; the button is disabled and, after half a second, the status bar names the operation
     (GITBASE-031). In the product the line under the branch box says what is running, with a moving line below it, the
     message is dimmed, and a "Cancel" button takes the place of the buttons beside the branch box (observed);
  4. on success the message box is emptied, the Amend check box is cleared, the sections show the new state, and the
     message bar says "Commit 1a2b3c4d was created." with the new commit's short id, which is a link to the commit
     (observed, the link from stage 6 on);
  5. on failure, for example when a hook refuses, the message and the Amend check box stay as they are, and the bar
     shows the reason (GITBASE-035).
- **GITCHANGES-040** (stage 1) — **What staging leaves out** (decision, 2026-12-19). Files in conflict are staged only when
  they are named themselves, since that marks them as solved; Stage All and a folder leave them out. The question about
  unsaved documents (GITBASE-050) is asked before Stage All and Stage only for files listed in the section, before Commit
  All for every changed document in the repository.
- **GITCHANGES-038** (stage 1) — When files change on disk between pressing the button and the commit, Commit All
  commits what is on disk when it stages them; Commit Staged commits exactly what was staged (inferred).
- **GITCHANGES-039** (stage 1) — **The button's menu**, opened with its arrow part, hangs from the button, its left
  border in line with the button's (capture). Its rows are (capture, with nothing staged):

  | Row | Label | Shortcut | Icon | Stage |
  |---|---|---|---|---|
  | 1 | Commit All | Ctrl+Enter | commit: a small ring on a vertical line, light gray | 1 |
  | 2 | Commit All and Push | | commit | 4 |
  | 3 | Commit All and Sync | | commit | 4 |
  | — | | | | |
  | 4 | Stash All (--include-untracked) | | the commit ring over an open tray, light gray | 5 |
  | 5 | Stash All and Keep Staged (--keep-index) | | as row 4 | 5 |

  With something staged, rows 1 to 3 read "Commit Staged", "Commit Staged and Push" and "Commit Staged and Sync"
  (observed). Rows 2 and 3 commit first and then push or sync; when the
  second part fails, the commit stays and the bar says which part failed (inferred). What rows 4 and 5 do is
  GITSTASH-010.

### The trees

- **GITCHANGES-045** (stage 1) — Changes and Staged Changes each show their files as a tree in a box with a 1 px border
  (capture; THEMEDARK-160). The first row is the repository: an archive box glyph and its full path. Under it are the
  folders that hold changed files, and the files (capture). The rows are 20 px high and each level is indented by
  16 px; chevron, glyph and name follow each other (capture). All rows start expanded (inferred from the capture).
- **GITCHANGES-046** (stage 1) — **A folder that holds nothing but one folder is joined with it** into one row, the
  names divided by a backslash, for example `samples\images` (capture; on other systems by "/", decision). Whether the
  row is expanded belongs to the last folder in it. When a change elsewhere divides the row again, that folder stays as
  it was, and the folders that get rows of their own are expanded (decision, 2026-12-19).
- **GITCHANGES-047** (stage 1) — Within a folder, folders come first, then files, each by name without regard to case
  (capture).
- **GITCHANGES-048** (stage 1) — **A file row** shows the glyph of its file type, its name in near-white, and at the
  right edge one letter (capture). Folder rows and the repository row have dimmer text and no letter (capture;
  THEMEDARK-166). A deleted file's name is dimmer too and struck through (capture). A name that is too long ends with
  "..." before the place of the row's buttons, so the letter is always readable (capture).
- **GITCHANGES-049** (stage 1) — **The letters:**

  | Letter | Meaning | Word in the tooltip | Source |
  |---|---|---|---|
  | M | modified | modified | capture |
  | A | new: staged as new, or not known to Git yet | new (the product: added) | observed |
  | D | deleted | deleted | capture for the letter; the word is inferred |
  | R | renamed or moved | renamed from, and the old path | inferred |
  | C | in conflict (GITCONFLICT-011) | conflict, and the kind in brackets | observed |

  A file whose type changed, for example into a link, shows as M (decision). A rename that is not staged yet shows as
  two rows, the old name with D and the new one with A, and turns into one row with R when both are staged (inferred
  from how Git reports it; GITCHANGES-066).
- **GITCHANGES-050** (stage 1) — A file that is staged and was changed again after that shows in both sections
  (inferred; it is how Git reports it, public documentation).
- **GITCHANGES-051** (stage 1) — **Tooltip of a file row** (capture): three lines with the labels "Name:", "Folder:"
  and "Status:", the folder as a full path, the status as a word, for example "modified". It opens 7 px below the row,
  in the colors of THEMEDARK-105. A folder row's tooltip is its full path (observed).
- **GITCHANGES-052** (stage 1) — **Row under the pointer:** a lighter fill without a border across the box (capture;
  THEMEDARK-167). A file row then also shows buttons left of the letter: in Changes, Undo Changes (an arrow curving
  back to the left) and Stage ("+") (capture); in Staged Changes, Unstage ("−") (observed). A file that Git does not
  know yet has no Undo Changes button (observed). The row with the keyboard focus has the same buttons (observed).
  Folder rows and the repository row have them too, at the place they have in file rows (observed); there they act on
  all files under the row (inferred).
- **GITCHANGES-053** (stage 1) — **Selection and keys** are those of the Solution Explorer tree (SETREE-031 to
  SETREE-033, THEMEDARK-122) (inferred): one row is selected, in each section one of its own (observed); the arrows,
  Home, End, Page Up and Page Down move, and Left and Right collapse and expand. Enter and a double click run the
  default action (GITCHANGES-054). Delete does nothing, as it could be taken for deleting the file or for undoing its
  changes (decision). Tab leads from part to part in the order of GITCHANGES-003 (inferred).
- **GITCHANGES-054** (stage 1) — **Default action.** A double click on a file shows a comparison with its unmodified
  version, as a preview (observed). It opens the file in the editor instead when the menu row that chooses between the
  two says so (GITCHANGES-080), and when there are no two versions to compare: the file is new or in conflict
  (GITCONFLICT-012) (decision). That file opens as a preview too (DOCWELL-052), while the row Open of the context menu
  gives it an ordinary tab (decision). A deleted file cannot be opened: the message bar then says
  that the file is deleted (decision). A double click on a folder expands or collapses it (inferred).
- **GITCHANGES-055** (stage 1) — What is expanded and the scroll position stay when the state is read again
  (GITBASE-015), and come back with the solution (SOLSTATE-042). When a staged or unstaged file leaves its section, the selection goes to the row after it, so that
  several files can be staged one after the other with the keyboard (decision). The same holds when it goes because
  another program changed something. Without a row after it the selection goes to the one before it, and in a section
  that has become empty there is none. When a folder around the selected row is collapsed, the folder is selected
  (decision, 2026-12-19).

### Staging

- **GITCHANGES-060** (stage 1) — **Stage** puts the file's current content into the next commit and moves its row to
  Staged Changes, which appears if it was not there (public documentation). It is run by the row's "+", the context
  menu and `git.stage`. On a folder or on the repository row it covers all files of the section under it (inferred).
  **Stage All** is the header's "+" and covers the whole section (capture for the button; public documentation). With
  the filter on it covers only the files shown, and its tooltip says "Stage All Shown" (decision).
- **GITCHANGES-061** (stage 1) — **Unstage** takes the file out of the next commit; its content on disk stays as it is
  (public documentation). It is run by the row's "−", the context menu and `git.unstage`. **Unstage All** is the
  header's "−". Neither asks: when a file was changed after staging, the staged content is dropped but the newer one on
  disk stays (inferred).

### Undoing changes

- **GITCHANGES-062** (stage 2) — **Undo Changes** puts a file of the Changes section back to its staged content, if it
  has any, or else to its content in the last commit (public documentation for the last commit; inferred for staged
  content). It asks first (GITBASE-060), and "No" is the default button (observed). It is run by the row's arrow button,
  the context menu and `git.undo-changes`.
  - A deleted file comes back.
  - A new file is deleted; it goes to the operating system's recycle bin where there is one, and the question says so
    (decision).
  - On a folder or on the repository row it covers all files of the section under it, and the question gives their
    number (inferred).
- **GITCHANGES-063** (stage 2) — For a file that is open in the editor, undoing its changes is one step of its history,
  so Undo brings the discarded text back as an unsaved change (decision).
- **GITCHANGES-064** (stage 2) — Staged files have no Undo Changes; they are unstaged first (public documentation).
- **GITCHANGES-065** (stage 2) — **Ignore and Untrack item** (capture) adds the file's path to the `.gitignore` file in
  the repository's top folder, which is created if needed, and makes Git stop tracking the file, without deleting it
  from the disk (inferred from the label). A file that Git knew then shows as deleted in Staged Changes, and
  `.gitignore` as changed, until they are committed. When `.gitignore` is open with unsaved changes, GITBASE-051 comes
  first.
- **GITCHANGES-066** (stage 2) — **Renamed files.** When a file was renamed, the message bar says so and offers to
  stage the rename, so that Git records a rename instead of a deletion and a new file (public documentation). Rustide
  shows it for renames made in Rustide, where it knows both names (decision). The link "Stage the Rename" stages both.

### Amend

- **GITCHANGES-070** (stage 2) — **The Amend check box**, right of the Commit button, makes the commit replace the last
  one: the new commit holds what the last one held plus what is committed now (capture for the box; public
  documentation).
- **GITCHANGES-071** (stage 2) — Ticking it with an empty message box puts the last commit's message into it, and the
  last commit's short id appears after the label as a link to that commit (observed; the link from stage 6 on).
  Unticking it takes both away again, the message if it was not edited (observed).
- **GITCHANGES-072** (stage 2) — While it is ticked, the Commit button is enabled without any change too, so that only
  the message can be corrected (inferred). With nothing staged and changes present the label is "Commit All", and all
  changes go into the commit, as always.
- **GITCHANGES-073** (stage 2) — The box is disabled in a repository without commits (inferred) and not shown while a
  merge or the like is in progress (observed).
- **GITCHANGES-074** (stage 2) — When the last commit is already on the server, amending asks first (GITBASE-060), as
  the branch can then only be pushed by force (decision; the product does not ask, observed).

### Menus

- **GITCHANGES-080** (stage 2) — **The "..." menu of Changes** (capture for the labels and icons):

  | Row | Label | Icon | What it does (inferred) |
  |---|---|---|---|
  | 1 | Open File as Default Action | none; a check mark while on | switches the default action between opening the file and comparing it (GITCHANGES-054); off by default; the setting `git.open-file-as-default-action` keeps it (decision) |
  | — | | | |
  | 2 | Switch to List View | three lines with dots before them, light gray | shows the files without folders; the row then reads "Switch to Tree View" |
  | — | | | |
  | 3 | Show Filter | none | shows the filter box (GITCHANGES-082); the row then reads "Hide Filter" |

  Staged Changes has the same menu (observed). Both sections share the settings, which are kept over a restart (ADR
  0004) (decision). The menu opens under its button and ends near the window's right edge (capture). The tab of two
  commits or branches shares the settings of rows 2 and 3 (COMPARE-078) (decision).
- **GITCHANGES-081** (stage 2) — **List view** (observed): one row for each file in two columns, "Name", with the
  file's glyph, and "Path" in dimmer text, which is the repository folder's name and the file's folder; the letter stays
  at the right edge. A row of headings stands above, in each section. At first the rows are sorted by path, which a
  small arrow after the heading says; a click on a heading sorts that section by it. Both sections change their view
  together.
- **GITCHANGES-082** (stage 2) — **The filter box** appears in both sections, between the header and the rows, as wide
  as the rows, with "Type here to filter the list" in gray and a magnifier at its right end (observed). The one in the
  section whose menu was used gets the focus (observed). Typing shows only the files of its section whose
  name or folder contains the text, without regard to case, with the folders that lead to them (observed). The number in
  the headers then reads "Changes (3 of 119)". Esc empties the box, and a second Esc hides it (decision; in the product
  the number does not change and Esc does nothing, observed).
- **GITCHANGES-083** (stage 1) — **A file's context menu** opens with a right click, Shift+F10 or the menu key, and
  selects the row (capture for the right click; inferred for the keys). In Changes (capture):

  | Row | Label | Icon | Stage |
  |---|---|---|---|
  | 1 | Open | arrow bending to the right, blue | 1 |
  | 2 | Stage | none | 1 |
  | 3 | Undo Changes | arrow curving back to the left, light gray | 2 |
  | — | | | |
  | 4 | View History | a clock face with an arrow running back around it, light gray | 6 |
  | 5 | Compare with Unmodified... | two pages with two small arrows between them, light gray and blue | L1 |
  | 6 | Blame (Annotate) | speech bubble, light gray | L4 |
  | — | | | |
  | 7 | Ignore and Untrack item | none | 2 |

  In Staged Changes: Open and Unstage, a separator, rows 4 to 6, a separator and row 7 (observed). Open is disabled for
  a deleted file (inferred). For a file that Git does not know yet, row 3 is missing, rows 4 to 6 are disabled, and row
  7 is replaced by "Delete" with a red cross (the product also shows the key Delete there; Rustide does not, because the
  key does nothing here, GITCHANGES-053; decision, 2026-12-19), "Ignore this local item" and "Ignore this extension"
  (observed). The two last ones add the file's path, or a pattern for its extension, to `.gitignore` (inferred; stage
  2).
- **GITCHANGES-084** (stage 1) — **A folder's and the repository row's context menu** (observed): that of a file without
  row 7, with Open, Compare with Unmodified... and Blame (Annotate) disabled; in Staged Changes Unstage takes the place
  of Stage and Undo Changes. Rustide leaves the disabled rows out and adds Collapse All and Expand All (decision).

### Automation

- **GITCHANGES-090** (stage 1, or the stage in the table) — The window's commands. `path` is a file or folder, absolute
  (GITBASE-093); without it they act on the selected row: `git.stage` and `git.undo-changes` on that of Changes,
  `git.unstage` on that of Staged Changes, and the others on that of the section that had the focus last (decision, 2026-12-19):

  | Command | Arguments | What it does | Stage |
  |---|---|---|---|
  | `view.git-changes` | | GITCHANGES-002 | 1 |
  | `git.refresh`, `git.cancel-operation` | | GITBASE-014, GITBASE-032 | 1 |
  | `git.close-message` | | closes the message bar | 1 |
  | `git.set-commit-message` | `text` | replaces the text of the message box | 1 |
  | `git.commit-all` | | enabled only while nothing is staged | 1 |
  | `git.commit-staged` | | enabled only while something is staged | 1 |
  | `git.stage`, `git.unstage` | `path` | GITCHANGES-060, GITCHANGES-061 | 1 |
  | `git.stage-all`, `git.unstage-all` | | the whole section | 1 |
  | `git.select-change`, `git.toggle-changes-node` | `section`, `path` | selects a row; expands or collapses it | 1 |
  | `git.toggle-changes-section` | `section` | expands or collapses a section | 1 |
  | `git.open-changed-file` | `path` | opens the file | 1 |
  | `git.collapse-all-changes`, `git.expand-all-changes` | `section` | GITCHANGES-084 | 1 |
  | `git.undo-changes` | `path` | GITCHANGES-062, after its question | 2 |
  | `git.toggle-amend` | | GITCHANGES-070 | 2 |
  | `git.ignore-and-untrack` | `path` | GITCHANGES-065 | 2 |
  | `git.toggle-changes-list-view`, `git.toggle-changes-filter` | | GITCHANGES-080 | 2 |
  | `git.set-changes-filter` | `text` | GITCHANGES-082 | 2 |
  | `git.commit-and-push`, `git.commit-and-sync` | | rows 2 and 3 of GITCHANGES-039 | 4 |

  Two commands for committing, instead of one that does what the button says, keep an agent from committing everything
  when the last staged file was unstaged a moment before (decision). Ctrl+Enter runs the one that is enabled.
- **GITCHANGES-091** (stage 1) — **State `git.changes`**, a long state (LONGSTATE-001). Its list is `rows`, the rows of
  the sections as a person sees them from top to bottom, each with its section, kind, name, path, depth, letter, tooltip,
  kind of conflict, and whether it is expanded and selected; `rowCount` and `firstRow` are as LONGSTATE-020 says. In full it holds the message text,
  the Commit button's label and whether it is enabled, Amend, each section with its number and whether it is expanded,
  the filter, the view, and the window's text and link when there is no repository.
- **GITCHANGES-092** (stage 1) — **State `git.changed-files`**, a long state for agents that want the files without the
  tree: its list is `files`, sorted by path, whatever is expanded or filtered, each with its path, section, letter, old
  path of a rename, and kind of conflict. It also holds the number of the state (GITBASE-081), so that parts of
  different states are not mixed.

## Icons

Rustide draws its own glyphs (AGENTS.md rule 16). All are 16 px, exported at every supported scale.

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Outgoing and incoming | Two thin vertical arrows side by side, up and down, light gray. | Our own pair of arrows, with solid heads. |
| Stage, Unstage | A thin plus and a thin minus, light gray. | A plain plus and minus, slightly thicker. |
| Undo Changes | An arrow curving back to the left, light gray. | Our Undo glyph (../shell/undo-redo.md). |
| Repository | An archive box: a lid over a body with a ribbon, light gray. | Our own box, for example with a label instead of the ribbon. |
| Commit | A small ring on a vertical line. | Our own ring and line, for example with a filled center. |
| Stash | The commit ring over an open tray. | Our commit glyph above a drawer. |
| View History | A clock face with an arrow running back around it. | Our own clock with a short arrow at its left. |
| Compare | Two pages diagonal to each other, with two small blue arrows. | Two pages side by side with one double arrow. |
| Annotate | An empty speech bubble. | Our own bubble with two short lines in it. |
| List view | Three lines with a dot before each. | Our own lines, with short bars instead of dots. |
| Issue reference | A number sign. | Drawn as text. |
| Warning, information | A yellow triangle with an exclamation mark; a blue disc with an "i". | Our own triangle and disc. |

## Measurements

Image pixels at 100% display scaling (inferred), from the capture of the window at rest unless marked.

| Item | Value | How measured |
|---|---|---|
| Pane | 448 px wide including its borders | pixel row |
| Branch box | x 7–324 (318 px), y 25–47 (23 px); arrow part 15 px after a 1 px divider | pixel row and column |
| Buttons beside it | glyphs up to 15 px high, centers 22 px apart, the first 341 px from the left; "..." ends 12 px before the right border | glyph extents |
| Outgoing and incoming | glyph x 9–20; capitals y 54–62; text from x 27; link from x 71 | glyph extents |
| Message box | x 7–440 (434 px), y 80–155 (76 px): text 49 px, a 1 px line, the strip 24 px | pixel row and column |
| Message text | 9 px from the box's left border, capitals 6 px below its top border | glyph extents |
| Number sign button | glyph 14 × 14 px, ending 6 px before the box's right border | glyph extents |
| Commit button | x 7–97 (91 px), y 162–184 (23 px); arrow part 15 px after a 1 px divider | pixel row and column |
| Amend | check box 13 × 13 px at x 110, y 167; label 4 px after it | pixel extents |
| Section headers | capitals of Related Items at y 197, of Changes at y 218: 21 px from one collapsed header to the next | glyph extents |
| Header buttons | "+" 13 px and "..." 13 px wide, 18 px from left to left; "..." ends 10 px before the right border; box under the pointer 18 × 18 px | pixel extents |
| Tree box | x 15–443 (429 px), its top border 16 px below the top of the header's capitals | pixel row and column |
| Tree rows | 20 px high; from the box's left border, the first chevron at 6 px, glyph at 19 px, text at 37 px; 16 px more for each level | glyph extents |
| Letter | centered 10 px before the scroll bar, which is 17 px wide (THEMEDARK-017) | glyph extents |
| Row buttons | undo glyph 12 px, "+" 13 px, then the letter; 17 px and 20 px from left to left | glyph extents |
| File tooltip | 55 px high for three lines, 15 px from line to line, text 7 px from the border | pixel row and column |
| Commit menu | 364 × 121 px, five rows and one separator; opens on the button's bottom border | pixel row and column |
| Section menu | 236 × 82 px, three rows and two separators | pixel row and column |
| File menu | 244 × 170 px, seven rows and two separators | pixel row and column |
| Message box without the "#" strip | 434 × 51 px | pixel row and column (observed) |
| List view | headings 20 px high; names 18 px after the glyph's left edge, Path 150 px after Name | glyph extents (observed) |
| Filter box | 426 × 21 px, 4 px below the header | pixel rows (observed) |

The three menus have the row height, columns and separators of CTXMENU-001 to CTXMENU-009.

## Edge cases

- **Very many files**: a tree of 100,000 rows scrolls as one of ten (GITBASE-020). Numbers in the headers are never
  cut.
- **The same file name in many folders**: the tree tells them apart; in the list view the folder does.
- **A name with characters that cannot be shown**, such as a line break: each is shown as a small box, and state and
  commands use a form that gives the exact name back (decision).
- **An empty new folder** is not a change; Git does not record folders (public documentation).
- **A file that only changed in its line endings or its permissions**: shown when Git reports it (decision).
- **The pointer on a section's header**: the 1 px line of GITCHANGES-006 (THEMEDARK-170).

## Out of scope

- Staging single lines or parts of a file. The product offers it in the comparison (public documentation); it is
  planned with L1 (GITLINK-018).
- Generated messages and reviews by an assistant; the button for them that published screenshots show.
- A summary of all changed lines in one view, which a newer version of the product has.

## Open questions

1. Should Commit All also commit new files that Git does not know yet? The window lists them, but the documentation
   describes a command that leaves them out. *Answered (operator, 2026-12-18):* yes, everything listed is
   committed.
2. Please try in the product, on a test repository: press Commit All with an empty message, and tick Amend with an
   empty message box. What happens? *Answered (observed, 2026-12-19):* GITCHANGES-035 and GITCHANGES-071.
3. Please capture the context menu of a folder and of the top row, and a folder row under the pointer.
   *Answered (observed, 2026-12-19):* GITCHANGES-052 and GITCHANGES-084.
4. Please capture the window after Show Filter, and after Switch to List View. *Answered (observed, 2026-12-19):*
   GITCHANGES-081 and GITCHANGES-082.
5. Please capture the window with no solution open, and with a solution that is in no repository. *Answered in part
   (observed, 2026-12-18):* after a solution is closed the window goes on showing its repository with all changes, and
   its commands work. Rustide shows the text of "No solution open" instead. *No repository (observed, 2026-12-19):*
   GITCHANGES-010.
6. What is the blue line above the Changes section? Please move the pointer slowly over the border between two sections
   and see whether the line appears and can be dragged. *Answered (observed, 2026-12-19):* it marks the header under the
   pointer; the pointer stays an arrow, so there is nothing to drag (GITCHANGES-006).
7. Please capture the window with two files staged and two not. *Answered (observed, 2026-12-19):* GITCHANGES-003,
   GITCHANGES-039 and GITCHANGES-053.
