# Configurations and platforms

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured; its dialogs were white
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the product (not kept in the repository): the toolbar's two boxes with their
tooltips and open lists, the Configuration Manager at rest and with each of its lists open, and the dialogs for new and
edited solution configurations and platforms;
https://learn.microsoft.com/en-us/visualstudio/ide/understanding-build-configurations and
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-create-and-edit-configurations (pages dated 2026-10-20);
https://learn.microsoft.com/en-us/visualstudio/ide/walkthrough-building-an-application (2026-10-20), with its published
screenshot of the dialog for a new project platform;
https://learn.microsoft.com/en-us/visualstudio/extensibility/internals/solution-dot-slnx-file and
https://learn.microsoft.com/en-us/visualstudio/extensibility/internals/solution-dot-sln-file (2026-11-23)

## Summary

A **solution configuration**, such as Debug or Release, and a **solution platform**, such as Any CPU or x64, together
say how the solution is built: which projects take part, and in which of its own configurations and platforms each one
is built. One pair is active, shown in two boxes on the main toolbar, where the user switches it before building. The
**Configuration Manager** shows and changes what each pair means for each project. Stages, the meaning of the sources
and the rules for all build specs are in [shared-behavior.md](shared-behavior.md); **the captured dialogs are white, and
Rustide draws them in its theme** (BUILDBASE-010).

Positions are main window coordinates as in MAINWIN-003, recovered from the boxes' known places.

## Requirements

### Toolbar boxes

- **BUILDCONFIG-001** (stage 2) — After Undo and Redo and a separator, the toolbar holds two drop-down boxes: the
  solution configuration, 65 px wide, and the solution platform, 110 px wide, 6 px after it (capture, MAINWIN-013,
  MAINWIN-014). Each shows the active value. A name too long for the box is cut off with "..." (inferred).
- **BUILDCONFIG-002** (stage 2) — **Tooltips**: "Solution Configurations" and "Solution Platforms" (capture; look and
  place MAINWIN-042).
- **BUILDCONFIG-003** (stage 2) — **Under the pointer** the box's fill gets lighter, and its border, text and arrow stay
  as they are (capture; THEMEDARK-200). While its list is open, the box has the same fill and a lighter border on all
  four sides (capture; THEMEDARK-201).
- **BUILDCONFIG-004** (stage 2) — **The lists** (capture). A click anywhere on a box opens its list directly under it,
  left borders in line. The list is not the menu control: its rows are 19 px tall, with no padding above the first and
  below the last, no icon column and no separators, and the text starts 8 px from the list's left border. Both lists are
  149 px wide, as wide as their longest row needs. Fill, border and shadow are the menus' (THEMEDARK-201). When all
  rows fit under the box, no scroll bar is drawn. When they do not, the list shows a scroll bar at its right edge and is
  that 17 px wider, so that no row and no highlight is covered by it (operator, 2026-12-22).

  | Configuration list | Platform list |
  |---|---|
  | Debug | Any CPU |
  | Release | x64 |
  | Configuration Manager... | x86 |
  | | Configuration Manager... |

  The names are the solution's, in the solution's order; the last row is always there. No mark shows the active value
  (capture).
- **BUILDCONFIG-005** (stage 2) — Choosing a name makes it active and closes the list; "Configuration Manager..." opens
  the dialog of BUILDCONFIG-030 (public documentation) and is drawn in the red until stage 4. Esc or a click elsewhere
  closes the list without a change (inferred). The row under the pointer has the menus' highlight, 2 px inside the
  list's border at the left and the right and as tall as the row, 19 px (observed). When the list opens, the row of the
  active value has it (observed).
- **BUILDCONFIG-006** (stage 2) — **Keyboard** (inferred): while a list is open, Up and Down move the highlight, Enter
  chooses, and typing letters goes to the next name that starts with them. Opening a list takes the focus, and closing
  it gives the focus back to where it was.
- **BUILDCONFIG-007** (stage 2) — With no solution open both boxes are empty and disabled, in the colors of
  THEMEDARK-042 (inferred). While a build runs they are disabled and keep their text, in the disabled gray (BUILD-031).

### The active pair

- **BUILDCONFIG-020** (stage 1) — **The default** when a solution is opened for the first time: the configuration named
  "Debug" if there is one, otherwise the solution's first, and the platform "Any CPU" if there is one, otherwise its
  first (inferred from "the default build configuration is Debug", public documentation). A solution file that names no
  configurations has Debug and Release, and one that names no platforms has Any CPU (public documentation).
- **BUILDCONFIG-021** (stage 2) — **Changing the pair** applies to the whole IDE, not only to the next build: the
  projects are evaluated again in the background, Solution Explorer shows the files they have in the new pair, and code
  coloring follows its symbols, so that the inactive branches of `#if DEBUG` change (public documentation: the active
  configuration gives the IDE its context; the list is inferred). The boxes show the new value at once, and until the
  evaluation has ended everything else keeps its old state (decision). Choosing another pair meanwhile drops the one
  under way (AGENTS.md rule 26).
  - **Which pair counts for a project** (decision, 2026-12-26): never the names of the solution as they stand, but the
    project's own pair, as a build has it (BUILDCONFIG-023). A solution's "Any CPU" is the platform `AnyCPU` of its
    projects. So a project that is read again, for whatever reason (its packages were restored, its references or files
    changed, it was added), has the same files, symbols and start target (STARTBAR-015) as at the first reading, as long
    as the pair is the same.
  - This holds for a project that the solution file maps to other names too, and the first reading is one in the active pair
    like every later one (BUILDCONFIG-024, BUILDCONFIG-025). When a remembered pair (BUILDCONFIG-022) is known only after the
    first reading has begun, it is applied as a change of the pair (decision, 2026-12-26).
- **BUILDCONFIG-022** (stage 2) — **Remembered for each solution** and each user: opening the solution again brings back
  the active pair (inferred). It is kept in Rustide's own folder in the user's configuration folder, next to the
  settings file (ADR 0004), not in the solution's folder, so nothing new appears in the user's repository (decision). If
  the remembered name no longer exists, BUILDCONFIG-020 applies.
- **BUILDCONFIG-023** (stage 2) — **What a pair means for a project** comes from the solution file: the project's
  configuration, its platform and whether it is built. A project for which the file says nothing is built in the
  configuration and platform of the same names (public documentation for the newer file format), also when it does not list
  them, as a build does (BUILDCONFIG-024). Names are compared ignoring case (public documentation).
  - Only where a pair is new and the Configuration Manager has to propose something for a project without such a
    configuration or platform, it proposes the one whose configuration name matches, whatever its platform, otherwise the
    first one the project lists (public documentation for new configurations; decision, 2026-12-26).
- **BUILDCONFIG-024** (stage 2) — **The language host finds the pair of each project** (decision, 2026-12-26), for building,
  evaluating and its language services in one place, from the solution file as it is on the disk then: the pair that the file
  gives the project, also when the project is not built in it; for a project of which the file says nothing, or that is not in it, the pair of
  the same names, with `AnyCPU` for "Any CPU". A solution pair that the file does not have counts as one of which it says
  nothing. When the file cannot be read, evaluating goes on in the pair of the same names and does not fail for that; what is
  told about the projects then says nothing of the file.
  - Only a build still refuses a pair that the solution does not have, and a solution file that cannot be read, because it
    would otherwise build something else than was asked for (decision, 2026-12-26).
- **BUILDCONFIG-025** (stage 2) — **What the messages say** (decision, 2026-12-26; protocol version 24). The request to evaluate projects has the solution's
  absolute path as `solutionPath` in the place of its folder; the folder follows from it. For a folder that is open without a solution
  it is the path of the project itself. `configuration` and `platform` are always those of the solution, from the first reading on, so that the
  first and every later reading agree; without them the solution's default counts (BUILDCONFIG-020). The host refuses a request in which
  this path, or the path of a project, is not absolute: it evaluates nothing, and the response is a failure that says so (decision,
  2026-12-26).
- **BUILDCONFIG-026** (stage 2) — **The language services** use for each project the symbols and references of its own pair. Two
  projects that need each other keep their reference whatever pairs they have. A change of the solution pair that changes no
  project's pair needs no new load (inferred; it may load all the same as long as that is not measured to matter).

### Configuration Manager

- **BUILDCONFIG-030** (stage 4) — **Opened** from both lists, from Build > Configuration Manager... and from the
  solution's context menu (capture, public documentation). It is a modal dialog titled "Configuration Manager"
  (capture). From top to bottom (capture):
  - "Active solution configuration:" at the left and "Active solution platform:" at the right, each with a drop-down box
    under it;
  - "Project contexts (check the project configurations to build or deploy):";
  - a grid with the columns "Project", "Configuration", "Platform", "Build" and "Deploy";
  - a "Close" button at the bottom right, which is the default button.

  Sizes are in Measurements. The dialog can be made larger, and the grid takes the room (inferred).
- **BUILDCONFIG-031** (stage 4) — **The grid** has one row for each project that can be built, in alphabetical order
  (capture). Each row holds the project's name, cut off with "..." when too long (capture), a drop-down box with the
  project's configuration, one with its platform, a check box "Build" and a check box "Deploy". It scrolls with a scroll
  bar at its right, and only visible rows are drawn (capture for the scroll bar; decision). Dragging the line between
  two headings changes a column's width, and clicking a heading sorts by it (inferred).
- **BUILDCONFIG-032** (stage 4) — **Deploy**: in the capture all these check boxes are empty and disabled. Rustide
  cannot deploy, so they always are, and the heading is drawn in the not-implemented red (decision).
- **BUILDCONFIG-033** (stage 4) — **The two boxes on top** list the solution's names, then "<New...>" and "<Edit...>"
  (capture). Choosing a name makes it the active one, also in the toolbar, and the grid shows what it means (public
  documentation). "<New...>" opens BUILDCONFIG-040 or BUILDCONFIG-042, "<Edit...>" opens BUILDCONFIG-044, and after
  either the box shows a name again, never these words (inferred).
- **BUILDCONFIG-034** (stage 4) — **A project's two boxes** list the project's own names in the project's order, then
  "<New...>" and "<Edit...>" (capture for the configuration, observed for the platform; public documentation). In the
  capture the project's order differs from the solution's. Choosing a name changes what the pair shown on top means for
  this project (public documentation). Nothing checks that a project's platform fits the solution's (public
  documentation).
- **BUILDCONFIG-035** (stage 4) — The "Build" check box says whether the project takes part when the solution is built
  in this pair (public documentation). Space switches it in the selected row (inferred).
- **BUILDCONFIG-036** (stage 4) — Every change applies at once; there is no OK and no Cancel (capture: only Close).
  Close, Esc and Enter close the dialog (inferred).

### New and edited names

- **BUILDCONFIG-040** (stage 4) — **Dialog "New Solution Configuration"** (capture): "Name:" with an empty, focused text
  box; "Copy settings from:" with a drop-down box that holds "<Empty>", which is chosen, and the solution's
  configurations; a check box "Create new project configurations", checked; "OK", the default button, and "Cancel".
- **BUILDCONFIG-041** (stage 4) — **OK** adds the configuration, makes it active and closes the dialog (public
  documentation). With a configuration to copy from, every project gets the mapping it has there (public documentation).
  With "<Empty>", each project gets its configuration of the same name if it has one, otherwise as BUILDCONFIG-023 says
  (public documentation). With the check box set, each project also gets a configuration of that name, with the settings
  of the one copied from (public documentation for the new configuration; its settings inferred).
- **BUILDCONFIG-042** (stage 4) — **Dialog "New Solution Platform"** (capture): "Type or select the new platform:" with
  a drop-down box the user can also type into, filled with a known platform the solution does not have, its text
  selected (capture: "ARM32"); "Copy settings from:" with "<Empty>" and the solution's platforms, where "Any CPU" is
  chosen; a check box "Create new project platforms", checked; "OK" and "Cancel". The list offers "ARM32", "ARM64",
  "x64" and "x86", without those the solution has (observed in a solution with "Any CPU" only).
- **BUILDCONFIG-043** (stage 4) — **For a project** the dialogs are "New Project Configuration" and "New Project
  Platform", with "Name:" and "New platform:" (public documentation, observed for the platform). Their check
  boxes read "Create new solution configurations" and "Create new solution platforms" (public documentation, observed
  for the second, which is checked); with them set, the solution gets the name too and the new one becomes active, while
  the other projects keep their platform in it (observed). Otherwise they work like the solution's.
- **BUILDCONFIG-044** (stage 4) — **Dialogs "Edit Solution Configurations" and "Edit Solution Platforms"** (capture):
  "Name:" or "Platforms:" above a list of the names, the active one selected (observed); the buttons "Remove" and
  "Rename" at its right; a check box under the list, not checked, that says whether removing a name also removes it from
  the projects that no longer use it (the text is ours; capture for its meaning); and "Close", the default button. "Edit
  Project Configurations" and "Edit Project Platforms" look the same without the check box (public documentation for the
  first title, the rest inferred).
- **BUILDCONFIG-045** (stage 4) — **Rename** turns the selected row into a text box with the whole name selected. Enter
  or leaving the box applies it (inferred), Esc puts the old name back (observed). A slow second click on the selected
  row starts renaming too (observed). Everything that used the old name uses the new
  one, the active pair included (inferred). F2 does the same as the button (inferred).
- **BUILDCONFIG-046** (stage 4) — **Remove** asks first, in a themed question with the name in it and the buttons
  "Remove" and "Cancel", Cancel being the default, since project settings can be lost (decision). The last remaining
  name cannot be removed: its button is disabled (observed). Removing the active one makes the first remaining one
  active (inferred). While a build runs or a program is debugged (BUILD-031), Remove cannot be answered: the answer
  fails, saying which of the two goes on, and the question stays open (QUESTION-070; decision, 2026-12-23).
- **BUILDCONFIG-047** (stage 4) — **Which names are allowed**: not empty, not one that exists already (ignoring case),
  and without `\ / : * ? " < > | ;` or a line break, since names become folder names and parts of the solution file
  (decision). While a name is not allowed, OK is disabled and a line under the box says why, in our own words. An empty
  box disables OK without a message (decision).

### Where changes go

- **BUILDCONFIG-050** (stage 4) — Configurations, platforms and mappings of the solution are written to the solution
  file, those of a project to its project file (public documentation). Everything else in these files stays as it is,
  with its order, comments and line endings (decision).
- **BUILDCONFIG-055** (stage 4) — **Only what differs is written** (decision, 2026-12-26). That is a name that is new,
  changed or gone, and what a project is built as in a pair that somebody has changed or that is new. A file in which
  nothing differs is not written at all. How an element or a line is written does not matter: quotes, spaces, line
  breaks inside a tag, several elements in one line. What stands in a comment is no entry.
  - A renamed name keeps its place, and **what belongs to it goes with it**. Taking a name away and adding another one is
    no renaming, also when the new one stands in the same place. Several renamings before one save count as one, and two
    names can be swapped; a list that has the same names afterwards is not written.
    - In a project file every condition that compares the configuration, the platform or both joined, such as
      `'$(Configuration)|$(Platform)' == 'Old|AnyCPU'`, with the old name gets the new one, on whatever element it stands
      and whatever its spaces, quotes and letter case. A condition with several comparisons gets it in each of them.
      What else is in a condition, such as a function that looks for a part of the name, stays as it is.
    - If the old name still stands in such a part of a condition about the configuration or platform, the message after
      saving names the file and says that a condition in it may still mean the old name.
    - In a solution file the entries that say whether a project is deployed go with a renamed name of the solution. In a
      `.sln` file, where they also name what the project is deployed as, that goes with a renamed name of the project.
      In a `.slnx` file they say only yes or no.
    - Files that a project imports are never changed, and nothing is said about them.
    - When a name is taken away, conditions and entries about deploying stay as they are written.
  - A name, or what a project is built as, that another program has written into the file since the solution was opened
    stays, unless the user has changed the same.
  - In a `.slnx` file a rule for several pairs that no longer holds for all of them gives way to one for each pair that
    needs it.
  - In a project file the names go into the properties `Configurations` and `Platforms` that always hold: in a
    `<PropertyGroup>` directly in the project, without a condition. If there is none, the first such group gets them,
    or a new one at the end.
- **BUILDCONFIG-056** (stage 4) — **What cannot be written safely is refused** (decision, 2026-12-26). Nothing is written,
  and the message names the file and says why. Save All and a build then behave as with any file that cannot be saved
  (BUILD-021). This is so when
  - the file is no valid solution or project file, for example because an element or a section has no end;
  - a project file gives the names that change under a condition, since they would then hold only sometimes;
  - the new text would lack something of the old one that was not to be changed, or would not say what was changed.
    Rustide compares both before it writes: every project, folder, other element, comment and line.
    The old name of a renaming, where BUILDCONFIG-055 replaces it, is all that may differ beside the names and rules.
- **BUILDCONFIG-057** (stage 4) — **What follows a save** (decision, 2026-12-26). Once the files are written, whatever
  had them written, Rustide goes on as after a Git operation that changed them:
  - a project that is built as something else in the active pair now, or whose own file was written, is read again, and
    the language services load the solution again (OUTSIDE-070, OUTSIDE-073). Nobody has asked for this reading, so it is
    Rustide's own and waits when an agent has changed the files (MCPOPTIONS-065);
  - an open tab with one of these files shows what was written, as one step that Undo takes back (OUTSIDE-011). A tab with
    unsaved edits keeps them, and the user is asked (OUTSIDE-020).

  A file that could not be written brings nothing of this about.
- **BUILDCONFIG-052** (stage 4) — Changes count as unsaved changes of these files. They are written with Save All, with
  Save Selected Items (FILECMD-022), and before every build (BUILD-020); closing the solution asks as for documents
  (EDITOR-121) (decision), and so does exiting Rustide, in the one question that also lists the documents (EXITING-005;
  decision, 2026-12-25).
- **BUILDCONFIG-053** (stage 4) — A file that another program changed meanwhile is read again before writing, and only
  the changed parts are replaced. If that is not possible nothing is written, and the status bar names the file
  (decision).
- **BUILDCONFIG-054** (stage 4) — **Saving for an agent** (decision, 2026-12-23; BUILDBASE-053, MCPOPTIONS-054,
  MCPOPTIONS-059). A save that an agent starts writes the changed solution and project files that are in the folders
  the agent may use, and leaves the others unwritten and still changed, whoever changed them. This holds for Save All,
  for Save Selected Items, for the save before the agent's build (BUILD-024) and for the answer Save before the solution
  closes or Rustide exits.
  - Where a file's path leads is looked up on disk right before the file is written, so a project that is reached
    through a link leading outside is left out too.
  - The result of Save All and of Save Selected Items is failed and names each file that its path shows to be outside,
    with the sentence of MCPOPTIONS-059, as for a document that is left out (MCPOPTIONS-054). A file that only the disk
    shows to be outside is named in the status bar once the save has ended (FILECMD-035).
  - A file that was written no longer counts as changed, also when another one was left out or could not be written.
  - When a file was left out before the solution closes, the solution stays open and the status bar names the file. When
    one was left out before Rustide exits, Rustide stays open in the same way (decision, 2026-12-25).

### Automation

- **BUILDCONFIG-060** (stage 2) — **State `build.configurations`**, read whole: the solution's configurations and
  platforms in order, the active pair, and whether the projects are still being evaluated for it. Commands:
  `build.set-configuration` and `build.set-platform`, each with a `name`. An unknown name is refused with a message that
  lists the known ones; so is a change during a build (AGENTS.md rules 22 and 61).
- **BUILDCONFIG-061** (stage 4) — **State `build.configuration-manager`**, a long state (LONGSTATE-001) whose list is
  the grid's rows; its other fields are the two boxes and an open dialog on top of it (BUILDBASE-013). These
  commands work without the dialog being open (AGENTS.md rule 22): `build.set-project-context` sets a project's
  configuration, platform and Build check for the active pair; `build.create-configuration`,
  `build.rename-configuration`, `build.remove-configuration` and the same three for `platform` change the names of the
  solution, or of a project when its path is given.
- **BUILDCONFIG-062** (stage 2) — **Permissions for agents**: changing the mapping is harmless.
  Choosing the active configuration or platform makes the language host load the solution again, and that can run what a
  project file says, so it needs **Open Solutions** (decision, 2026-12-25; ADR 0006). Without it the active pair stays as
  it is, and the language host is asked for nothing.
  - This holds for every way to another active pair: the two commands of BUILDCONFIG-060, the boxes of the Configuration
    Manager (`build.manager-choose-solution-configuration` and `build.manager-choose-solution-platform`), and creating,
    renaming or removing a name when the active name of the solution would be another one afterwards. Such a command is
    refused as a whole. Creating and renaming that leave the active pair alone are harmless.
  - Removing a name asks first and loses settings, so it needs Delete Files; without it an agent gets no question, and
    with it the question of BUILDCONFIG-046, which it can answer. Removing the active name needs Open Solutions as well,
    also for the answer: that question is a kind of its own, `build.remove-active-name`, beside `build.remove-name`. An
    agent can always answer Cancel (ADR 0006, BUILDBASE-055).
- **BUILDCONFIG-063** (stage 4) — **Commands for the Configuration Manager's boxes and grid** (AGENTS.md rule 22):
  `build.manager-open-solution-configuration-list`, `build.manager-open-solution-platform-list`,
  `build.manager-open-project-configuration-list` and `build.manager-open-project-platform-list` (with `project`) open
  the corresponding drop-down list in the dialog, and `build.manager-close-list` closes it without a choice.
  `build.manager-sort-column` with `column` (`project`, `configuration`, `platform`, `build` or `deploy`) sorts the
  grid by that column, the next use turning the direction around and then going back to alphabetical order.
  `build.manager-set-column-width` with `column` and `width` changes that column's width in logical pixels, but not
  below the narrowest column width. All of them are harmless for agents. Choosing a row of the lists for the solution is
  not (BUILDCONFIG-062).
- **BUILDCONFIG-064** (stage 2) — **What the states also say**: `build.configurations` also has
  `configurationListOpen`, `platformListOpen` and `hasUnsavedChanges`; the toolbar state gives each box its label
  ("Solution Configurations" and "Solution Platforms") and whether its list is open; and `build.configuration-manager`
  also has `sortColumn`, `sortDirection` (`up` or `down`, or null), `columnWidths` (the five widths in logical pixels)
  and `managerList` (the open list of the dialog, as `solutionConfiguration`, `solutionPlatform`, or an object naming
  the project and its configuration or platform list; null when none is open).
- **BUILDCONFIG-065** (stage 4) — **A project outside the agent's folders** (decision, 2026-12-23; BUILDBASE-053,
  MCPOPTIONS-059). The configurations and platforms of a project are written to its project file (BUILDCONFIG-050), so
  changing them counts as changing that file, also before it is saved. An agent's command that would change them for a
  project whose file is outside the folders the agent may use is refused: nothing changes, no question opens, and the
  result is the sentence of MCPOPTIONS-059 with the path of the file. It does not matter how the agent reaches the
  action (MCPOPTIONS-055): a command of BUILDCONFIG-061 that names the project, OK in a New dialog, or Rename and Remove
  in an Edit dialog, also in a dialog that a person opened, which then stays open as it was.
  - **A command for the whole solution** that would also change such a project is refused as a whole: it names the
    project file and changes nothing, neither the solution nor the other projects. These are
    `build.create-configuration` and `build.create-platform` with `createInProjects`, a removal with
    `removeFromProjects`, and the same through the dialogs.
  - **`build.set-project-context`** and the boxes of the grid change only the solution file (BUILDCONFIG-050), so an
    agent may use them for every project, wherever its file lies.
  - The solution file is checked in the same way. It lies in the solution's folder, which an agent may always use, so
    only a folder that is closed to agents (MCPOPTIONS-054) can stand in the way.
  - The check goes by the path of the file as the solution names it, and by where that path led on disk when the project
    was read in the background (decision, 2026-12-23), so a project that is reached through a link leading outside is
    refused too. The user interface does not ask the disk (AGENTS.md rule 24). The link is followed once more when the
    file is written (BUILDCONFIG-054), since it can have changed.
  - Shortly after the solution opened, where the path of a project leads may not be known yet. Until it is, an agent is
    refused the change, with a sentence that says so and that it can try again (decision, 2026-12-23).
- **BUILDCONFIG-066** (stage 4) — **An agent's answer is checked like its own command** (decision, 2026-12-23;
  QUESTION-062). When an agent gives the answer Remove to the question of BUILDCONFIG-046 that somebody else caused,
  removing goes on for that agent. If it would change a file outside the agent's folders (BUILDCONFIG-065), nothing is
  removed, the agent's answer fails with the sentence of BUILDCONFIG-065, and the question stays open under its number
  (QUESTION-070), so that the person can still answer it.

## Icons

None of their own: the arrows of drop-down boxes and the check mark are those of the existing controls.

## Measurements

Sizes are image pixels at 100% display scaling (inferred, as MAINWIN). Sizes of the dialogs are a guide for the layout;
the drawing is Rustide's.

| Item | Value | How measured |
|---|---|---|
| Configuration box | x 275–339 (65 × 22 px) | pixel row and column; matches MAINWIN |
| Platform box | x 346–455 (110 × 22 px) | pixel row and column; matches MAINWIN |
| Box arrow | 6 × 3 px, its right end 4 px from the box's right border | pixel row |
| List | 149 px wide; 59 px tall with three rows, 78 px with four, including the 1 px border; row pitch 19 px | pixel row and column |
| List text | 8 px from the list's left border | glyph extents |
| List shadow | 4 px right and bottom | pixel row and column |
| Tooltips | 140 × 25 px and 112 × 25 px | pixel row and column |
| Configuration Manager | 700 × 441 px with a 30 px title bar | pixel row and column |
| Its drop-down boxes | 334 and 333 × 23 px, 12 px from the dialog's edges, 9 px between them | pixel row and column |
| Grid | 676 × 281 px; heading row 24 px with the line under it, row pitch 25 px | pixel row and column |
| Grid columns | Project 197, Configuration 132, Platform 131, Build 98, Deploy 99 px, then a 17 px scroll bar | pixel row |
| Check box | 13 × 13 px, centered in its column | pixel row and column |
| Close button | 86 × 24 px, 13 px from the right edge, 15 px from the bottom | pixel row and column |
| New Solution Configuration | 422 × 225 px; boxes 396 × 23 px, 13 px from the edges; buttons 86 × 24 px, 9 px apart | pixel row and column |
| New Solution Platform | 335 × 221 px; boxes 308 × 23 px, 13 px from the edges | pixel row and column |
| Edit Solution Configurations | 415 × 345 px; list 278 × 203 px with 19 px rows; buttons 103 × 24 px, 12 px between Remove and Rename | pixel row and column |

## Edge cases

- **Two projects with the same name** in different folders: the grid shows the folder in parentheses after the name
  (decision).
- **A project that failed to load**: its row shows the mapping from the solution file, with its boxes disabled
  (decision).
- **A solution file that cannot be written**, for example read-only: changes stay unsaved, as FILECMD-035 says.
- **Hundreds of names**: the lists never grow past the screen; they scroll (inferred).

## Out of scope

- What a configuration contains, such as symbols and optimization: project property pages.
- Deploying.
- Showing configurations in the Solution Explorer.

## Open questions

The operator confirmed all defaults of the questions below on 2026-12-18. What asks for a capture or a try in the
product is still open.

1. *Answered (observed, 2026-12-18):* BUILDCONFIG-005.
2. *Answered (observed, 2026-12-18):* BUILDCONFIG-042 and BUILDCONFIG-043.
3. *Answered (observed, 2026-12-18):* the product asks too, with the name in the question and Yes and No, Yes being the
   default. Rustide asks with Cancel as the default (BUILDCONFIG-046).
4. *Answered (decision, 2026-12-26):* BUILDCONFIG-024 to BUILDCONFIG-026.
