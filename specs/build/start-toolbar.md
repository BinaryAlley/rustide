# Start controls on the toolbar

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the product (not kept in the repository): the toolbar's start controls at rest,
each with the pointer over it and its tooltip, and the lists of the startup item, Start and the linked browsers button
open; https://learn.microsoft.com/en-us/visualstudio/ide/how-to-set-multiple-startup-projects (page dated 2026-10-20,
with a published screenshot of the startup item's list); https://learn.microsoft.com/en-us/visualstudio/debugger/hot-reload
(2026-10-08); https://learn.microsoft.com/en-us/aspnet/core/client-side/using-browserlink (2026-12-02);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (2026-10-15)

## Summary

Right after the configuration and platform boxes, the main toolbar holds the controls that start the program: which
project or profile to start, **Start** with the debugger, **Start Without Debugging**, applying code changes to the
running program, and refreshing linked browsers. Starting belongs to the debugger and is not part of the build system;
this spec fixes how the controls look, what their lists hold and what each one is for, so that they can stand in their
places, marked as not implemented, until that work is done. Choosing what starts and starting it without the debugger
is stage R1; everything that needs the debugger is stage R2. Stages, the meaning of the sources and the rules for all
build specs are in [shared-behavior.md](shared-behavior.md).

Positions are main window coordinates as in MAINWIN-003, recovered from the configuration box, whose place is known.

## Requirements

### The controls

- **STARTBAR-001** (stage 2) — After the platform box come, left to right (capture):

  | Control | Look | Tooltip | Command | Works in |
  |---|---|---|---|---|
  | Startup item | split button with a gear glyph and the name of the chosen item | Startup Item | `debug.select-startup-item` | R1 |
  | Start | split button with a filled green triangle and the label "Start" | Start | `debug.start` | R2 |
  | Start Without Debugging | ordinary button with an outlined green triangle | Start Without Debugging (Ctrl+F5) | `debug.start-without-debugging` | R1 |
  | Hot Reload | split button with a flame glyph | Hot Reload (Alt+F10) | `debug.hot-reload` | R2 |
  | Linked browsers | split button with a blue circular arrow | two lines, STARTBAR-005 | `debug.refresh-linked-browsers` | R2 |

  A separator follows (capture). They appear together with the configuration boxes in stage 2.
- **STARTBAR-002** (stage 2) — **Not implemented yet**: each of the five is drawn as NOTDONE-003 and NOTDONE-004 say
  until its stage in the table, with the red wash over the glyphs and red labels and arrows. The lists of Start and the
  linked browsers button open and show their rows in the red (NOTDONE-001). Until stage R1 the startup item reads
  "Startup Item" and opens no list, since what can be started is not known yet; Hot Reload opens none, since its list
  was not captured (decision). Hot Reload is disabled, the others are enabled (decision). Running a command that is not
  implemented reports that (AGENTS.md rule 30).
- **STARTBAR-003** (stage 2) — **A split button with a label** looks and behaves as MAINWIN-040 and MAINWIN-041 say:
  hover fill and a 1 px border around both parts, a divider before the arrow's part, and, with its list open, the menu's
  fill without the divider (capture for the startup item, Start and the linked browsers). The label is in the toolbar's
  text color (THEMEDARK-043) and is part of the glyph's part.
- **STARTBAR-004** (stage 2) — **Tooltips** are in the table; the label of Start has no shortcut in the capture,
  although F5 starts it (public documentation). Rustide shows "Start (F5)", as its other toolbar tooltips do (decision).
- **STARTBAR-005** (stage 2) — **Tooltip of two lines** (capture): the linked browsers button shows its name and state
  on the first line, for example "Linked Browsers - Disabled", and on the second line, in our own words, what to do:
  turn the feature on, then open or refresh the project in a browser. The box is 40 px tall, otherwise as MAINWIN-042.
- **STARTBAR-006** (stage R1; Start and Hot Reload stage R2) — **When they are enabled**: startup item, Start and Start
  Without Debugging with a solution open and no program running (inferred), and while no build runs (BUILD-031). Start
  and Start Without Debugging also need a startup item (edge cases). Hot Reload only while a program runs (capture:
  disabled at rest, glyph and arrow in dark gray; public documentation: it applies changes to the running program). A
  program that was started without the debugger does not count as running here: Rustide does not follow it as a session,
  and the controls stay as they are at rest (decision).
- **STARTBAR-007** (stage R1) — **No glyph is empty** (operator, 2026-12-23): Start Without Debugging shows its glyph,
  the outlined triangle of the section Icons, wherever the command is shown with one: on its toolbar button and on its
  row of the Debug menu (DEBUGRUN-013), as Start shows the filled triangle. An icon whose drawing holds nothing leaves
  an empty place there, and nothing in the window says so. Therefore the export of the icons
  (`build/export-icons.ps1`) refuses such a drawing: when an exported image of any size has no visible pixel, the
  export stops with an error that names every such icon, and the icons exported before stay in their place.

### Startup item

- **STARTBAR-010** (stage R1) — The button shows what Start starts: a project, or a **launch profile**, which starts
  several projects together (public documentation). Which of the two it is, is the **startup choice** (REFS-041,
  REFS-058): the item is one project, the **startup project**, or the chosen launch profile.
- **STARTBAR-011** (stage R1) — **Its list** (capture) is a menu (CTXMENU-001 to CTXMENU-008): first the launch profiles,
  the chosen one with a check mark in the icon column, then a separator, then the projects that can be started, in
  alphabetical order. Libraries are not in it; programs, web projects and test projects are (capture; that the kind of
  project decides is inferred). The published screenshot shows a project's folder in parentheses after its name when the
  name alone is not clear (public documentation; the reason is inferred). Without profiles the list starts with the
  projects, and the check mark is at the chosen one (inferred). While a profile is chosen, no project has the check mark
  (decision). A profile that cannot be told from another one (REFS-063) is not in the list (decision).
- **STARTBAR-012** (stage R1) — **Long lists**: the captured list has 42 rows and is 935 px tall. When it does not fit
  the screen, it scrolls as a long menu does (NAVHIST-035), and only its visible rows are drawn (decision).
- **STARTBAR-013** (stage R1) — Clicking the main part of the button opens the list too, since choosing is all it does
  (inferred). The choice is remembered for the solution, stored as BUILDCONFIG-022 says (inferred). Choosing a project
  is the same as Set as Startup Project in its context menu (inferred): that command,
  `solution-explorer.set-as-startup-project`, takes the project of the row it is run on, or of the given `node`, and
  runs `debug.select-startup-item` with it. It is disabled while nothing is installed that keeps a startup item, since
  the two belong to different features (decision; AGENTS.md rule 60).
- **STARTBAR-014** (stage R1) — **Which projects can be started** (decision, from STARTBAR-011): a project that builds
  a program (STARTBAR-015), a web project and a test project. **The item at first**: the startup project remembered for
  the solution, if the solution still has it; otherwise the first project that can be started, in the order of the
  solution file (decision). Set as Startup Project chooses any project of the solution, also one that cannot be
  started: the button then shows its name, and starting it says why it cannot be started (decision).
- **STARTBAR-015** (stage R1) — **What the language host reports.** With each evaluated project the host reports its
  `startTarget`: how the project's program is started once it is built, in the active configuration and platform
  (BUILDCONFIG-021). It has the `command`, which is the program itself or the .NET host that runs it; the `arguments`
  in order, each a single argument; the `workingDirectory`; and `isConsoleProgram`, which says whether the program
  wants a console window and is not one with windows of its own. It is `null` for a project that builds no program,
  such as a library. The host takes them from what MSBuild evaluates for the project: its output type, and the run
  command, run arguments and run working directory of the .NET SDK (public documentation and the SDK's source:
  the properties `OutputType`, `RunCommand`, `RunArguments` and `RunWorkingDirectory`). A project that names no
  working directory starts in the folder of the built program, and a web project in its own folder, from where it finds
  its files; a project without a run command starts the file it builds, through the .NET host when that is a library
  file (decision). This is version 14 of the language host protocol. **The pair that counts** is the project's own, not
  the names of the solution: the solution's "Any CPU" is `AnyCPU` here, so the program is looked for where the build puts
  it (BUILDCONFIG-021, which also says what is still missing).

### Start

- **STARTBAR-020** (stage R2; Start Without Debugging stage R1) — Start builds what is out of date and then starts the
  startup item with the debugger; F5 does the same. Start Without Debugging, Ctrl+F5, does it without the debugger
  (public documentation).
- **STARTBAR-022** (stage R1) — **Start Without Debugging, step by step** (decision, except where marked):
  1. Without a startup item, or with one that cannot be started (STARTBAR-014), nothing is built and nothing starts;
     the command fails and says why.
  2. The solution is built as Build Solution builds it (BUILD-010), in the active configuration and platform: changed
     files are saved first, and the Output window and the status bar show the build. It is the whole solution, because
     single projects cannot be built yet (open question 4). MSBuild builds only what is out of date.
  3. When the build has succeeded, the startup project's program is started (STARTBAR-023) with the start target that
     is known then (STARTBAR-015). When the build fails, is cancelled or does not start, the program is not started
     (DEBUGRUN-020), and the status bar says so.
  4. The command returns as soon as the build has started, with the number of the start, which grows with each start
     (as BUILDBASE-051 for builds). The state `debug.starts` tells how it went on (STARTBAR-043).
  5. While the build of a start runs, the start controls are disabled like the configuration boxes (BUILD-031), so
     there is one start at a time. Closing the solution drops a start that still waits for its build.
- **STARTBAR-023** (stage R1) — **Where the program runs** (decision; DEBUGRUN-005 is the model). The program runs
  outside Rustide as a process of its own, in the working directory of its start target. It is not ended when Rustide
  exits or the solution is closed. A console program gets a console window of its own. When the program has ended, the
  window stays open, says with which exit code it ended, and closes on Enter. For that the program runs under Rustide's
  console host, `rustide-cli console`, which stands beside the Rustide executable; without it a console program is not
  started, and the start says that the console host is missing (STARTBAR-043). A program with windows of its own gets
  no console. Rustide runs the console host as `rustide-cli console --window -- <program> <arguments>`: with
  `--window` it reads and writes the console of its own window and gives that console to the program, whatever its
  standard streams are. Neither the console host nor a program with windows gets the standard streams of Rustide,
  which may be those over which an agent talks to it. Without `--window` the console host works with its standard
  streams, for use from a terminal. It ends with the exit code of the program where that is between 0 and 254, with
  255 for every other one, and with 2 when the program could not be run. The option that closes the console when
  debugging stops (OPTDEBUG-001) belongs to sessions with the debugger and is not followed here (open question 6).
  **Windows only so far**: Linux and macOS have no one way to open a console window, so there a console program is
  not started, and the start says so (open question 5).
- **STARTBAR-021** (stage 2) — **Start's list** (capture) is a menu with these rows:

  | Row | Label | Icon | In Rustide |
  |---|---|---|---|
  | 1 | Start | filled green triangle | yes |
  | — | separator | | |
  | 2 | Web Browser (the browser's name) ▸ | none | yes; the name is that of the chosen browser |
  | 3 | Script Debugging (Disabled) ▸ | none | yes; the word says whether it is on |
  | 4 | a tunnel service's row with its state ▸ | none | no: it needs an outside service (BUILDBASE-040) |
  | 5 | Configure Startup Projects... | gear | yes, the command of the solution's context menu (SECTX-010) |

  The rows were captured with web projects in the solution; rows 2 and 3 are shown only when the solution has a web
  project (inferred). Until stage R row 2 reads "Web Browser ▸" and row 3 "Script Debugging ▸", in the red (decision).

### Hot Reload and linked browsers

- **STARTBAR-030** (stage R2) — **Hot Reload** (Alt+F10) applies the code changes made since the program started to the
  running program, without restarting it (public documentation). Its list
  (observed): Hot Reload (flame), Restart Application (blue round arrow), separator, Hot Reload on File Save (a switch,
  OPTDEBUG-002), Settings (gear).
- **STARTBAR-031** (stage 2) — **The linked browsers button's list** (capture) is a menu with these rows. The feature
  connects the running web project with the browsers that show it, to refresh them all at once (public documentation).
  "Linked Browsers" is our name for it (AGENTS.md rule 19):

  | Row | Label | Shortcut | Icon | Captured state |
  |---|---|---|---|---|
  | 1 | Refresh Linked Browsers | Ctrl+Alt+Enter | blue circular arrow, as on the button | disabled |
  | — | separator | | | |
  | 2 | Linked Browsers Dashboard | | a blue globe with a light gray chain in front | enabled |
  | 3 | Enable Linked Browsers | | none | enabled |
  | 4 | Enable CSS Hot Reload | | check mark | disabled, checked |

- **STARTBAR-032** (stage R2) — Rows 1 and 4 are enabled while the feature is on (inferred from the capture, where it is
  off). Row 3 switches it (public documentation); whether it then changes its label or gets a check mark was not seen.

### Automation

- **STARTBAR-040** (stage 2) — The toolbar's state lists the five controls with label, command, tooltip, whether each is
  enabled and `isImplemented`, and the rows of an open list (FILECMD-041, NOTDONE-006). Opening and closing each list
  has commands, as for New Project's list (FILECMD-040). The startup items are a long state (LONGSTATE-001),
  `debug.startup-items`, from stage R1 (STARTBAR-044). The lists' other rows run `debug.select-web-browser`,
  `debug.toggle-script-debugging`, `debug.open-linked-browsers-dashboard`, `debug.toggle-linked-browsers` and
  `debug.toggle-css-hot-reload`.
- **STARTBAR-041** (stage 2) — **Permissions for agents**: Start, Start Without Debugging, Hot Reload, refreshing linked
  browsers and opening their dashboard need Run Programs. Opening the lists, choosing the startup item or the browser
  and switching the options are harmless, since they start nothing (ADR 0006, BUILDBASE-055). The permission is named
  from the moment the command is registered, before it is implemented. Choosing a launch profile and everything that
  changes one need Run Programs (REFS-065); choosing a single project stays harmless.
- **STARTBAR-042** (stage 2) — **What the toolbar state and commands say** (NOTDONE-006): the toolbar state lists each
  control's `label` (the command's label), its `command`, `tooltip`, `isEnabled` and `isImplemented`; the Start and
  linked browsers buttons also give their `dropDown` command, `isOpen` and `rows`. `debug.start-list`,
  `debug.close-start-list`, `debug.linked-browsers-list` and `debug.close-linked-browsers-list` open and close the two
  lists, and `linked_browsers_command` carries the shortcut Ctrl+Alt+Enter, which the Refresh Linked Browsers row shows.
  The two-line tooltip of the linked browsers button is 40 px tall, made of two 20 px lines (STARTBAR-005).
- **STARTBAR-043** (stage R1) — **State `debug.starts`** (decision): `isStarting`, whether a start still waits for its
  build or for its program to start; and `starts`, the last 20 starts, the newest first. Each has its `number`, the
  `project` (the path of the project file) and its `name`, `withDebugger` (false in stage R1), the `buildNumber` of its
  build, and its `state`: `building`, `starting`, `running`, `ended` or `notStarted`. A start by Restart begins as `saving`,
  while the debugged program still runs and the files are saved, and has no build, so `buildNumber` is null, until that is
  done (DEBUGRUN-124). A start that is `notStarted` has
  the `reason` as a sentence; one that is `running` or `ended` has the `processId` of what was started; one that is
  `ended` has the `exitCode` when it is known. No start is `running` before its program has really been started
  (AGENTS.md rule 30). The state is read whole, since it never has more than 20 starts; without a solution, and before
  anything was started, it is `isStarting: false` with no starts. For a console program that runs under the console
  host, the process and the exit code are the console host's, which ends when its window is closed
  (STARTBAR-023). A launch profile has one start for each project that it starts, all with the same `buildNumber` and with
  the `profile`, its name; the field is missing for a start of the startup project alone. Such a start is `starting` also
  while it waits for the one before it (REFS-064). Those that still wait are never left out of the list.
- **STARTBAR-044** (stage R1) — **The startup item for agents** (decision). `debug.select-startup-item` with a `project`,
  the path of a project file of the solution, chooses that project; without one it opens the list, or closes it when
  it is open, as a click on the button does. `debug.close-startup-item-list` closes the list without a choice. A
  project is not chosen while a build runs, or when the solution has no project file at that path; the list does not
  open when no project can be started; each time the command fails and says why. The
  long state `debug.startup-items` has `startupProject` (the path of the chosen project, or null), `isListOpen`,
  `itemCount`, `firstItem` and `items`: the projects that can be started in the order of the list, those from
  `firstItem` on, each with its `project`, `name`, `label` (the name, with the folder in parentheses where STARTBAR-011
  says so) and `isChosen`. The button's `text` in the toolbar's state is what the button shows: the name of the startup
  project, "No Startup Item" when no project can be started, and nothing without a solution (edge cases). While a launch
  profile is chosen, the text is its name and `startupProject` is null; the profiles themselves, and which one is chosen,
  are in the state `debug.launch-profiles` (REFS-060). The list opens too when no project can be started but there is a
  profile. Choosing a project this way makes the startup choice "Single startup project" (REFS-058).

## Icons

Rustide draws its own (AGENTS.md rule 16). Colors: THEMEDARK-202 and THEMEDARK-203. All are 16 px.

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Startup item | A light gray gear outline with eight teeth and a round hole. | The gear of the context menus (SECTX, "gear"). |
| Start | A filled green triangle pointing right. | Our own triangle, for example with slightly rounded corners. |
| Start Without Debugging | The same as an outline, with a faint green inside. | Our own outline triangle. |
| Hot Reload | A flame with a smaller drop in front; seen only disabled, in dark gray. | Our own flame, in its own proportions. Its enabled colors are not known (open question 1). |
| Linked browsers, refresh | A blue, nearly closed ring with an arrow head at its upper left. | Our own ring and arrow head. |
| Dashboard | A blue globe with a light gray chain link at its lower right. | Our own globe and link. |

## Measurements

Sizes are image pixels at 100% display scaling (inferred, as MAINWIN).

| Item | Value | How measured |
|---|---|---|
| Startup item button | x 459–558 (100 × 24 px) with a label of 61 px; starts 3 px after the platform box | pixel row and column, pointer over it |
| Its parts | glyph 14 × 14 px, 5 px from the button's left edge; label 5 px after it; divider 11 px before the right edge | pixel row |
| Start button | x 559–621 (63 × 24 px); triangle 10 × 13 px, 7 px from the left edge; divider 11 px before the right edge | pixel row and column, pointer over it |
| Start Without Debugging | 22 × 24 px | pixel row, pointer over it |
| Start Without Debugging glyph | x 628–637 (10 × 13 px) | pixel extents |
| Linked browsers button | x 679–713 (35 × 24 px), divider as MAINWIN-040 | pixel row, pointer over it |
| Separator after the group | x 717 | pixel row |
| Startup item list | 377 × 935 px for 42 rows and one separator; rows 22 px, text 35 px from the left border | pixel row and column |
| Start's list | 254 × 121 px, five rows, one separator | pixel row and column |
| Linked browsers list | 298 × 99 px, four rows, one separator | pixel row and column |
| Two-line tooltip | 426 × 40 px, 4 px below the button row | pixel row and column |

Each list's left border is 1 px right of its button's left edge, and its top border is on the button's bottom row
(MAINWIN-041).

## Edge cases

- **A project or profile name that is very long**: the label is cut off with "..." at 200 px (decision).
- **No project that can be started**: the startup item reads "No Startup Item", and Start and Start Without Debugging
  are disabled (decision).
- **The remembered startup project is no longer in the solution**: the item at first is chosen as for a solution
  without a remembered one (STARTBAR-014).
- **The projects are still being evaluated**: what can be started is not known yet, so the list holds only the projects
  known so far, and the button shows the remembered project's name, or "No Startup Item" (decision).
- **The program cannot be started**, for example because it was deleted after the build: the start is `notStarted` with
  the operating system's reason, and the status bar says so (decision). When the program's file is not there, Rustide finds
  that out itself, with the debugger or without, before a console window opens, and says so with its path (DEBUGRUN-150).- **No solution open**: all controls are disabled, and the startup item has no label (inferred).

## Out of scope

- Everything that happens after a program has started with the debugger: stage R2,
  [../debugger/running-and-stepping.md](../debugger/running-and-stepping.md).
- The launch settings of a project (environment variables, arguments and the working folder of a start):
  [../debugger/running-and-stepping.md](../debugger/running-and-stepping.md), DEBUGRUN-180 to DEBUGRUN-186. Opening a
  browser for a web project has no spec yet (open question 7).
- The dialog behind Configure Startup Projects..., which is specified in
  [../solution-explorer/references.md](../solution-explorer/references.md), as launch profiles are.
- The two buttons after the separator, which are not about starting: a folder with a magnifier, and a window with a
  house. They belong to finding and to web projects.

## Open questions

The operator confirmed the defaults of questions 1 to 3 on 2026-12-18. What asks for a capture or a try in the product
is still open. Questions 4 to 7 came up with stage R1 and are not answered yet; their defaults are what the
requirements say until they are.

1. Please capture the Hot Reload button's list, and the toolbar while a program runs (STARTBAR-006, STARTBAR-030).
   *Answered (observed, 2026-12-19, program paused):* the list is in STARTBAR-030, the toolbar in DEBUGRUN-010 to
   DEBUGRUN-012. While the program runs and is not paused it was not captured.
2. Should the row for the tunnel service be shown in red instead of left out? Default: left out (STARTBAR-021).
3. Are the names "Linked Browsers" and "Hot Reload" right for Rustide? Default: both, the second because it is used by
   many tools as a general name.
4. Start Without Debugging builds the whole solution (STARTBAR-022). The option "Only build startup projects and
   dependencies on Run" (OPTPROJ-004) is on in the product, which Rustide can follow only once single projects can be
   built. Is the whole solution right until then? Default: yes.
5. How should a console program get its console window on Linux and macOS (STARTBAR-023)? Default: not started there
   until this is decided; candidates are the terminal named by the user's environment, or the Output window.
6. Should "Automatically close the console when debugging stops" (OPTDEBUG-001) also close the console of a program
   started without the debugger? Default: no, that window always stays open until Enter (STARTBAR-023).
7. Should a start follow the project's launch settings file, and open a browser for a web project? Default: not yet;
   the program starts with Rustide's environment and the arguments of its start target (STARTBAR-015).
   *Answered in part (2026-12-29):* a start follows the file as DEBUGRUN-180 to DEBUGRUN-186 say. Browsers and addresses
   are still open.
