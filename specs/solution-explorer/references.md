# References between projects, and what starts

Observed in: Visual Studio 2022 (17.14), Windows 10, Dark theme, 100% display scale, with the operator's settings and a
solution of our own
Observer: agent session, 2026-12-25
Sources: https://learn.microsoft.com/en-us/visualstudio/ide/how-to-set-multiple-startup-projects (page dated 2026-10-20:
launch profiles, their files and an example);
https://learn.microsoft.com/en-us/visualstudio/msbuild/common-msbuild-project-items (the item for a project reference)

## Summary

A project uses the types of another one of the solution after it got a reference to it. This spec covers adding
references in a dialog with check boxes, removing them in the tree, and choosing which project, or which several, a
start runs. How references show in the tree is SETREE-022 and SETREE-023; the menu of a reference is question 9 of
[context-menus.md](context-menus.md); the toolbar's start button is [start-toolbar.md](../build/start-toolbar.md).

Each requirement names its stage and its source: **observed**, **public documentation**, **inferred** or **decision** (a
choice of this project). Labels in quotes are the observed ones. The examples use a solution `Water` with the program
`River.Gate` and the libraries `River.Core` and `River.Maps`.

## Requirements

### Adding references

- **REFS-001** (stage 1) — **Opening.** Add > Project Reference... in a project's menu and Project > Add Project
  Reference... open the dialog for that project (observed), as does the menu of its Dependencies node (inferred). Its
  title is "Reference Manager - " with the project's name.
- **REFS-002** (stage 1) — **Parts** (observed). At the left a small tree of sources, "Projects" with "Solution" below
  it selected; in the middle a table with a check box, "Name" and "Path"; at the right a search box "Search (Ctrl+E)"
  and below it the name of the selected row; at the lower right "Browse...", "OK" (the default) and "Cancel". The
  product's other sources are shared projects, COM and files. Rustide has projects only and leaves the tree and
  "Browse..." out until a second source exists (decision).
- **REFS-003** (stage 1) — **The rows** are all other projects of the solution, by name (observed: `River.Core`,
  `River.Maps` for `River.Gate`); the project itself is not among them. The path is the full path of the project file,
  cut off with three dots; a tooltip has all of it (the tooltip is a decision). A project that is referenced already is
  checked when the dialog opens (observed).
- **REFS-004** (stage 1) — **Checking.** In the product a row's check box shows only when it is checked, selected or
  under the pointer (observed). Rustide shows it always, so that one sees what can be checked (decision). A click on the
  box, or Space for the selected row, turns it over; a click on the rest of the row only selects it (observed). Several
  can be checked before OK.
- **REFS-005** (stage 1) — **Search** (observed). The rows that hold the text in their name remain, in any case ("maps"
  finds `River.Maps`), under a node "Search Results" in the product's tree. Checks stay while the search changes. When
  nothing is found, a sentence with the searched words stands in the place of the rows. In the product the results came
  seconds after typing; in Rustide they follow every key (decision). A cross in the box ends the search.
- **REFS-006** (stage 1) — **OK** adds the newly checked and removes the unchecked references in one step, closes the
  dialog and shows the change in the tree at once (observed). **Cancel** and Esc change nothing.
- **REFS-007** (stage 1) — **What is written** (observed): one `ProjectReference` for each, with the path relative to
  the project's folder and backslashes, sorted by that path, in one new `ItemGroup` at the end of the project file;
  nothing else in the file changes. If the file has an item group with project references, the new ones go there
  (inferred).
- **REFS-008** (stage 1) — **When it is written.** The product keeps the change in memory and writes the project file
  only with Save All (observed; as question 15 of [file-operations.md](file-operations.md)). Rustide writes it as
  FILEOP-090 says for every other change of a project file.
- **REFS-009** (stage 1) — **A circle.** `River.Gate` references `River.Core`. In the dialog for `River.Core`,
  `River.Gate` can be checked like any other; after OK the dialog closes, no reference is added, and nothing is said
  (observed twice). Rustide does not follow this silence (decision, AGENTS.md rule 30): the row of a project that
  depends on this one, directly or through others, is disabled, and its tooltip says through which projects. If a circle
  would come about in another way, such as by a command of an agent, it is refused with the same words.
- **REFS-010** (stage 1) — **Frameworks that do not fit**, such as a library for a newer .NET version than the
  project's: the reference is added, and the restore or the build reports it (inferred; not tried).
- **REFS-011** (stage 1) — After a change the language host loads both projects anew, so names of the referenced project
  are known in the editor, and the packages are restored (inferred) with the one call of RESTORE-045: for a person at
  once, for an agent as RESTORE-051 has it. While a restore or a build runs, it is remembered and follows that, which is no
  refusal. When nothing may be restored, the change has succeeded all the same. Its operation in
  `solution-explorer.file-operations` then says why as `restoreRefusal`, and after a change of a person the status bar says
  it too (decision, 2026-12-26).
- **REFS-012** (stage 1) — **Which entry names a project** (decision). An entry counts whatever its letter case, its
  separators and its `..` are, as long as it leads to the same file; on Linux another letter case is another file. An
  entry with a condition, or in a group with one, counts too: the project is checked, and unchecking it takes the entry
  out where it is. A project that is named twice is unchecked with all its entries. Of an entry that names several
  projects, separated by semicolons, only the one part goes. A path that holds a property or a pattern cannot be told
  from the text; unchecking such a reference changes nothing and says which file names it. New entries never go into a
  group with a condition, nor into a target. FILEOP-093 decides about `\` and `/`; a project on another drive gets its
  full path.
- **REFS-013** (stage 1) — **While the file is written** (decision). It is an operation as FILEOP-004 and FILEOP-213
  describe them, of the kind `change-project-references`: one at a time, listed in the state
  `solution-explorer.file-operations`. The dialog stays open until the file is written; when that fails, it says why and
  keeps the checks. FILEOP-094 and FILEOP-095 hold: a project file with unsaved edits is asked about first, by the
  question `solution-explorer.save-project-file`, whose answer `save` is harmless, except as REFS-055 has it.
- **REFS-014** (stage 1) — **The table** (decision) has its columns resized and arranged like every other table. "Name"
  stays the first. Up, Down, Home, End and the page keys move the selection; Ctrl+E goes to the search box; Enter is OK.
- **REFS-015** (stage 1) — **What the dialog knows when** (decision). It opens at once with what the solution has in
  memory. What the project file itself names, the circles and the missing files follow from the background, and again
  after each change of the solution. While other projects are still loading, their references are not known yet, and so are the
  circles through them; OK looks at everything again before it writes. A project file that is none is told in the dialog.
  The dialog closes when its project is no longer in the solution.
- **REFS-016** (stage 1) — **Which project** (decision). A node inside a project counts for its project. Without a node
  it is the one selected in the tree, also while a document has the focus. A project that is still loading, or could not be
  loaded, gets no references, and the command says so.

### Removing references

- **REFS-020** (stage 1) — Del, or Remove in its menu, on a project under Dependencies > Projects removes the reference
  at once, without a question; the selection goes to a neighbor (observed). The project itself stays in the solution.
  The file is written as REFS-008 says. When the last one goes, the group "Projects" goes too (observed).
- **REFS-021** (stage 1) — A reference that does not stand in the project file itself, but comes from an imported file
  or through another project, cannot be removed there: the command is disabled and says why (decision).
- **REFS-022** (stage 1) — **Two projects of one name** (decision). The tree shows a reference by its name only. If two
  referenced projects have that name, Remove refuses and points to the dialog, whose table has the paths.
- **REFS-023** (stage 1) — **Remove elsewhere** (decision; revised 2026-12-29). On a **package** Remove and Del uninstall
  it from the project at once, without a question, as the button of its NuGet window does: the command runs
  `packages.uninstall`, which opens that window and shows there how it goes, and an agent needs the permissions that this
  command names. While nothing is installed that uninstalls packages, Remove is disabled there. Until projects can be
  taken out of a solution (stage 8 of [file-operations.md](file-operations.md)), it is disabled for a project and a
  solution folder.

### One startup project

- **REFS-030** (stage 1) — **Set as Startup Project** in a project's menu and in the Project menu makes it the startup
  project at once: its name is bold in the tree, and the start button shows it (observed). It works on a library as well
  (observed), as STARTBAR-014 has it.

### Several startup projects

- **REFS-040** (stage 2) — **The page.** Configure Startup Projects... in the menus of the solution and of a project, in
  the Project menu and in the start button's list opens a dialog with the page "Configure Startup Projects" (observed
  for the Project menu). The product shows it among other pages of the solution's properties. Rustide's dialog has this
  page alone (decision), with "OK", "Cancel" and "Apply".
- **REFS-041** (stage 2) — **Three choices** (observed), of which one is on; the parts of the others are disabled:

  | Choice | Meaning |
  |---|---|
  | "Current selection" | the project that holds the selected item of the tree is the startup project; it changes with every selection |
  | "Single startup project:" | the project in the drop-down list below it |
  | "Multiple startup projects:" | the chosen launch profile |

- **REFS-042** (stage 2) — **Launch profiles** (observed). At the left the list of profiles with four buttons above it:
  new, copy, delete, rename. At the right a table with all projects of the solution: "Project", "Action" and "Debug
  Target"; two arrow buttons beside it move the selected project up or down, which is the order of starting (public
  documentation). Below: the check box "Share profile".
- **REFS-043** (stage 2) — **Actions** are "None", "Start" and "Start without debugging"; at first every project has
  "None". "Debug Target" can be chosen once the action is not "None", and holds the launch profiles of that project (the
  second half inferred: it was empty for a program without any; open question 3 tells what was seen later, and Rustide's
  list stays as it is, decision). Choosing "Multiple startup projects" while there is no
  profile makes a first one, "New Profile"; the next is "New Profile (1)" (observed).
- **REFS-044** (stage 2) — **Where profiles are kept** (public documentation; observed): beside the solution file, in
  `Water.slnLaunch` when "Share profile" is checked and in `Water.slnLaunch.user` when not. Both hold a JSON list of `{
  "Name", "Projects": [ { "Path", "Action" } ] }`, with paths relative to the solution, "Action" being `Start` or
  `StartWithoutDebugging`, and without the projects whose action is "None". They are written with OK and Apply
  (observed). Rustide reads and writes the same files, so a team can share them; what it does not know in them it keeps
  (decision).
- **REFS-045** (stage 2) — **With several startup projects** no project is bold, but the solution's own row (observed).
  The start button shows the profile's name, and its list has the profiles in front (STARTBAR-011). (In the operator's
  product that is an option that is off; there the button and its list only say "Start".)
- **REFS-046** (stage 2) — **Starting a profile** builds what its projects need, once, and then starts them in their
  order, each with or without the debugger as its action says. When the build fails, none is started (decision). A
  profile without any action other than "None" cannot be started: the button is disabled and its tooltip says why
  (decision; in the product the hollow start button was dimmed, the other not).
- **REFS-047** (stage 2) — **A profile names a project that is no longer in the solution**: it is left out when
  starting, and the page does not show it (decision).
- **REFS-058** (stage 2) — **The startup choice is kept** (decision). Which of the three choices of REFS-041 is on, and
  which profile, is remembered with the solution beside its startup project (STARTBAR-013). A solution without a
  remembered choice has "Single startup project". With "Current selection" the startup project is the one whose item was
  selected last in the tree; selecting the solution itself or using a document leaves it as it is, and until something is
  selected it is the project of the single choice. A chosen profile that is gone does not count, so that the single
  startup project is started, and counts again when it comes back. A profile that is renamed or shared by Rustide stays
  the chosen one.
- **REFS-061** (stage 2) — **What is in the files of REFS-044 is not trusted** (decision). A file is read up to 4 MiB, and
  only when it is an ordinary file. A path in it is only compared with the projects of the solution and never opened. An
  entry without a name or with one that REFS-063 does not allow, and a project without a path or with an action that
  Rustide does not know, are left out, and stay in the file as they are, in their place. A file that is too large, that
  cannot be read or that is not a list is **broken**: the status bar and the state say so, its profiles stay as they were
  read last, and it is never written until it can be read again. An empty file has no profiles. When a file is written,
  its encoding and line breaks stay; its layout is two spaces for each level.
- **REFS-062** (stage 2) — **Changes by others** (decision). When something else changes, adds or removes one of the files,
  Rustide reads it again by itself, as OUTSIDE has it for the solution. A change of a profile is made to the file as it is
  at that moment, also when another Rustide or program has written it meanwhile; when what it is about is no longer there,
  it fails and nothing is written.
- **REFS-063** (stage 2) — **Names of profiles** (decision). A name has 1 to 200 characters, none of them a control
  character, and no spaces around it. A new name must differ from those of all profiles in both files by more than letter
  case. Files written by others can hold two profiles with one name: one in each file are told apart by which file they
  are in; of two in the same file the first counts and the second is listed as a duplicate that nothing can choose or
  change.
- **REFS-064** (stage 2) — **Starting several, in detail** (decision). The whole solution is built, as for one project
  (STARTBAR-022). Then the programs are started one after another: the next one when the one before it was started or
  could not be. A project that cannot be started, also because it is unloaded, and a program that is not there are told
  with their reason and do not keep the others from starting; the status bar says how many of how many were started. When
  none of the projects can be started, nothing is built. When the build fails or is cancelled, or the solution is closed,
  those that wait are not started.
  - **Start Without Debugging** starts all of them without the debugger, whatever their action says.
  - **Start**, Step Into and Step Over start those whose action is "Start" with the debugger and the others beside them.
    With Step Into and Step Over the first of them pauses at its first statement (decision).
    When no project has that action, Start starts all without the debugger, and the two steps start nothing and say why.
  - **Two or more with the debugger** are one debugging session
    (`../debugger/running-and-stepping.md`, DEBUGRUN-152 to DEBUGRUN-164). When one of these cannot be started after the
    build, none of them is debugged (DEBUGRUN-159).
  - Running to a place (DEBUGRUN-120) needs a project with the debugger. **Restart** is DEBUGRUN-160. **Stop Debugging**
    ends only the debugged programs; those beside them go on (open question 1).

### Agents

- **REFS-050** (stage 1) — **Commands and state** (AGENTS.md rules 22, 61 and 63; decision).
  `solution-explorer.add-project-reference` opens the dialog without parameters; given a project and the projects to
  reference, it adds them without a dialog. Removing is the tree's remove command on the reference. Both change files
  inside the solution, as adding a file does, and need the permission that this needs. The state of the tree has the
  references already (SETREE-023); the startup choice and the profiles are part of the start button's state.
- **REFS-051** (stage 1) — **The commands** (decision), all of which also work headless and through MCP:

  | Command | Parameters | For an agent |
  |---|---|---|
  | `solution-explorer.add-project-reference` | `node`: the project, or its node Dependencies or Projects, the selected one when left out; `projects`: names or full paths of project files, separated by semicolons. With `projects` no dialog opens | harmless |
  | `solution-explorer.select-reference`, `solution-explorer.toggle-reference` | `project`: the full path of the project file; the second takes the selected row without it | harmless |
  | `solution-explorer.search-references` | `text` | harmless |
  | `solution-explorer.confirm-references` | | Delete Files if it removes a reference, otherwise harmless |
  | `solution-explorer.cancel-references` | | harmless |
  | `solution-explorer.remove` | `node`: the reference, the selected one when left out | Delete Files, as FILEOP-210 has it for everything that this command removes |

  A name that two projects have is refused; the path tells them apart. Naming a project that is referenced already
  changes nothing. The state `solution-explorer.references` holds the open dialog: the project, the text searched for,
  the rows with their name, path, check and why they are disabled, the selected row, the message, and whether OK is
  enabled.
- **REFS-052** (stage 1) — **Folders an agent may use** (decision). FILEOP-212 holds for the project file that is
  changed and for every project that is added to it: each has to lie in the agent's folders. A reference to a project
  elsewhere can be removed, since only the project's own file changes. In the state of the dialog a project outside has
  neither name nor path, and no command takes it. When the way of a circle leads through such a project, an agent reads
  "a project outside the folders AI agents may use" in place of its name. While the text that an agent searches for is not
  empty, its state leaves such rows out altogether, so that a search cannot find out their names. A message of the dialog
  that may name such a project reads "The references could not be changed." for an agent.
- **REFS-053** (stage 1) — **What an agent changes is not evaluated for it** (decision, 2026-12-26). A project file whose
  references an agent has changed counts as written by an agent (MCPOPTIONS-061) from the moment the writing begins,
  whichever way it was done: with projects, with OK in a dialog that anybody opened, or with Remove. The change itself
  needs no Open Solutions, because it is what the agent could type into the file and save. The tree has it at once. The
  project, those that reference it and the solution are read again only when a person goes on, or at once when the agent
  has Open Solutions. Until then it waits, and the status bar says so, as MCPOPTIONS-065 has it; the command and its
  operation have succeeded all the same. This also holds when an agent has written something else before that the build
  reads. **One rule holds for this and for adding an item:** what an agent writes is its own to write, and what would be
  evaluated because of it takes Open Solutions. Adding an item asks for it beforehand and refuses, because it promises
  the item as the evaluated project has it. A reference is told by the text of the file alone, so here only the
  evaluation is left for later. A person's change of references loads the solution again, and so ends the waiting as
  every loading by a person does.
- **REFS-054** (stage 1) — **Names, spellings and links for an agent** (decision, 2026-12-26). For an agent only the
  projects in its folders count: a name that one of them has means that one, also when a project outside has it too, and
  a name or a path that only a project outside has is answered with the same sentence as one that no project has. A path
  leads to the same project whatever its `..` are and, where the system makes no difference, its letter case; it counts
  where it leads, so one that begins in the agent's folders and ends outside is outside. Where a link leads out, the
  operation fails with the sentence of MCPOPTIONS-059, both for the project file and for an added project, and nothing is
  written (FILEOP-212).
- **REFS-055** (stage 1) — **Taking a reference away needs Delete Files in every way** (decision, 2026-12-26): Remove in
  the tree, Edit > Delete while it means that, OK in the dialog, whoever unchecked the project, and an agent's answer
  `save` to the question of FILEOP-094 when a reference is taken away after it, also when a person caused the question.
  An answer that is refused leaves the question open. The permission is looked at once more right before the file is
  written (MCPOPTIONS-041). If it was switched off by then, or MCP was, nothing is written, and the operation has failed
  with the text of MCPOPTIONS-043.
- **REFS-056** (stage 1) — **What a person does and an agent reads** (decision, 2026-12-26). Nothing that a person does
  with references tells an agent the name or the path of a project outside its folders, and no permission opens it:
  - while the dialog lists such a project, a text that a person has typed in its search box is withheld: `searchText` is
    null, `withheld` says why, and the sentence that nothing was found is left out. What the agent has typed itself it
    reads as it is;
  - when such a project is selected, the selected row is null. That it is checked can be read;
  - a dialog that a person opened for such a project tells an agent neither its name nor its path, and its OK is refused;
  - in the status bar and in `solution-explorer.file-operations`, a reason that may name such a project reads "The
    references could not be changed.", as in the dialog, and a target that is one reads "a project outside the folders AI
    agents may use". A person reads all of it in full.
- **REFS-057** (stage 1) — **Whose operation it is, and when the solution goes** (decision, 2026-12-26). An agent's OK in
  a person's dialog is the agent's: its folders and permissions count, and so does REFS-053. When the solution is closed
  or another one is opened while an operation goes on, whoever does it, the operation stops: a project file that is not
  yet written is left as it is, and one that is written stays written. The solution that is open afterwards takes nothing
  of it in, and nothing is read again because of it.
- **REFS-059** (stage 2) — **The commands of the startup choice and the profiles** (decision), all of which also work
  headless and through MCP. `profile` is the name of a profile; `shared` (`true` or `false`) says in which file it is and
  is needed only when both have that name. `project` is the full path of a project file of the solution. They are refused
  without a solution, and while a build runs or a program is debugged, as choosing the startup project is.

  | Command | Parameters | What it does |
  |---|---|---|
  | `debug.set-startup-choice` | `choice`: `current-selection`, `single` or `multiple` | `multiple` takes the profile chosen last, otherwise the first one, and makes "New Profile" when there is none (REFS-043) |
  | `debug.select-launch-profile` | `profile`, `shared` | makes the profile the startup item |
  | `debug.new-launch-profile` | `name`, `shared` | adds a profile without actions, not shared unless `shared` is `true`; without a name it is "New Profile", "New Profile (1)" and so on |
  | `debug.copy-launch-profile` | `profile`, `shared`, `name` | adds a copy to the same file, with everything that is in the original; without a name it is the original's name with " (1)" and so on |
  | `debug.rename-launch-profile` | `profile`, `shared`, `newName` | |
  | `debug.delete-launch-profile` | `profile`, `shared` | |
  | `debug.share-launch-profile` | `profile`, `isShared` | moves the profile to the other file: it is added there first and then taken out here |
  | `debug.set-launch-action` | `profile`, `shared`, `project`, `action`: `none`, `start` or `start-without-debugging` | a project that had no action is added at the end |
  | `debug.move-launch-project` | `profile`, `shared`, `project`, `position` | puts the project at that place in the order, the first being 1 |

  A command that writes a file returns at once with the number of its change; the state tells how it went on.
- **REFS-060** (stage 2) — **State `debug.launch-profiles`** (decision), a long state: `choice` (`current-selection`,
  `single` or `multiple`), `chosenProfile` (`name` and `isShared`, or null when no profile is started), `problem` (why what
  is started by the choice cannot be, or null), `fileProblems` (a sentence for each broken file), `changes` (the last 20
  changes, the newest first, with `number`, `state`: `writing`, `succeeded` or `failed`, and the `reason` of a failure),
  `profileCount`, `firstProfile` and `profiles`: those of the shared file first, each in the order of its file, with
  `name`, `isShared`, `isDuplicate`, `isChosen` and `projects` in the order of starting. Each project has its `path`, its
  `name`, its `action` and `isInSolution`.
- **REFS-065** (stage 2) — **What agents need for profiles** (decision; ADR 0006). What is started later is decided by the
  startup choice and the profiles, so every command of REFS-059 needs Run Programs, and deleting a profile needs Delete
  Files as well. The files must lie in the folders the agent may use, also where a link leads. The permission and the
  folders are looked at once more right before a file is written.
- **REFS-066** (stage 2) — **The page is a draft** (decision). Nothing that is done in it is written or changes what is
  started before "OK" or "Apply"; "Cancel", Esc and closing the window leave everything as it was. "OK" closes the page
  once everything is written, "Apply" leaves it open and is enabled only when something was changed. The page takes in
  what others change in the files as long as nothing was changed in it. Projects that come into the solution or leave it
  come and go in the page at once. The page closes when the solution is closed or another one is opened.
- **REFS-067** (stage 2) — **Writing the page** (decision). The changes are made to the files as they are at that moment,
  in the order in which they were made in the page. All of them are made or none: each file is written in one piece, and
  when the second one cannot be written the first gets back what it held (one that was not there before stays as a file
  without profiles). When a change does not fit any more, because
  its profile is gone or its name was taken meanwhile, nothing is written, the page says why and stays open with all
  that was done in it. What is started is changed only after the files are written, and only if it was changed in the page.
- **REFS-068** (stage 2) — **The table** (decision) has every project of the solution, also an unloaded one, each once:
  first those that the profile starts, in the order of starting, then the others in the order of the solution. A row
  stays where it is when its action changes, and the arrows move any row by one; the projects with an action are started
  in the order of their rows. Two projects with one name have their folder in parentheses (STARTBAR-011). Projects of the
  profile that the solution does not have are not shown and stay in the file, in their place. "Debug Target" is not
  implemented and red (open question 2).
- **REFS-069** (stage 2) — **What cannot be changed** (decision). A duplicate (REFS-063) is listed but cannot be selected.
  The page says which file is broken (REFS-061); the profiles in it can be selected but not changed, copied, renamed,
  deleted or shared, and none can be added to it. While a build runs or a program is debugged, "OK" and
  "Apply" are disabled and the page says why; the draft can still be changed. With "Multiple startup projects" on and no
  profile left, they are disabled too. While a profile is renamed, the page says why the typed name cannot be used, if so,
  and they are disabled as long; Enter, "OK", "Apply" and leaving the box take a name that can be used, and Esc gives the
  renaming up.
- **REFS-070** (stage 2) — **The commands of the page** (decision), all of which also work headless and through MCP.
  `solution-explorer.configure-startup-projects` opens the page and is disabled without a solution. All the others are
  disabled while the page is closed, and those of a choice that is off are disabled as its controls are.

  | Command | Parameters | For an agent |
  |---|---|---|
  | `debug.set-startup-page-choice` | `choice`, as in REFS-059 | harmless |
  | `debug.set-startup-page-project` | `project`: the project of "Single startup project:" | harmless |
  | `debug.select-startup-page-profile` | `profile`, `shared` | harmless |
  | `debug.new-startup-page-profile`, `debug.copy-startup-page-profile`, `debug.delete-startup-page-profile` | | harmless |
  | `debug.rename-startup-page-profile` | `newName`; without it the name can be typed in the list | harmless |
  | `debug.type-startup-page-name` | `text`: what stands in the box | harmless |
  | `debug.end-startup-page-rename` | `keep`: `true` takes the typed name, `false` gives it up | harmless |
  | `debug.share-startup-page-profile` | `isShared` | harmless |
  | `debug.select-startup-page-row` | `project` | harmless |
  | `debug.set-startup-page-action` | `project`, the selected one when left out; `action`, as in REFS-059 | harmless |
  | `debug.move-startup-page-row` | `direction`: `up` or `down`, for the selected project | harmless |
  | `debug.confirm-startup-page`, `debug.apply-startup-page` | | Run Programs, and Delete Files when a profile that is in a file was deleted in the page, whoever did it |
  | `debug.cancel-startup-page` | | harmless |

  The two that write return the number of the change (REFS-060) when a file is written. For an agent the folders and the
  permissions are looked at once more right before (REFS-065).
- **REFS-071** (stage 2) — **State `debug.startup-page`** (decision), a long state, null while the page is closed: `choice`,
  `singleProject`, `profiles` (each with `name`, `isShared`, `isDuplicate`, `isSelected` and `canBeChanged`), `renaming`
  (`text` and `problem`, or null), `rowCount`, `firstRow` and `rows` of the selected profile (each with `path`, `name`,
  `label`, `action` and `isSelected`), `fileProblems`, `message`, `hasChanges`, `isWriting`, `canConfirm`, `canApply` and
  `notImplemented`, the parts of the page that do nothing yet.
- **REFS-072** (stage 2) — **Keys of the page** (decision). Tab and Shift+Tab go through the controls that are enabled.
  Up and Down choose in the list of profiles and in the table; F2 renames and Delete deletes the profile while the list
  has the focus. In the table Alt+Up and Alt+Down move the row, and Space takes the next of the three actions. Space
  presses the control that has the focus, or opens its list. Enter is "OK" unless a button has the focus, and Esc is
  "Cancel".

## Measurements

At 100% display scale.

| Item | Value | How measured |
|---|---|---|
| Dialog for references | 784 × 542 px, can be made larger; tree 170 px, table 417 px, right part 190 px wide | capture 23-31-19 |
| Rows | 16 px high; head 20 px | same |
| Buttons | 75 × 23 px, 6 px apart | same |
| Startup page | 1203 × 618 px; list of profiles 192 px, table 710 px wide, its rows 24 px high | capture 23-35-41 |

The product draws its title bar and buttons, and the whole startup page, in light colors. Rustide draws them in its
theme (decision).

Captures, in `plan/inspiration/observer-2026-12-25/`: 2026-12-25-23-31-19.png, 2026-12-25-23-31-37.png,
2026-12-25-23-31-42.png, 2026-12-25-23-32-13.png and 2026-12-25-23-32-32.png (the dialog), 2026-12-25-23-38-14.png and
2026-12-25-23-38-19.png (a reference unchecked), 2026-12-25-23-33-12.png (the references in the tree),
2026-12-25-23-33-39.png and 2026-12-25-23-34-30.png (a circle), 2026-12-25-23-35-12.png (removed),
2026-12-25-23-35-21.png (startup project), 2026-12-25-23-35-41.png, 2026-12-25-23-35-44.png, 2026-12-25-23-36-07.png and
2026-12-25-23-36-11.png (several), 2026-12-25-23-37-00.png and 2026-12-25-23-37-14.png (start button and tree).

## Edge cases

- **The solution has one project**: the table is empty and says that there is no other project (decision).
- **A reference to a project that is not in the solution** is not in the table, and OK leaves it as it is (decision).
- **The reference already closes a circle**, written by hand: its row can still be unchecked (decision).
- **An unloaded project** is listed and can be checked, since only its path is needed; one whose file is missing is not
  (decision).
- **The project file was changed outside meanwhile**: OUTSIDE's rules for project files; the dialog's changes are
  applied to the new content.
- **A project removed from the solution** stays referenced in the files of the others; the tree marks the reference
  (SETREE).

## Out of scope

- References to files, packages (their own window), COM and shared projects.
- Dependencies for the build order only (BUILD-061), and other pages of a solution's properties.
- Launch profiles of a single project.
- The command that finds and removes references that are not used.

## Open questions

1. Should Stop Debugging also end the programs that were started beside the debugged one (REFS-064)? Default: no, until
   several programs can be debugged at once.
   **Observed 2026-12-29:** in the product it does not: the program with "Start without debugging" goes on running after
   Stop Debugging, and Restart starts one more copy of it (`../debugger/running-and-stepping.md`, question 21).
   *Decided 2026-12-29:* no, also with several debugged programs; Restart starts no second copy (DEBUGRUN-160).
2. The public documentation does not show in which field of a profile "Debug Target" (REFS-043) is kept. Rustide keeps
   such a field like everything that it does not know, and neither reads nor writes it, until an allowed source shows it.
   **Observed 2026-12-29:** a profile holds the field `DebugTarget` in the entry of a project, beside `Path` and
   `Action`, with the name that was chosen in the list. A project whose "Debug Target" was left empty has no such field;
   nor has it an entry when its action is "None" (REFS-044).
3. What does the page show beyond REFS-040 to REFS-045?
   **Observed 2026-12-29**, with a library and three console programs that have no launch profiles of their own:
   - **"Debug Target"** is empty and dimmed while the action is "None". With an action it can be opened, and holds the
     project's own name and "WSL" (2026-12-29-12-55-43.png); it stays empty until something is chosen, and the project
     starts all the same. *Differs from REFS-043*, where the list was thought to be empty for a program without launch
     profiles.
   - **The rows** are in the order of the solution file, not in that of the tree. The library is in the table and can be
     given the same three actions. Choosing "Multiple startup projects" selected no row; a click into a box selects its
     row. The arrows stand to the right of the table, one above the other (2026-12-29-12-55-23.png).
   - **After OK** the solution's row in the tree is bold and no project is (REFS-045). The toolbar has, left of the
     start button, a box of its own with a gear: it shows "New Profile", and before that the single startup project. Its
     list has the profiles first, the one in use with a check mark, then a line, then the projects that can be started,
     without the library (2026-12-29-12-56-12.png). The start button itself says "Start", and its list has "Start", a
     line and "Configure Startup Projects..." (2026-12-29-12-56-00.png).
   - **Order:** the page opened again shows the projects with an action first, in the order of the profile, and those
     with "None" below. The arrow down moves the selected project one place, also past one with "None". After OK the
     file had the new order, and the programs started in it, the one without the debugger between the two others
     (2026-12-29-13-19-24.png).
   - **"Share profile"** checked and OK: the profile went to `Quay.slnLaunch`, with the same fields, and
     `Quay.slnLaunch.user`, which held no other profile, was gone.
