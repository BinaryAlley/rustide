# Git in other features

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the product (not kept in the repository), through the specs named below;
https://learn.microsoft.com/en-us/visualstudio/version-control/git-browse-repository (page dated 2026-10-13: annotate,
comparing); https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page dated
2026-10-15: the comparison's shortcuts);
https://devblogs.microsoft.com/visualstudio/line-staging-interactive-staging/ (2022-02-17: marks in the editor);
https://learn.microsoft.com/en-us/previous-versions/ms181372(v=vs.80) (an older version, for another version control
system: what the padlock and the red check mark mean)

## Summary

Git shows up in places that belong to other features: glyphs in the Solution Explorer tree, marks beside changed lines
in the editor, the comparison of two versions of a file, and the author of each line. This spec says what the Git
feature provides there and what it needs from the other feature. Each part is a stage of its own, L1 to L4, built when
the extension point it needs exists ([shared-behavior.md](shared-behavior.md), Stages). The Git menu is in
[git-menu.md](git-menu.md), and the status bar in [status-bar.md](status-bar.md).

## Requirements

### How it connects

- **GITLINK-001** (L1 to L4) — The Git feature knows the other features only through extension points, and they do not
  know it: Solution Explorer takes glyphs, filters and menu rows from any provider, the editor margin takes marks from
  any provider, and a comparison takes two texts with titles from anyone (AGENTS.md rules 57 and 60). Without the Git
  feature they work as before and show nothing of Git (decision).
- **GITLINK-002** (L1 to L4) — All of them follow the one state of GITBASE-010. None reads the repository for itself
  (decision).

### L1: comparing

- **GITLINK-010** (L1) — **Compare with Unmodified** shows a file's last committed version and its present text side by
  side in a document tab (observed). It is run from the Git Changes window (a double click, GITCHANGES-054,
  or the context menu), the Git submenu of Solution Explorer and that of the editor (GITLINK-025).
- **GITLINK-011** (L1) — The comparison itself, with its colors, modes, navigation, commands and state, is a feature of
  the editor: [../editor/comparison.md](../editor/comparison.md) (COMPARE). It also serves SECTX-023, which compares any
  two files. This spec only says which texts Git gives it:

  | Opened from | Left | Right |
  |---|---|---|
  | a file in Changes | the staged version if there is one, else the committed one (inferred) | the present text, which can be edited |
  | a file in Staged Changes | the committed version | the staged version, read-only (inferred) |
  | Solution Explorer or the editor | the committed version | the present text |
  | a file of a commit (GITHISTORY-050) | the version before the commit | the version of the commit |
  | a file in conflict (GITCONFLICT-020) | the current or the common version | the incoming or the current one |
  | a new file | empty | the present text |
  | a deleted file | the committed version | empty |

- **GITLINK-012** (L1) — The tab's title is "Diff - " and the file's name (observed; changed 2026-12-26, before it named
  what is compared, which now stands above the texts, COMPARE-011 and COMPARE-012). For an older version the product adds
  the commit's short id (observed), and so does Rustide. Preview and reuse of the tab: COMPARE-013.
- **GITLINK-013** (L1) — The present text is that of the open document, unsaved changes included, and the comparison
  follows each edit; the comparing runs away from the UI thread (AGENTS.md rule 24; decision).
- **GITLINK-014** (L1) — A file that is no text, or larger than the editor opens, is compared as a whole only: a line
  says whether the two versions differ (decision; COMPARE-062).
- **GITLINK-016** (L1) — **Compare with Current Branch** (GITBRANCH-011) opens a list of the files that differ between
  two branches, as the tree of GITCHANGES-045, beside the comparison of the chosen one (public documentation).
  **Compare Commits** is the same for two commits. The tab, and which of the two is at the left, are in COMPARE-073 to
  COMPARE-077.
- **GITLINK-018** (L1) — **Staging parts of a file**, unstaging and undoing them are in COMPARE-080 to COMPARE-086. The
  Git feature does the work, and the comparison shows what is offered.
- **GITLINK-019** (L1) — Automation: the commands `git.compare-...` and those for parts of a file are in COMPARE-100 and
  COMPARE-103, what an agent may do and read in COMPARE-104 to COMPARE-106. What is compared and the differences are
  state of the comparison feature (COMPARE-101, COMPARE-102).
- **GITLINK-027** (L1) — **What Git tells of a committed version** (decision; for GITLINK-014 and COMPARE-061 to
  COMPARE-063). Asked for the version of a file in a commit, the Git feature answers with one of these:

  | Answer | When | What comes with it |
  |---|---|---|
  | a text | the bytes are text, as opening a file decides it (ENCODING-001 to ENCODING-005, ENCODING-021) | the text with its line breaks as they are, its encoding with or without a byte order mark, its line ending, size and date |
  | no text | they are not | why not, size and date |
  | too large | the version has more bytes than were asked for | size, if known, and date |
  | not there | the commit has no file of that path; a folder and a submodule are no files | nothing |
  | not readable | Git is not there, does not know the commit, lacks the content, or a filter that the file needs fails | what Git said |

  - The version is what a checkout would write: line endings, encoding, keywords and filters are applied, so that it can
    be compared with the file on the disk. The size is that of these bytes. When a filter that is not required fails, Git
    gives what it stores, for example the pointer of a large file, and that is then the version, as in a checkout.
  - Whoever asks sets the limit: 16 MiB for a comparison (COMPARE-062), 2 MiB for the change marks (GITLINK-032). Of a
    larger version nothing beyond the limit is read into memory, and Git is not even asked for one that it stores in more
    than three times the limit: no encoding makes a text smaller than that. The size is then the one that Git stores. When
    only a filter makes a version too large, its size is not known.
  - The date is that on which the commit was made, not that of the author; not known when Git does not give it.
  - Paths are taken literally. Where file names ignore letter case, another spelling names the file too (GITLINK-030).
  - The change marks need only the text, so they ask for nothing else. For them every other answer is no committed version
    (GITLINK-031). Undoing changes lets Git write the file itself, whatever it holds (GITCHANGES-062).
  - The comparison shows a version without a text as COMPARE-062 and COMPARE-063 say. When the commit has no such file,
    nothing is opened, and the message bar says that there is no text to compare. An open comparison that shows a text
    keeps it when the version of a later commit has none, and the message bar says the same; one that shows no text takes
    the new version, whatever it is. The message names neither size, date nor reason, because an agent can read the
    message bar and need not be allowed to read the file (COMPARE-105).
  - Git also tells whether a file on the disk is the same as a committed version: it is when Git would store both under
    one id, with the conversions of the path that the file has now. Not known when Git cannot read one of them. Two
    committed versions are the same when Git stores both under one id, whatever their paths are.

### L2: Solution Explorer

- **GITLINK-020** (L2) — **Status glyphs** fill the slot of SETREE-030, for files and for the folders, projects and the
  solution above them:

  | Glyph | Meaning | Source |
  |---|---|---|
  | blue padlock | known to Git and unchanged | capture for the glyph; meaning from an older version's documentation |
  | red check mark | modified | the same |
  | green plus | new | capture for the glyph; meaning inferred |
  | red disc with a dark bar | ignored by Git | observed |

  A renamed file shows the red check mark, a file in conflict a warning triangle (decision). In the operator's
  side-by-side comparison the blue padlock is 6 px wide and 8 px tall (2026-12-21). The green plus is a 5 × 5 px
  bright plus (`#83D583`, 1 px arms) inside a 7 × 7 px darker plus outline (`#4E4E4E`, 3 px arms) (operator, 2026-12-21).
  Rustide draws it in `status-plus.pcraft` on the 16 × 16 grid with edges on even coordinates and exports it at 8, 10 and
  12 pixels as well as the sizes of full icons, so that a status glyph drawn at 8 logical pixels is rendered crisp from
  the vectors at 100%, 125% and 150% display scaling, and from the 16 and 24 pixel exports at 200% and 300%. This answers
  question 16 of [../solution-explorer/tree.md](../solution-explorer/tree.md) as far as public sources allow.
- **GITLINK-021** (L2) — **A node above files** is judged by its own path: a folder shows the padlock while it is known
  and unchanged, even when a file in it is modified, new or deleted; a project and the solution show the state of their
  own file only (a project that is not loaded shows none, SETREE-042), so a project with a changed file in it has the padlock (operator, 2026-12-21, in a side-by-side
  comparison with the product; this answers open question 5, which had chosen otherwise). A solution folder and a node
  that is no file or folder, such as Dependencies, has no glyph (observed in the same comparison).
- **GITLINK-022** (L2) — The glyphs come and change without moving any row, as the slot is always kept (SETREE-008).
  Only visible rows ask for their glyph, so a solution of 111,000 rows scrolls as before (AGENTS.md rule 24; decision).
  While the first state is being read the slots are empty.
- **GITLINK-023** (L2) — The glyph's tooltip says the state in words, for example "Modified" (decision; the product
  says "Pending edit", "Pending add", "Checked in" and "Ignored", observed). A staged file looks like any other modified
  one (observed). The rows of
  `solution-explorer.tree` carry the state as `status` (AGENTS.md rule 61; decision).
- **GITLINK-024** (L2) — **The pending changes filter** (SETOOL-011) shows only the files that have changes, with the
  nodes above them (public documentation). It follows the state as files change, and the search works inside it
  (inferred). The Solution Explorer feature offers the filter, and Git gives it the files.
- **GITLINK-025** (L2) — **The "Git" submenu** of the Solution Explorer context menus (SECTX-018, SECTX-020 and
  others), and of the editor's context menu, holds (observed for the editor): Commit or Stash..., Undo Changes; a line;
  View History, Compare with Unmodified..., Blame (Annotate); a line; Ignore and Untrack item. Rustide puts Stage or
  Unstage before Undo Changes for a file (decision). A folder has only the first two and View History (observed). For
  the solution, a project and a folder: Stage, Undo Changes and View History for everything under them, and for the
  solution also Commit or Stash... (inferred). The rows are the commands of GITCHANGES-090 with the node's path, and
  follow their stages. In the editor's menu (operator's capture 2026-12-30-11-23-30) Stage Selected Range and Revert
  Selected Range stand above Ignore and Untrack item, and a line and Copy Permalink below it. Where Git has no rows, as
  outside the repository, the submenu is dimmed and never red (NOTDONE-007). While the repository is read for the first
  time, the rows of what lies in it are there as soon as its folder is known; their commands say themselves that they
  cannot run yet (decision).
- **GITLINK-046** (L2) — **Stage Selected Range and Revert Selected Range** (labels, order and icons from the operator's
  capture 2026-12-30-11-23-30; the rest is decision). `git.stage-selected-range` and `git.revert-selected-range` act on
  what changed since the last commit in the lines of the selection, or in the line of the caret: added and changed lines
  as COMPARE-083 divides a difference, and lines that were removed directly above or below. Several differences are taken
  at once. They are disabled where nothing in these lines has changed, where the marks are not those of the last commit
  (EDITOR-135), and with several carets.
  - Staging does what COMPARE-080 and COMPARE-086 say, for all lines together or for none; lines that are staged already
    are passed over, and when all of them are, that is said. An unsaved document is asked about first as for every
    staging (GITBASE-050). After Don't Save the file on the disk counts: when the selected lines are not the same there,
    nothing is staged, and it is said.
  - Reverting asks first (operator, 2026-12-30), with the question of COMPARE-108: the same kind, answers, buttons and
    permission, and the same checks when it is answered. It comes once the version of the last commit is read. When the
    lines are of several differences, it names the selected lines.
  - Then it puts the lines of the last commit back into the document, as one step that can be undone, and writes nothing to
    the disk. When nothing differs from the last commit any more, the document is also written like that version, with its
    encoding and line endings, as COMPARE-082 says for Undo Change, and Undo takes that back with the step.
  - The version of the last commit is read in the background. When the text has changed by then, when the branch has moved
    to another commit, or when the document was closed, nothing happens, and it is said. For reverting that holds until the
    question is answered.
  - An agent needs for reverting the permission Discard Unsaved Work, as for `git.undo-difference`, and none for staging.
    Both files, by their names and by where they lead, must be open to it (COMPARE-105). For a file outside its folders,
    also behind a link, it gets the sentence of MCPOPTIONS-059, and for one in `.git` that of the closed folder
    (MCPOPTIONS-054), before any other reason, also where the command would be dimmed anyway; Copy Permalink does the same.
    It gets the number of an operation, under which `editor.agent-commands` says how it ended; that of reverting ends once
    the question is open. Staging then goes on as an operation of Git (`operations` in the state `git.repository`).
- **GITLINK-047** (L2) — **Copy Permalink** (place from the operator's capture 2026-12-30-11-23-30; the rest is
  decision). `git.copy-permalink` puts on the clipboard the address of the lines of the selection, or of the caret's line,
  at the hosting service, for the commit that is checked out, so that the link shows the same lines for good. The service
  is that of the remote that the branch follows, or else of the only one, or of `origin`. Its address is the one that Git
  really uses, after `insteadOf` in Git's settings. The form is that of the service, which the host of the address tells:
  `github` or `gitlab` is one of the names that the host consists of, as in `github.com` and `gitlab.example.org` but not in
  `mygithub.com`, or it is `bitbucket.org` (a Bitbucket
  server of one's own has other addresses, so there is no link), and Azure DevOps at `dev.azure.com`, `ssh.dev.azure.com`
  and below `visualstudio.com`. The link always goes to the host of the remote itself. It keeps the port of an `https`
  address; the port of an SSH address is left out, because it is not that of the pages. The path is that in the commit, with everything
  escaped that has a meaning in an address. Lines are counted as the commit has them: the ones that were added since are
  left out, and when all of them were, the link is that of the file. It is disabled without such a remote, without a
  commit, and for a file that the commit does not have. The version of the commit is read in the background, and an agent
  gets the number of an operation for it as in GITLINK-046. No user name, password, query or fragment of the remote's
  address comes into the link, and nothing is sent to any server. An agent needs no permission, as for every other command
  that copies, and the file must be open to it.
- **GITLINK-026** (L2) — A file renamed, moved or deleted in Solution Explorer is renamed, moved or deleted on disk as
  ever. It is not staged by itself (GITCHANGES-066) (inferred).

### L3: editor margin

- **GITLINK-030** (L3) — **Marks for lines that differ from the last commit.** For files Git knows, the editor shows in
  its margin and scroll bar which lines were added, changed or deleted since the last commit, and tells saved from
  unsaved changes (public documentation). It is the default way of change tracking, "Git changes" (EDITOR-007); the
  looks are in EDITOR-133 and EDITOR-008. The editor's state says what a file is really compared with (EDITOR-135).
- **GITLINK-031** (L3) — One column, one kind of marks: each file has either these or those of "File changes", never
  both (EDITOR-134). The Git feature gives the editor, for each open file, the ranges of added, changed and deleted
  lines, each result with the version of the text it was computed for (AGENTS.md rule 25), or says that the file has no
  committed version (decision).
- **GITLINK-032** (L3) — The committed text is read once for each file and commit; the differences are worked out in
  Rustide after each edit, away from the UI thread, so typing never waits (AGENTS.md rule 24; decision). The committed
  text is decoded as the editor decodes a file: a UTF-8 byte order mark is removed and UTF-16 is decoded by its mark, so
  a file saved with a mark compares equal to the editor's text and shows no marks when nothing changed (operator,
  2026-12-22).
- **GITLINK-033** (L3) — A click on a mark, or Alt+F8, opens a view in the text under the change (observed) with the
  comparison against the last commit. The view is in COMPARE-087 and COMPARE-088. The tooltip of a mark says "Added" or
  "Deleted" and the shortcut (observed). It needs L1 and comes after it.
- **GITLINK-034** (L3) — Files outside the repository, ignored files and new files get the marks of "File changes"
  (EDITOR-134). Files above the size the editor colors have no marks (decision).

### L4: annotate

- **GITLINK-040** (L4) — **Blame (Annotate)** shows, left of the text, for each line its last commit: the commit's short
  id as a link, author and date (observed). Lines of the same commit that follow each other form one block, which shows
  it once, at its first line (observed). The blocks have two fills in turn, and the block with the caret's line a blue
  one (observed; #383838, #252526 and #007ACC, the column 200 px wide). The column is at the left edge, before the
  indicator margin, and grows with the zoom (decision). The date is that of the author, in the computer's time zone, as
  year, month and day; a name that is too long is cut off (decision).
- **GITLINK-041** (L4) — It is run from the context menus of the Git Changes window (capture), Solution Explorer and
  the editor (observed), and opens a tab of its own, whose title holds the file's name, the commit and "(Annotated)";
  its text cannot be changed and has no change marks or reference counts (observed). Running it again goes to that tab,
  and closing the tab ends it (inferred). It is disabled for a file without commits and for one that is no text (public
  documentation). Decisions:
  - The tab shows the file as it was when the command ran, with the changes that are not saved. Running it again
    brings the tab up to date, with the caret in its line.
  - When another commit is checked out in the repository of the file, the notes are read again for the same text, and the
    title follows. While another repository is shown, the notes stay (GITBASE-104). When that
    fails, for example because the new commit does not have the file, the notes go and the tab says why above the text.
  - The command itself is disabled only without a usable repository or a commit. For a new or deleted file the menu rows
    are disabled where the menu knows of it, and otherwise the command says in the message bar why it opens nothing.
  - Agents are told the title without the commit where titles are listed, unless they may read closed files.
  - Whether a file is text is found out when it is read, so for one that is none the command says so in the message bar
    and opens nothing. The same holds for a file above 16 MiB.
  - A row in a menu annotates the file that it is for, as it is now, also in the files of an older commit.
  - Without a `path` it takes the active document, or the file of the active tab with notes.
  - The menus know that a file is new, also when it is staged already, and that it was deleted; the row is disabled then,
    in the Git Changes window too.
  - The title and the tooltip show a mark in a name that changes how text is written as GITBASE-090 says.
  - The tab's tooltip names the file's path and, below it, the whole id of the commit, because the title is cut off at the
    usual width of a tab. Agents are told tooltips of tabs nowhere; the state has the id for those who may have it.
  - The text is a version, not an open document, so an agent copies from it by COMPARE-105. Its commands on the text of the
    tab, dropping the selected text elsewhere too, first look up in the background where the file's path leads now. When it
    is closed by then, or another tab is the active one, nothing is copied or changed and the status bar says why. That the
    text cannot be changed is said at once. A person's command looks up nothing.
  - A file is found by its path as it is written there. An open file whose path is spelled in an unusual way, which Git
    does not take for one of the repository, is one that is not in the repository.
- **GITLINK-042** (L4) — Lines changed since the last commit show "Not committed" (decision; the product "Local",
  observed). Rustide compares the text of that commit with the shown one for it, so line endings and the encoding make
  no line a changed one (decision). Neither does white space at the beginning or the end of a line: such a line keeps
  the commit that it had (observed 2026-12-27). The empty line behind the last line break has no note.
- **GITLINK-043** (L4) — A click on the id shows the commit's details in a tab (observed; GITHISTORY-050), from
  stage 6 on. A block's tooltip gives the whole id, author and committer with e-mail addresses and dates, whether the
  lines were added or changed, their numbers, the repository's and the file's path, and the whole message (observed).
  Its context menu holds "View Commit Details"; "View History", "Compare with Previous..." and "Annotate This Version"
  (observed). Decisions:
  - The id shows a hand pointer and is underlined under the pointer. The click runs
    `git.open-commit-details-in-new-tab`, as "View Commit Details" does. A press beside the id is one in the margin.
    Both name the file of the note as `path`, as it was called in that commit, so the details open with it. For an agent
    that cannot name the file, "View Commit Details" has no path and the details open with the topmost file (decision,
    2026-12-27).
  - The tooltip is that of the whole block, and wraps at the usual width of tooltips. The numbers are those of the lines
    in the tab. The path is the one that the file had in the commit. Of a message above 2,000 characters or 30 lines the
    beginning is shown, with "..." after it. What Git still has to be asked for is read when the pointer rests on the
    block, and the tooltip gets it as soon as it is there; until then it says what the note is made of.
  - Lines count as added when the version before has no lines in their place, and as changed otherwise. When the versions
    cannot be compared, this is left out.
  - The tooltip of lines that are not committed says so, with their numbers and the path. In their menu only "View
    History" can be used. Lines that Git has not told of have neither.
  - "View History" is about the file of the tab under the path that it has there, and is disabled while another repository
    is shown (GITBASE-104). The other two rows are about the version
    of the block's commit, under the path of that time.
  - "Annotate This Version" runs `git.annotate-version` with `path` and `commit`. It opens the text that Git has stored
    for that version with its notes, in a tab for each version. That stays as it is when another commit is checked out.
    Its title is made as that of the other tab. The row is disabled when the path in that version is not valid text,
    because Git cannot be asked about it (decision, 2026-12-27).
- **GITLINK-044** (L4) — The notes appear in parts, from the visible lines on, and the work can be cancelled
  (decision). They need an extension point for a margin with text in the editor. Decisions:
  - Git is asked about the version of the last commit, never about the file on the disk, and the text that it has
    stored is read without conversions, so that it starts no program that the repository names (GITBASE-097). A file for
    which the repository names a filter, and one in an encoding in which Git takes the lines apart elsewhere, are not
    annotated, and the message bar says why.
  - A file that was moved as a whole keeps the notes from before. Commits that the user's `blame.ignoreRevsFile` names
    are looked past, as Git does.
  - Where the history on this computer begins because it was fetched only in part, the lines can be older than the commit
    that is named; the date has `≤` before it then.
  - When Git ends without having told of every line, the lines keep their empty notes and the tab says why above the
    text.
  - In a text of 100,000 lines with a note beside each, going to any line is drawn within 16 ms at the 99th percentile, and
    scrolling drops no frame at 60 Hz.
- **GITLINK-045** (L4) — Automation: `git.toggle-annotate` (`path`); the notes are a long state, `git.annotations`, for
  the active document, one item for each line. An item has the line's number and either `isCommitted: false` or the
  commit with author, e-mail address, date and first line of the message, the path and the line that it had there. While
  Git reads, `isReading` is true and lines that it has not told of have `isCommitted: null`. An agent gets the state only
  when the file is open to it, and a path from before a move only when that is open to it too (decision).
  `caretNote` is the block with the caret's line, or null without a note there: `firstLine`, `lastLine`, `tooltip`, which
  is what the tooltip says, and `contextMenu`, the rows of its menu. For an agent the tooltip leaves out a path that is
  closed to it, the repository's path when that is outside its folders, and whether the lines were added or changed when
  the path of the version before is closed to it. The rows that name a closed path are disabled for it, without the path
  (decision). An earlier path that is not valid text is told to an agent in the quoted form of GITBASE-090 when the
  deepest folder above it that has a readable name is open to it. The agent cannot name such a file, so the rows for that
  version stay disabled for it (decision, 2026-12-27). The path of the file in the state and in the identifier of the tab
  has the separators of the system, so that it compares equal to that of the open document. The path of a line is one in
  the repository, below its top folder, and has slashes as in every state of Git. An agent for which the file of the tab
  is outside its folders is told nothing of the tab's notes, not even that there are any (decision, 2026-12-27). In
  `problem` it reads only that Git could not tell who changed the lines (GITBASE-104). Without `path` the command checks
  the active document as if it had been named, before anything else is said about it.

## Edge cases

- **The same file open twice**, for example in two tabs: both show the same marks.
- **A branch is switched** with files open: glyphs, marks and notes are worked out again for the new commit, and the
  old ones are dropped, not shown for the wrong text (GITBASE-015).
- **A linked file from outside the repository**: no glyph, and the marks of "File changes" (EDITOR-134).

## Out of scope

- The comparison's own look and commands ([../editor/comparison.md](../editor/comparison.md)), and the merge editor (GITCONFLICT-040).

## Open questions

1. Please capture Solution Explorer in a test repository with one changed, one new, one ignored and one staged file,
   with their project expanded, and rest the pointer on each glyph to see its tooltip. *Answered in part (observed,
   2026-12-19):* a changed file has a small red check mark, a new one a green plus, also after a rename, an unchanged
   one the blue padlock; unsaved edits already count as a change. *Answered (observed, 2026-12-19):* ignored and staged
   files and the tooltips are in GITLINK-020 and GITLINK-023.
2. Please capture the open Git submenu in the context menus of a file and of the solution in Solution Explorer, and of
   the editor. *Answered for the solution (observed, 2026-12-18):* Commit or Stash..., Undo Changes, —, View History,
   Compare with Unmodified..., Blame (Annotate), —, Ignore and Untrack item. *For the editor and a file in
   Solution Explorer (observed, 2026-12-19):* the same rows (GITLINK-025).
3. Please capture the editor with one added, one changed and one deleted line in a file that has commits, before saving
   and after. Published screenshots show most of it (EDITOR-133); open are changed lines after saving and deleted ones
   before. *Answered in part (observed, 2026-12-18):* a changed line has a blue bar of slanted stripes, #0078D4 and 5 px
   wide, which is only outlined until the file is saved; an added one a solid green bar; in a file without any commit
   the outline is gold. All are repeated in the scroll bar. *Answered (observed,
   2026-12-19):* where lines were deleted, a small triangle, 7 px wide and 9 px high, #DF6262, points at the text from
   the margin, on the border between the two lines; the scroll bar has a mark of that color there. Not saved, both are
   outlines only.
4. Please capture a file with Blame (Annotate) on, and a comparison opened by a double click in the Git Changes window.
   *Answered (observed, 2026-12-19):* GITLINK-040 to GITLINK-043 for the first. The comparison has the file's name and
   "(Working tree)" above the text, and in the line over it the previous and next difference, the number of changes, of
   deleted and of added lines, "Stage All" and "Undo All", and at the right "Show Staging Controls", "Summary" and a
   gear. The gear's menu: "Inline Mode" (Ctrl+\, Ctrl+1), "Side-By-Side Mode" (Ctrl+\, Ctrl+2), "Left File Only"
   (Ctrl+\, Ctrl+3), "Right File Only" (Ctrl+\, Ctrl+4), a line, "Ignore Trim Whitespace" (Ctrl+\, Ctrl+Space) and
   "Auto-Synchronize Views" (Ctrl+\, Ctrl+Down Arrow), both on.
5. For the operator: should a folder, a project and the solution show the red check mark when anything under them has
   changed, although the product does not (GITLINK-021)? *Answered (operator, 2026-12-21):* no; match the product: a
   folder keeps the padlock, a project and the solution show their own file's state only, and a solution folder has no
   glyph.
6. For the operator: GITLINK-027 calls a version of more than 2 MiB too large, although opening a file has no limit. Should
   a comparison take larger ones, and up to which size? *Settled (2026-12-26):* a comparison takes up to 16 MiB; the change
   marks keep their limit.
7. What does the tab of Blame (Annotate) say when its title is long, what is its tooltip, and which file does a click on
   a commit's id show first?
   **Observed 2026-12-27:** The captures are kept in `plan/inspiration/observer-2026-12-27/`.
   - **Title:** the file's name, a semicolon, the short id of the last commit of the branch, a space and "(Annotated)":
     "Tree.cs;82d3ed4a (Annotated)". It is the checked out commit, not the last one that changed the file
     (2026-12-27-09-29-29.png). A long one is cut in the middle, so that its end stays: "OrchardInvent...eb (Annotated)"
     keeps only two letters of the id (2026-12-27-09-30-32.png). Ordinary documents are cut in the same way. Tabs did
     not get narrower with seven of them open; whether they do when the row is full was not seen.
   - **Tooltip:** the whole title, without the folder: "OrchardInventoryReportForTheWholeSeason.cs;5a05b6eb (Annotated)"
     (2026-12-27-09-30-50.png). An ordinary document's tab shows its full path instead.
   - **A click on an id** opens the tab "Commit 9de392e7" among the documents. It shows the topmost file of that
     commit's tree, here `.gitignore`, and not the annotated file, which was the fourth of five; nothing in the tree
     points to the annotated one (2026-12-27-09-29-52.png). The pointer changes its shape over the id, and its tooltip
     is "View details".
   - **A commit opened from the history** by a double click shows the topmost file too: `Alley.cs` of `Alley.cs`,
     `Tree.cs` and `Zone.cs`. It opened in the lower half of the Git Repository window, headed "Commit 0c0c19f9", not in
     a tab (2026-12-27-09-28-53.png).
   - **White space:** the lines that had only more spaces at the start or at the end kept the note of their old commit;
     the one with more spaces inside and the added one had "Local". "Ignore Trim Whitespace" was on in comparisons;
     whether that matters was not tried. GITLINK-042 does not say what such lines show.
   - The column was 144 px wide at 90% editor zoom, with the fills of GITLINK-040, where 200 px are given: differs.
