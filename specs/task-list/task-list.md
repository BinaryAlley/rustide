# Task List

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme
Observer: the operator's captures of 2026-12-22, read by an agent session
Sources: seven captures of the window, its scope list, its search box, its context menu with both submenus and the
tooltip of its toolbar button, two captures of the View menu, and one of the options page Environment > Task List (none
kept in the repository); public documentation: https://learn.microsoft.com/en-us/visualstudio/ide/using-the-task-list
(page dated 2026-10-08), and the reference page of the options page, "Task List, Environment, Options Dialog Box", as
the site's search still quotes it (the page itself now leads to the article above)

## Summary

The Task List shows the comments of the solution that begin with a token such as `TODO` or `HACK`, one row for each: a
list of the things somebody left to do, with the project, file and line of each. A user opens it to see what is still
open, narrows it to a project or a document, searches it, and goes from a row to its line. Which words are tokens, and
how urgent each is, is the user's choice.

The captures show the operator's own solution. Nothing of it is in this file: every name and comment here is a sample of
our own.

Each requirement names its source: **observed** (the captures), **documented** (public documentation), **inferred**, or
**decision**. Stage 1 is the window with everything that the captures show working. Stage 2 is what needs a control or
a service that Rustide does not have yet; each such requirement says what is missing.

## Requirements

### Layout

- **TASKLIST-001** (stage 1) — A tool window titled "Task List" (observed). It opens with View > Task List, Ctrl+W, T
  (observed) or Ctrl+\\, T (documented), as a tab at the bottom, between the Error List and Find Symbol Results
  (observed). From top to bottom: the title bar, a toolbar, the column headings, and the tasks, which fill the rest
  (observed). The row of the View menu has an icon (observed; MENUBAR-024).
- **TASKLIST-002** (stage 1) — **Toolbar**, left to right (observed):

  | # | Control | Stage |
  |---|---|---|
  | 1 | Scope: a drop-down box, 150 px wide, showing "Entire Solution" (TASKLIST-035) | 1 |
  | — | separator | |
  | 2 | Clear All Filters: a funnel with a red cross (TASKLIST-037) | 1 |
  | 3 | Search box "Search Task List", at the right end (TASKLIST-036) | 1 |

  The button is drawn in dark gray while there is nothing to clear (observed), and has the checked look while there is
  (inferred from ERRORLIST-002). In a narrow window the search box shrinks first, as in the Error List (ERRORLIST-002).
  The captured search box has an arrow at its right end that opens a list below it, which was empty (observed). That
  list, of the texts searched for before, is stage 2: the search box of toolbars has no list yet, and the arrow is not
  drawn until then.
- **TASKLIST-003** (stage 1) — **Columns**, left to right (observed for those shown at first and for the order of the
  menu; "content" documented or inferred):

  | Id | Heading | Content | Width at first | Shown at first |
  |---|---|---|---|---|
  | `priority` | (none) | the glyph of the priority (TASKLIST-012) | 38 px | yes |
  | `description` | Description | the comment's text from the token on | what is left | yes |
  | `project` | Project | the name of the file's project | 150 px | yes |
  | `project-rank` | Project Rank | the place of the project among those it depends on (documented) | — | no; stage 2 |
  | `path` | Path | the folder of the file, in full | 300 px | no |
  | `file` | File | the file's name without its folder | 150 px | yes |
  | `line` | Line | the line of the token, counted from 1 | 50 px | yes |
  | `column` | Column | the place of the token in its line, counted from 1 as in the Error List | 60 px | no |

  The widths of the columns shown at first are measured; the others are decisions. Project Rank needs the references
  between the projects, which the session does not give to features yet, so its row of the menu is there in the
  not-implemented red (AGENTS.md rule 30).
- **TASKLIST-004** (stage 1) — **Rows** are those of the Error List: one line of text each, all of one height, text that
  does not fit ends with "...", no lines between rows (ERRORLIST-004; observed for the file names that are cut off).
  The tooltip of a description shows its whole text, and that of a file its full path (decision, revised 2026-12-23).
- **TASKLIST-005** (stage 1) — **Empty texts**, as in the Error List (ERRORLIST-005; decision, our words): "Looking for
  task comments..." while the files are read for the first time and nothing is found yet, "No task comments." when
  everything is read and there is none, "No task matches the filters." when the scope or the search hides all of them.
  Without a solution and without an open document the list is blank.
- **TASKLIST-006** (stage 1) — **The title names the scope** (observed 2026-12-23, open question 5). With the scope
  "Entire Solution" the title bar says "Task List". With another one the scope follows after a dash: "Task List -
  Current Project (Shop.Core)", with the project of the active document in parentheses; "Task List - Current Document
  (Orders.cs)", with the name of that document; "Task List - Changed Documents" and "Task List - Open Documents". While
  no document is active, or the active one belongs to no project, there are no parentheses (decision). The tab and the
  name on the edge of the main window stay "Task List" (observed). The title changes together with the rows, so that it
  never names another scope than the one they show (decision). The state of the window gives it as `title`.

### What a task is

- **TASKLIST-010** (stage 1) — **The files.** The list is of the files of the open solution, those of its projects and
  those in its solution folders, and of every other document that is open, while it is open (decision; the
  documentation speaks of "your code"). A file takes part when its language says where its comments are, through the
  language extension point (AGENTS.md rule 57); a file of another kind has no tasks. Today that is C#. Where a
  comment begins and ends is decided by the language's grammar, so a `// TODO` inside a string is no task (decision).
- **TASKLIST-011** (stage 1) — **A task** is a line of a comment that begins with a token (documented: the comment
  marker, the token, the text). Before the token there may be the comment's marker, white space, and, on a further line
  of a comment of several lines, an asterisk with white space around it. The token ends there: the next character is
  not a letter, a digit or an underscore, or the line ends, so `// TODOS` is no task (decision). Capitals do not
  matter: `// todo: ask` is a task (documented in the article; the older reference page says that they matter in C#,
  and the newer text wins: decision). A comment of several lines has a task for each of its lines that begins with a
  token (decision). Documentation comments are comments (decision).
- **TASKLIST-012** (stage 1) — **What a task has**: the description, which is the text of its line from the token on
  as it is written, without the white space at its end and without the marker that ends the comment, such as "TODO:
  check the total" (observed: rows begin with the token and a colon); the file; the project, the first one by name that
  the file belongs to, or none; the line and the column of the token's first character; and the priority of its token:
  High, Normal or Low (documented). The glyph of High is a red exclamation mark (observed on the options page), that of
  Low a light gray arrow that points down (observed 2026-12-23, open question 3), and Normal has none (observed).
- **TASKLIST-013** (stage 1) — **The tokens** are the setting `task-list.tokens` (TASKLIST-070), a list of names with a
  priority each. At first: HACK, TODO and UNDONE with Normal, UnresolvedMergeConflict with High (observed on the
  options page; documented for the names). When the list changes, every file is looked through again with the new
  tokens, and the list follows without a restart (AGENTS.md rule 57).
- **TASKLIST-014** (stage 1) — **Limits** (decision). A description is cut after 1,000 characters and ends with "..."
  then. At most 100,000 tasks are kept, the first ones in the order of TASKLIST-030; the state says that some are
  left out (FINDFILES-041). Within one file, too, finding stops once there are more tasks than that, so that a file
  made of task comments does not fill the memory (decision, 2026-12-23). A file that cannot be read as text has no tasks, and the state counts it; so does a file
  of more than 64 MiB, which is not read.

### Keeping the list up to date

- **TASKLIST-020** (stage 1) — **Looking for tasks happens in the background**, never on the user interface thread
  (AGENTS.md rule 24): reading files, finding comments, sorting and filtering many tasks. It begins when the list is
  first asked for: when the window is drawn, or when one of its commands runs (TASKLIST-061). Before that nothing is
  read, so that a solution opens no slower with this feature (decision). From then on it goes on for as long as Rustide
  runs, also while the window is hidden.
- **TASKLIST-021** (stage 1) — **Open documents** count as they are, with their unsaved text (decision). After an edit
  the document is looked through again a short while after the last key, from its snapshot; until then its tasks stay
  on their lines, moved with the edits (AGENTS.md rule 25). Each answer belongs to
  the snapshot it was worked out for. When the text has changed since, its tasks are moved forward with the edits
  made since then, also with those made while the document was looked through for the first time, and they stand
  there until the answer for the newer text comes (revised 2026-12-23).
- **TASKLIST-022** (stage 1) — **Files that are not open** are read from the disk: when looking begins; a short
  while after the solution's tree has changed; and each time the command View > Task List runs (decision). Then only
  a file whose size or time of last change is another one than when it was read is read again. A file that another
  program changes in between shows its new tasks at the next of these moments. The file of a document that is closed
  is read again at once, and no other file for it; a document that is saved stays open, so its text counts as before
  (TASKLIST-021; decision, revised 2026-12-22).
- **TASKLIST-023** (stage 1) — When the solution closes, its tasks go; those of a document that is open without a solution
  stay (decision; RECENTSLN-008 closes the documents too). Tasks of a file that leaves the solution go, and those of a new
  one come.
- **TASKLIST-024** (stage 1) — **Speed.** A file in which no token occurs at all, as plain text, is not parsed (decision);
  so the first look costs little more than reading the files. Only what changed is looked through again
  (TASKLIST-021, TASKLIST-022), and while the tasks of an edited document stay as they are, the list and its rows are
  not worked out again (decision, 2026-12-24). Typing in a document never waits for the list (AGENTS.md rule 46). The list stays
  quick with 1,000 projects, with a file of 100,000 lines, and with 100,000 tasks.
- **TASKLIST-025** (stage 1) — **A look can be stopped** (decision, 2026-12-23). When the solution closes while its
  files are looked through, or when every file is to be looked through anew, the look that runs stops before the
  next file, and nothing of what it found is shown. The new look does not wait for it. A look at single documents
  stops for a look at every file too, which has them in it, but not the other way round. The files that the stopped
  look had finished are not looked through again as long as they have not changed since, the tokens are the same, and
  they are open to agents or not as they were then (decision, 2026-12-24). So the list comes to an end while a large
  solution loads and its tree changes again and again.

### Order, columns, scope and search

- **TASKLIST-030** (stage 1) — **Order at first**: by priority, High, Normal and Low, before anything else
  (observed 2026-12-23, open questions 1 and 3); within a priority by project, then by the file's path, then by line,
  and tasks without a project last (decision; ERRORLIST-015). Names and paths are compared without regard to capitals.
- **TASKLIST-031** (stage 1) — **Sorting.** A click on a heading sorts by that column (documented): upwards at first,
  downwards with the next click, and with the third the order of TASKLIST-030 is back (decision, as the lists of
  results; FINDFILES-090). A small arrow in the heading shows the direction. Lines and columns sort as numbers, texts
  without regard to capitals, the priority column as High, Normal, Low, and what is equal keeps the order of
  TASKLIST-030 (decision). The sorting is kept while Rustide runs. Holding Shift to sort by a further column
  (documented) is stage 2: the shared list shows one sorted column.
- **TASKLIST-032** (stage 1) — Dragging the line between two headings changes a column's width, and the widths are
  remembered (ERRORLIST-017; inferred). Dragging a heading to another place moves its column (documented; asked for by
  the operator, 2026-12-24). Both work as [../shell/list-columns.md](../shell/list-columns.md) says (LISTCOL-001 to
  LISTCOL-012).
- **TASKLIST-033** (stage 1) — **Show Columns** of the context menu is a submenu with a row for each column of
  TASKLIST-003, in that order, the first one named "Priority", with a check mark for each column shown (observed).
  Choosing a row shows or hides its column. The choice is remembered for the IDE (inferred).
- **TASKLIST-034** (stage 1) — **Lock column widths** of the context menu has a check mark while it is on, and then no
  column can be dragged wider or narrower (observed for the row; FINDFILES-074).
- **TASKLIST-035** (stage 1) — **Scope** (observed for the rows and their order): "Entire Solution", every task;
  "Current Project", those of the project of the active document; "Current Document", those of the active document;
  "Changed Documents", those of the open documents with unsaved changes; "Open Documents", those of all open
  documents (the meanings are decisions, as FINDFILES-072 and ERRORLIST-019). The list follows when the active
  document, the open documents or what is unsaved changes. The box shows the chosen row. Its list marks no
  row with a check mark (observed 2026-12-23, open question 5). The scope is "Entire Solution" each time Rustide starts
  (decision).
- **TASKLIST-036** (stage 1) — **Search** (observed for the box; the rest as ERRORLIST-022 and FINDFILES-072): the box
  shows only the tasks that have its text in one of the columns shown, without regard to capitals, while the user
  types. The glyph of the priority is no text, so its column is not searched (decision). The order stays. Esc in the box empties it; Esc in an empty box goes to the active document, as everywhere
  (DOCK-059).
- **TASKLIST-037** (stage 1) — **Clear All Filters** (observed for the button and its tooltip, "Clear All Filters")
  sets the scope back to "Entire Solution" and empties the search box (ERRORLIST-020). It is enabled while the scope is
  another one; a text in the search box alone does not enable it (FINDFILES-072; decision).
- **TASKLIST-038** (stage 1) — **Grouping** of the context menu is a submenu with the rows Priority, Project, Path and
  File (observed; none was checked). Each row switches a level of groups on or off, and the levels stand inside each
  other in the order in which they were switched on, so a new one is always the innermost (observed 2026-12-23, open
  question 2; FINDFILES-088). Project and then Priority gives the projects with the priorities inside, and choosing
  Project again then leaves the groups of Priority. The rows of the submenu show that order: first the levels that are
  on, with a check mark, from the outermost to the innermost, then the others in the order above (observed). A group has
  a row with its name in bold and the number of all tasks in it in parentheses, such as "Shop.Core (12)", and can be
  collapsed and expanded like a tree node. What is inside a collapsed group has no row, its groups included; a group
  inside keeps whether it is collapsed (decision). The name begins at the left edge of the list, before every column,
  with the triangle before it, and each level begins a step further right; the columns with their headings move to the
  right to make room (observed; THEMEDARK-482). Groups stand in the order of their names, those of Priority as High,
  Normal, Low, and the tasks inside keep their order or sorting. The group of the tasks without a project is named "No
  project" and comes last. A group of File is one file: two files with the same name in two folders are two groups. The
  grouping is remembered for the IDE (inferred). Commands and states name a group by what it has in its column: the name
  of the priority or of the project, nothing for the tasks without a project, the folder, or the whole path of the file.
  A group inside another one is named by the name of that one, " > " and its own, such as "Shop.Core > High" (decision).
- **TASKLIST-039** (stage 1) — Scope, search, sorting and grouping change only what is shown. They never change a
  file, and the state `task-list.entries` keeps listing every task (decision).

### Using a task

- **TASKLIST-040** (stage 1) — **Selecting** is that of the shared list: a click selects a row, Ctrl+click adds or
  removes one, Shift+click selects a range, and the arrow keys, Page Up, Page Down, Home and End move the selection
  (ERRORLIST-025; inferred). A click on a task only selects it (decision). The selection is kept by task, so it stays
  on its task when rows above it come or go.
- **TASKLIST-041** (stage 1) — **Going to a task**: a double click (documented) or Enter (inferred) opens the file with
  the caret before the token and moves the focus into the document. For a document that is open with unsaved changes
  that is the token's place in the text as it is now. A task whose file no longer exists opens its document, which
  says why the file could not be read, as an entry of the Error List does (ERRORLIST-026, OUTPUT-052; decision,
  revised 2026-12-22); a path that no editor can open is refused with a message. A group row opens nothing; Enter and
  a double click collapse or expand it (decision).
- **TASKLIST-042** (stage 1) — **Next Task and Previous Task**, in the View menu (observed; no shortcut) and the context
  menu (observed), select the task after or before the selected one, in the order shown, and go to it as
  TASKLIST-041 does (documented). Without a selection they take the first or the last one; at an end they begin again
  at the other (inferred, FINDFILES-035). Tasks in a collapsed group are passed over, and so is a task whose file no
  editor can open. When no task is left, nothing happens and the status bar says so: "The Task List shows no task."
  (decision, our words), unless that would tell automation of tasks that it is not given (TASKLIST-075).
- **TASKLIST-043** (stage 1) — **Copy**, Ctrl+C in the list (observed in the context menu, with its icon), writes one
  line for each selected task to the clipboard, in the order shown: the cells of the columns shown, from left to right, with tabs between
  them, the priority as its word (decision). It is disabled while no task is selected.
- **TASKLIST-044** (stage 1) — **Context menu** of a task and, the same, of a heading and of the empty part of the list
  (observed): Show Columns ▸, Grouping ▸, Lock column widths, a separator, Copy "Ctrl+C", a separator, Next Task,
  Previous Task. Shift+F10 and the menu key open it too (CTXMENU-010).
- **TASKLIST-045** (stage 1) — **Places in the navigation history**, as with the Error List (BUILDBASE-005;
  decision). Going to a task is a jump (NAVHIST-020). The window takes part as Solution Explorer does (NAVHIST-024):
  activating it records a place for it, with the task selected last, and going to a task from it records the window
  with that task, then the document at the task's line. Going back to the window's place selects the task again if
  it is still listed. Next Task and Previous Task without activating the window record only the place in the
  document. A task that automation does not give is not recorded with the window's place (TASKLIST-074).

### Automation

- **TASKLIST-060** (stage 1) — **State `task-list.entries`**, a long state (LONGSTATE-001) whose list is every task
  that was found in a file open to agents (TASKLIST-064), in the order of TASKLIST-030, whatever the window shows:
  each with its id, priority (`high`, `normal`, `low`), token, description, project, the full path of its file, line
  and column. The path is the one that the solution names, also where a link in it leads somewhere else; where it
  leads is not given. Other fields: the number of these tasks, the position of the first one returned, whether looking has
  begun and whether it still goes on (`isLooking`), the tokens, the number of these files that could not be read
  (`unreadFiles`), the number of files that are not open to agents (`filesLeftOut`, TASKLIST-064), and whether tasks
  were left out for their number (`isCutOff`, TASKLIST-014). Nothing here says "complete" while looking goes on
  (AGENTS.md rule 30).
- **TASKLIST-061** (stage 1) — **Commands** (AGENTS.md rules 22 and 62), all working without a window:

  | Command | Arguments | What it does |
  |---|---|---|
  | `view.task-list` | — | shows the window (TASKLIST-001) |
  | `view.next-task`, `view.previous-task` | — | TASKLIST-042 |
  | `task-list.select-entry` | `entry`, an id; `selection`: `only` (also when left out), `toggle` or `range` | TASKLIST-040 |
  | `task-list.open-entry` | `entry`, an id | TASKLIST-041 |
  | `task-list.set-scope` | `scope`: `entire-solution`, `current-project`, `current-document`, `changed-documents` or `open-documents` | TASKLIST-035 |
  | `task-list.search` | `text` | TASKLIST-036; an empty text shows all |
  | `task-list.clear-all-filters` | — | TASKLIST-037 |
  | `task-list.sort` | `column`; `direction`: `up`, `down` or `none` | TASKLIST-031 |
  | `task-list.toggle-column` | `column`, an id of TASKLIST-003 | TASKLIST-033 |
  | `task-list.show-project-rank` | — | not implemented (TASKLIST-003) |
  | `task-list.lock-column-widths` | — | TASKLIST-034 |
  | `task-list.move-column` | `column` and `before`, ids of TASKLIST-003 | LISTCOL-011 |
  | `task-list.set-column-width` | `column`, an id of TASKLIST-003, and `width` | LISTCOL-011 |
  | `task-list.group-by` | `column`: `priority`, `project`, `path` or `file` | switches the level of that column on or off (TASKLIST-038) |
  | `task-list.toggle-group` | `group`, the name of a group as the window's state gives it | collapses or expands it |
  | `task-list.copy` | — | TASKLIST-043 |

  The id of a task is given by the state. It stays the same while the task stays in its file, also when its line
  moves, and is not used again while Rustide runs. An id or a name that is not known is refused with a message, and so
  is an argument that is missing or has no such value (AGENTS.md rule 30). It is the command that refuses, so a tool
  that an agent calls without its arguments answers with what the command says, as it does for a value that there is
  not; for that no argument is declared as required, and the description of each says when it must be given
  (decision, 2026-12-23; open question 11). The tasks of files open to agents and the
  others are numbered apart, so that the ids which automation gives tell nothing about the other tasks
  (TASKLIST-064); a task gets a new id when its file changes sides.
- **TASKLIST-062** (stage 1) — **State `task-list.window`**: what a person sees of the window, without the tasks of
  files that are not open to agents (TASKLIST-064): the toolbar with each control's command, tooltip, whether it is
  enabled and `isImplemented` (NOTDONE-006), the title (TASKLIST-006), the scope and the text of the search box, the
  columns, the sorting, the grouping, which joins the names of its columns with "-then-" from the outermost to the
  innermost, such as `project-then-priority`, and is null without one, rows with the text of each cell (TASKLIST-072)
  and for a group also its `level`, counted from 0 for the outermost, the text of an empty list, and the context menu while
  it is open, with its check marks (TASKLIST-073). The rows are given only while the window is shown, as for the
  Error List (ERRORLIST-064).
- **TASKLIST-063** (stage 1) — **Permissions for agents** (ADR 0006). Reading both states and every command of
  TASKLIST-061 is harmless: they change what is shown, go to a place within the limits of TASKLIST-065, or write
  the clipboard (MCPOPTIONS-060). No command of the Task List changes or deletes a file, runs a program or asks a
  question.
- **TASKLIST-064** (stage 1) — **Automation gives only the tasks of files that every agent may use** (AGENTS.md
  rules 61 and 63; decision, revised 2026-12-22). A file is *open to agents* when an agent that was given no folders
  of its own may use it: it lies in the folder of the open solution (MCPOPTIONS-059) and in no folder that is closed
  to agents (GITBASE-098, MCPOPTIONS-054). Links are followed before the check, and what is read of such a file is
  the place they lead to. Both have to allow it, the path as the solution names it and the place that its links lead
  to: a file that is named outside the solution's folder is not open to agents when a link leads into the folder
  either, as an agent may not open a file by such a name. Where the paths lead is found out again for every file at
  each of the moments of TASKLIST-022 and when the folders change, also for a file that is not read again, and
  before a file opens for an agent (TASKLIST-076); in between automation gives what was found last. A file that is
  open as a document is checked like any other. This is stricter than for a search (FINDFILES-064) on purpose: a
  search is asked for by somebody, and this list is simply there.
  - **A person's window shows every task**, as if there were no agents.
  - **Automation gives no task of a file that is not open to agents**, whoever asked for the list and whoever looks at
    the window: not in `task-list.entries`, not in the rows of `task-list.window`, not in the result or the status
    text of a command that an agent runs, and not in the text that `task-list.copy` puts on the clipboard for an
    agent. Every number goes by what is given: `entryCount`, `unreadFiles`, `isCutOff`, the number of tasks in the
    row of a group, and the text of an empty list. A group without a task that is given is not given.
    `filesLeftOut` counts the files of TASKLIST-010 that are not open to agents, without their names: also one
    without a task, and not one that takes no part because of its kind, such as a text file. `isLooking` says
    whether Rustide looks at any file.
  - **Nothing else that automation reads tells of those tasks either**: not which rows the state of the window
    gives (TASKLIST-072), not the marks of its context menu (TASKLIST-073), not the navigation history
    (TASKLIST-074) and not the status bar (TASKLIST-075).
  - **The states do not know who reads them**, so they give the same to everybody: to an agent that was given
    folders of its own, which does not get the tasks of the files in those unless they lie in the solution's folder,
    and to a person's own tools.
  - **While only agents have asked** for the list and no window has shown it, the files that are not open to agents
    are not read at all. Once a window shows the list or a person runs one of its commands, they are read, for the
    person. An agent that makes the window show gains nothing by it.
  - **When the folders change**, because another solution is opened or a folder is closed to agents or opened to
    them, automation gives no task until every file was checked again.
- **TASKLIST-065** (stage 1) — **The commands of an agent act on the tasks that automation gives** (TASKLIST-064;
  MCPOPTIONS-059; BUILDBASE-053). For an agent the other tasks are not there: `task-list.open-entry` and
  `task-list.select-entry` with the id of one are refused in the words for an id that is not known, and so are
  `task-list.toggle-group` and `task-list.select-entry` with the name of a group that has no task given. A range that
  an agent selects holds only tasks that are given, and selecting does not need the other selected tasks to be
  given. For an agent the other tasks are not there, selected or not: `view.next-task` and `view.previous-task` go
  on from the row given that was selected or turned around last, while a row given is selected, whatever a person
  did with another row since; otherwise they begin at the first task given and at the last one. A range of an agent
  begins at the row that was selected last in another way, and holds the named task alone when that row is not
  given (open question 16). `task-list.copy` writes the selected tasks that are given, and says that no task is selected when there is
  none of them. `view.next-task` and `view.previous-task` go through the tasks that are given, and when there is none
  they say that no task is shown. Going to a task that is given opens its file as opening a file always does; when
  that is refused, `task-list.open-entry` fails with the sentence that opening gives and selects nothing, and
  `view.next-task` and `view.previous-task` pass over the task. Where only the disk can tell whether the file may
  be opened, it is asked first (TASKLIST-076). A person's commands act on every task.
- **TASKLIST-066** (stage 1) — **The tokens are the user's** (OPTIONS-081; decision). No agent can change
  `task-list.tokens`, by `options.change-setting` or in any other way, because a token decides which lines of which
  files the list shows. The columns, the grouping and whatever else the commands of TASKLIST-061 change are for
  agents too, through those commands: no setting of the Task List is declared as harmless for
  `options.change-setting` (OPTIONS-081).
- **TASKLIST-067** (stage 1) — **Hostile input** (AGENTS.md rule 48). None of these stops Rustide, blocks the user
  interface thread or shows a task that is not there: a file of the solution that is missing, is a folder, cannot be
  read, is not text, is empty or is very large; a line that is very long; a comment that never ends; a file whose
  path leads through a link to somewhere else; a setting `task-list.tokens` that somebody wrote by hand with no
  tokens, with a thousand of them, with names that are empty, very long, the same twice or made of white space; and
  a text of the search box that is very long or has characters that mean something in patterns.
- **TASKLIST-072** (stage 1) — **The rows that automation gets** (TASKLIST-062, TASKLIST-064; decision, 2026-12-23).
  The rows of `task-list.window` are those of the window as it would be without the tasks that are not given: the
  list of the rows given, which are the tasks given and, with groups, each group that has one, in the order shown.
  Which rows a person has on the screen does not count, because that depends on the other tasks: on how many of them
  stand between two rows given, and on how far the window scrolled to show a selected row. So the state gives the
  first 200 rows of that list (the number of LONGSTATE-011). When the list has more and the row that an agent's
  Next Task would go on from (TASKLIST-065) stands further down, the 200 rows end with that row, as a list scrolls
  just as far as it takes to show a row. That row goes by the rows given alone, so selecting a row that is not
  given does not move the rows of the state. `rowCount` is the number of rows of that list, and `firstRow` the position in it of the first row
  given, counted from 0, so that a part of the list does not look like all of it (AGENTS.md rule 30). The rows are
  the same whether a main window draws the list or none does, and whoever made the window show. While the window
  is hidden no row is given (TASKLIST-062), and `rowCount` says how many there are.
- **TASKLIST-073** (stage 1) — **Copy in the context menu of the state** (TASKLIST-043, TASKLIST-062, TASKLIST-064;
  decision, 2026-12-23). In the context menu that `task-list.window` gives, Copy is enabled while a task that
  automation gives is selected and disabled otherwise, also while a person has selected other tasks: an enabled row
  would tell that one of those is selected. The menu that a person opens goes by every selected task, as the
  person's Copy does.
- **TASKLIST-074** (stage 1) — **The navigation history holds no task that is not given** (TASKLIST-045, TASKLIST-064,
  NAVHIST-041; decision, 2026-12-23). Automation reads the history with the item of each place, and the ids of the
  tasks that are not given count them (TASKLIST-061). So a place of the window is recorded with the task given that
  was selected last, while it is selected, and as a place without a task otherwise: a task that is not given is
  never recorded, and selecting one changes nothing of what is recorded for the others. Going back to a place
  without a task shows the window and leaves the selection as it is. The place in the document that a person went to is
  recorded as for every document.
- **TASKLIST-075** (stage 1) — **The status bar after a person's Next Task or Previous Task** (TASKLIST-042,
  TASKLIST-064; decision, 2026-12-23). Automation reads the status bar: in the state `shell.status-bar`, and with
  the result of each command that an agent runs. After a person's command the sentence of TASKLIST-042 says that
  the list which the person sees has no task to go to. While automation is not given every task of that list, the
  sentence would tell it that the scope and the search show none of the others. So a person's command says it only
  while automation gives every task: no file is left out (`filesLeftOut` is 0), and every file was checked since
  the folders changed last. Otherwise nothing happens and the status bar stays as it is. An agent's command says
  the sentence whenever no task that is given is left (TASKLIST-065).
- **TASKLIST-076** (stage 1) — **An agent's command asks the disk before it goes to a task** (TASKLIST-065,
  TASKLIST-067; AGENTS.md rule 24; decision, 2026-12-23). A link can lead somewhere else than it did when the list
  looked at its file. So before `task-list.open-entry`, `view.next-task` or `view.previous-task` opens a file for an
  agent, a background thread finds out where the path of the file leads now and whether the agent may use the file
  there (MCPOPTIONS-055). The command has returned by then, with the result that it ran. When the agent may use
  the file, it is opened and the task selected (TASKLIST-041). When it may not, nothing is opened and nothing
  selected: after `task-list.open-entry` the status bar says why, in the sentence that opening the file would give
  the agent, and `view.next-task` and `view.previous-task` pass over the task and try the one after it, each file
  once. An id that is not known is refused at once, as the result of the command. The commands of agents that go to
  a task take effect one after the other, in the order in which they ran, so each begins at the task that the one
  before it selected. A person's command asks nothing and goes at once, since a person may use every file.

### Settings

- **TASKLIST-070** (stage 1) — **Settings** (ADR 0004; AGENTS.md rule 57):
  - `task-list.tokens`: the tokens, each with `name` and `priority` (`low`, `normal` or `high`), in the order of the
    options page. A name has 1 to 64 characters, none of them white space, and must begin and end with a letter, a
    digit or an underscore, since a token ends where a word ends (TASKLIST-011; decision). At most 100 tokens count.
    Of two names that differ only in capitals the first counts. TODO is always a token: a list without it gets it
    back, with Normal (documented: it cannot be deleted or renamed, only its priority changes). A value that is no
    such list counts as if the user had chosen nothing.
  - `task-list.columns`: which columns are hidden, their widths and order, and whether the widths are locked
    (TASKLIST-032 to TASKLIST-034).
  - `task-list.grouping`: the columns that the tasks are grouped by, from the outermost to the innermost and joined with
    "-then-", or none (TASKLIST-038). A value that names a column twice, or one that there is not, counts as if the user
    had chosen nothing.
- **TASKLIST-071** (stage 2) — **The options page** Environment > Task List (OPTENV-015; observed): the group "Task
  List Tokens" with the list of tokens, a glyph before those of High, the list "Priority:" and the text box "Name:" at
  its right, and the buttons Add, Delete and Change below it. It needs a control that the options window does not
  have yet, a list whose entries the user adds, changes and deletes (OPTENV-015 names it "list to edit"), which
  belongs to the shared controls of the options window and is built once for all pages that need it. Until then the
  page stays in the not-implemented red, and the tokens are changed in the settings file.

## Icons

Rustide draws its own (AGENTS.md rule 16). Colors: THEMEDARK-481.

| Glyph | What the captures show (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Task List (View menu) | A clipboard with gold text lines (MENUBAR-024). | Our own clipboard with two gold lines, each after a small check mark. |
| High priority | A red exclamation mark. | Our own, with a round dot. |
| Low priority | A thin light gray arrow that points down. | Our own light gray arrow, with round ends and a smaller, heavier head. |
| Clear All Filters | A funnel with a red cross, dark gray while disabled. | The icons of the Error List (ERRORLIST-002). |
| Copy | Two pages. | The icon of the Edit menu. |

## Measurements

Sizes are screen pixels at 100%, read off the captures of the window, which is docked at the bottom of a maximized
main window.

| Item | Value | How measured |
|---|---|---|
| Scope box | 150 px wide | pixel row |
| Priority column | 38 px | pixel row, from the left edge to the heading "Description" less its inset |
| Project and File columns | 150 px each | pixel row between the lines of the headings |
| Line column | 50 px | pixel row |
| Name of a group | begins 23 px from the left edge of the list, 10 px further right for each level; its triangle ends 5 px before it | capture of 2026-12-23, less the 6 px before the list, which the heading Description gives (x 48 without groups) |
| Columns while there are groups | 25 px further right with one level, 35 px with two | capture of 2026-12-23: the heading Description at x 48, 73 and 83 |
| List below the search box | as wide as the box, about 75 px tall, empty | capture |
| Context menu | the rows of TASKLIST-044, Copy with an icon and "Ctrl+C" | capture |

## Edge cases

- **A file in two projects** has its tasks once, under the first project by name (TASKLIST-012).
- **A token in the middle of a comment**, as in `// see the TODO list`, is no task (TASKLIST-011).
- **A token alone**, as in `// TODO`, is a task whose description is the token.
- **Two comments on one line** can be two tasks with the same line and different columns.
- **A document that is closed without saving** has the tasks of its file on the disk again (TASKLIST-022).
- **A task that the scope, the search or a collapsed group hides** cannot be selected: the command says so
  (AGENTS.md rule 30). Going to it by its id works, and selects nothing.
- **A file changed by another program** while Rustide runs keeps its old tasks until one of the moments of
  TASKLIST-022. Going to such a task opens the file at the old line, as going to an old entry of the Error List does.
- **The active document is no file of the solution**: "Current Project" shows no task, and "Current Document" shows
  those of that document.
- **The window is hidden**: looking goes on, and the commands and the state `task-list.entries` work; the rows of
  `task-list.window` are not given.
- **An agent shows the window**, with View > Task List or by showing the tool window: the window lists every task
  for the person, and the agent still reads only the tasks of TASKLIST-064. The state gives the same rows before a
  main window has drawn the list as after (TASKLIST-072).
- **A person has selected tasks that automation does not give**: the states do not show them, and a command of an
  agent that selects another task unselects them like any other. Copy in the context menu of the state stays
  disabled (TASKLIST-073), and the navigation history records the window without a task (TASKLIST-074).
- **A person scrolls the window**: the rows of the state stay the same (TASKLIST-072).
- **A link leads somewhere else by the time an agent goes to a task** of the file behind it: the command returns,
  nothing is opened and nothing selected, and no state shows what is behind the link (TASKLIST-076).
- **A person runs Next Task while the search finds nothing and files are left out**: nothing happens, and the
  status bar keeps what it said (TASKLIST-075).
- **No solution is open**: no file is open to agents, so automation gives no task of the open documents, and the
  window shows them all. The state of the window then has the text of a list without tasks, "No task comments.",
  in place of rows (TASKLIST-064).
- **A file is named outside the solution's folder and a link leads into it**: its tasks are not given, and it counts
  as left out (TASKLIST-064).

## Out of scope

- **Task shortcuts** (Edit > Bookmarks > Add Task List Shortcut, documented): they are bookmarks, which Rustide does
  not have yet, and no capture shows one. The command `edit.add-task-list-shortcut` stays not implemented.
- **Tasks that the user types into the list**: the documentation of today does not have them.
- **Lines that a version control conflict leaves in a file**: nothing captured or documented says what the token
  UnresolvedMergeConflict does beyond being a token, so it is one like the others.
- **Languages other than C#**: each brings its comments with its own support (TASKLIST-010).
- **The Project Rank column, the list of earlier searches, sorting by several columns, moving columns and the
  options page**: stage 2, each named at its requirement with what it needs.

## Open questions

The answers marked **Observed 2026-12-23** were seen in Visual Studio 2022 on Windows, in a window of 1920 × 1040 px
(maximized) at 100% display scale, dark theme, with a sample solution of our own (two projects, six task comments). The
Task List was hidden on the bottom strip and slid out for the captures. The captures named are kept in
`plan/inspiration/observer-2026-12-23/`.

1. A click on a task only selects it; a double click or Enter goes there (TASKLIST-040). Default: as written. The
   lists of results show the place with one click (FINDFILES-034); should the Task List do that too?
   **Observed 2026-12-23:** One click only selects the row. Nothing opened within 3 s, neither as a document nor as a
   preview, although the task's file was not open; the focus stayed in the list. Capture 2026-12-23-22-54-27.png.
   Enter on the selected row opened the file, put the caret directly before the token (`// |TODO: ...`) and gave the
   document the focus (2026-12-23-22-54-32.png). A double click on a task of a file that was already open did the same
   (2026-12-23-22-54-44.png). The row stayed selected each time, and the slid-out window was still in view 4 s later,
   without the focus. This matches TASKLIST-040 and TASKLIST-041.
   Seen at the same time: the rows, with no heading clicked in this session, stood with the High task first, then the
   tasks of one file together by line, the file of the project Harbor.Cargo before that of Harbor.App. *Differs from
   TASKLIST-030*, which goes by project name, path and line and does not put High first. No heading showed a sorting
   arrow. What orders the projects was not found out.
   **Taken over 2026-12-24:** the order by priority. The projects stay in the order of their names.
2. Grouping takes one column at a time (TASKLIST-038). Default: as written. In the product's lists of results the
   rows are levels that are switched on and off one by one (FINDFILES-088); please try whether two rows of the Task
   List's menu can be checked at once, so that stage 2 builds what is there.
   **Observed 2026-12-23:** Yes. Each row switches a level on or off, and the levels lie inside each other in the
   order in which they were switched on: Project chosen first and Priority second gave projects with the priorities
   inside ("Harbor.Cargo (4)" with "High (1)" and "Normal (3)" below it). Choosing Project again took that level away
   and left the groups of Priority; choosing Priority again ended the grouping. The menu closes with each choice.
   **The rows of the submenu change places:** the checked ones stand first, in the order of the levels, then the others
   in the order Priority, Project, Path, File. So with Project alone the menu reads Project (checked), Priority, Path,
   File. Captures 2026-12-23-22-55-31.png and 2026-12-23-22-55-35.png (Project), 2026-12-23-22-55-49.png and
   2026-12-23-22-55-53.png (Project, then Priority), 2026-12-23-22-56-08.png (Priority alone).
   A group row is bold, with a small triangle before the name and the number of its tasks in parentheses after it. The
   triangle is at x 18 to 24 and the name begins at x 29 for the first level, 10 px further right for each level
   below. The name begins at the left edge of the list, before the priority column, not in the Description column. The
   column headings and the tasks move to the right to make room: Description began at x 48 without groups, at x 73 with
   one level and at x 83 with two. The groups stood in the order of their names, High before Normal.
   *Differs from TASKLIST-038* in three points: more than one level at once (there stage 2), the rows' order in the
   menu, and where a group's name stands (there in the Description column).
   **Taken over 2026-12-24**, all three.
3. Low priority has a blue arrow that points down (TASKLIST-012). Default: as written. Please capture a task of a
   token with Low, and one with High in the window, so the glyphs can be compared.
   **Observed 2026-12-23:** The token UNDONE was set to Low for this (and back to Normal afterwards). Sizes in pixels,
   on the list's background #1F1F1F; the glyphs stand in the priority column, 38 px wide, near its right end, about
   15 px before the description:
   - **High:** a red exclamation mark, #F14B5C: a bar 2 px wide and 8 px tall, 1 px of space, and a dot of 2 × 2 px
     with a faint edge, 13 px tall in all.
   - **Low:** a thin arrow that points down, light gray and not blue, #E2E2E2: a shaft 1 px wide, and an open head of
     two slanting strokes that rise about 5 px from its tip; 11 px wide and 13 px tall in all.
   - **Normal:** no glyph; the column is empty.

   Capture 2026-12-23-22-58-46.png. The options page draws the same two on its white list, the arrow near black
   (#1F1F1F) and the exclamation mark in a darker red (#C50F1F); there they stand before the token's name and in the
   list "Priority:", whose rows are Low, Normal and High in this order. Captures 2026-12-23-22-57-34.png and
   2026-12-23-22-57-58.png.
   *Differs from TASKLIST-012* (and the table of icons), where the arrow of Low is blue.
   Seen at the same time: with nothing else changed, the Low task went to the end of the list, below the tasks of the
   other file. So the order at first is by priority, High, Normal, Low, before anything else (compare answer 1; *differs
   from TASKLIST-030*). And the list did not follow the option at once: 20 s after OK the task still stood as Normal;
   it changed after the next edit in its file. *Differs from TASKLIST-013*, where every file is looked through again
   when the tokens change.
   **Taken over 2026-12-24:** the color of the arrow and the order. Not taken over, on purpose: that the list follows a
   changed priority only after the next edit; TASKLIST-013 stays.
4. A file that another program changes is noticed at the moments of TASKLIST-022 only. Default: as written. Should
   the list also look again each time the main window becomes active?
5. Does the title say the scope, as the Error List's does ("Task List - Current Project (Shop.Core)")? Default: no;
   no capture shows the window with another scope.
   **Observed 2026-12-23:** Yes. The title bar reads "Task List - Current Project (Harbor.Cargo)", with the project of
   the active document in parentheses; "Task List - Current Document (Crate.cs)", with that document's name; "Task List -
   Changed Documents" and "Task List - Open Documents", without parentheses; and "Task List" alone with Entire
   Solution. The window's tab on the bottom strip keeps the short name "Task List" in all of them. Captures
   2026-12-23-23-00-06.png, 2026-12-23-23-00-10.png, 2026-12-23-23-00-15.png and 2026-12-23-23-00-19.png.
   *Differs from the default here* (no), and TASKLIST-001 names no other title.
   Seen at the same time: Clear All Filters is dark gray with Entire Solution, and with every other scope in color with
   a violet frame (the checked look), which matches TASKLIST-002; its glyph is a red circle before three short lines,
   not a funnel with a cross. The scope's list has no check mark at the chosen row (2026-12-23-22-59-53.png; *differs
   from TASKLIST-035*). With Changed Documents and no changed document the list was blank, without a text in it
   (compare TASKLIST-005, a decision).
   **Taken over 2026-12-24:** the title (TASKLIST-006) and the list of scopes without a check mark. The glyph of Clear
   All Filters is that of every list (ERRORLIST-002) and stays, and so does the text of an empty list.
6. Should an open document that belongs to no project have its tasks listed (TASKLIST-010)? Default: yes.
7. Automation gives the tasks of the files in the solution's folder only (TASKLIST-064), also to an agent that was
   given folders of its own, because a state does not know who reads it. Default: as written. Should a state be told
   its reader, so that each agent gets the tasks of its own folders too?
8. The rows of the state do not follow a person's scrolling (TASKLIST-072), because every rule that follows it lets
   an agent count the rows that it is not given: it selects a task, the window scrolls to it, and the rows that are
   given around it say how many others stand between them. Default: as written. Is it enough that the state shows
   the row selected last?
9. Going back to a place of the window does not select a task again that automation does not give (TASKLIST-074).
   Default: as written. Keeping the task for the person and out of the state needs a history whose places hold
   something that its state does not give, which is a change of NAVHIST-024 for every tool window.
10. A person's Next Task says nothing in the status bar while files are left out (TASKLIST-075). Default: as written.
    Saying it to the person alone needs a status text that automation does not read, which the status bar does not
    have.
11. A tool of the Task List that is called without an argument it needs answers with the command's refusal
    (TASKLIST-061), where the tools of other features answer with an error of the protocol, because their commands
    declare such an argument as required. Default: as written, for the Task List alone. Which of the two should
    every feature do?
12. While a person works in the Task List, Copy of the Edit menu is enabled by what the person has selected
    (MENUBAR-030), and the state of the menu bar says so, also for tasks that automation does not give. Default:
    left as it is: the menu bar is the shell's, and its state does not know who reads it. Should a state of the
    shell say what an agent's command would find?
13. An agent's command that goes to a task returns before the disk was asked (TASKLIST-076), so its result says
    that it ran, and a refusal comes to the status bar afterwards, as for a path that only the disk can make plain.
    Default: as written. A result that waits for the disk needs commands that end later than they return, which the
    command registry does not have.
14. A folder that is closed to agents cannot be opened to them again while Rustide runs, so that part of "when the
    folders change" (TASKLIST-064) does not happen yet. Default: nothing to do until folders can be opened again.
15. No setting of the Task List is harmless for `options.change-setting` (TASKLIST-066). Default: as written, since
    the commands do the same. Should `task-list.columns` and `task-list.grouping` be declared as harmless in stage 2?
16. A range of an agent begins at the row that anybody selected last in another way (TASKLIST-065). After a person
    selected or turned around a row that is not given, it holds the named task alone, and an agent could tell from
    that what the person did last. Default: as written. A beginning of its own for the rows given needs a
    selection that keeps two of them, which is a change of the selection that every list shares.
