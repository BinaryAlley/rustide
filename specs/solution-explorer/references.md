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
- **REFS-023** (stage 1) — **Remove elsewhere** (decision). Until projects can be taken out of a solution
  (stage 8 of [file-operations.md](file-operations.md)), Remove is implemented for references only; for a project or a
  solution folder it is disabled.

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
  second half inferred: it was empty for a program without any). Choosing "Multiple startup projects" while there is no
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

None.
