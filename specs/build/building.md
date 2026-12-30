# Building

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured; tried in the product by a
second session on 2026-12-18 on a solution of our own (marked **observed**)
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the toolbar and, earlier, of the Solution Explorer context menus (not kept in the
repository);
https://learn.microsoft.com/en-us/visualstudio/ide/building-and-cleaning-projects-and-solutions-in-visual-studio
(page dated 2026-10-20: the commands, cancelling, Batch Build, with a published screenshot);
https://learn.microsoft.com/en-us/visualstudio/ide/walkthrough-building-an-application (2026-10-20) and
https://learn.microsoft.com/en-us/visualstudio/ide/find-and-fix-code-errors (2026-10-08): published screenshots of the
Build menu and of build output in the Dark theme;
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-create-and-remove-project-dependencies (2026-10-20);
https://learn.microsoft.com/en-us/visualstudio/ide/configure-build-run-options (2026-10-20);
https://learn.microsoft.com/en-us/visualstudio/ide/projects-and-solutions-options-dialog-box (2026-10-13);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (2026-10-15);
https://learn.microsoft.com/en-us/archive/blogs/zainnab/save-changes-before-building (2010, an older version: files are
saved before a build by default);
https://learn.microsoft.com/en-us/visualstudio/msbuild/msbuild-targets (2026-10-20);
https://github.com/dotnet/project-system/blob/main/docs/up-to-date-check.md (documentation of an MIT-licensed project)

## Summary

Building turns the solution's source code into programs and libraries. A user builds to check that the code compiles and
to get something to run. **Build** does only what is needed since the last time, **Rebuild** does everything again, and
**Clean** deletes what earlier builds produced. This spec covers the commands, what they build and in which order, how a
build runs and is stopped, and how its result is reported. Stages, the meaning of the sources and the rules for all
build specs are in [shared-behavior.md](shared-behavior.md).

## Requirements

### Build menu

- **BUILD-001** (stage 1) — The menu strip's Build menu (MENUBAR-001) contains, in this order (public documentation:
  published screenshots with a project open; notation as MENUBAR-020). "Stage" is the stage in which the row starts to
  work:

  | Row | Label | Shortcut | Icon | Command | Stage |
  |---|---|---|---|---|---|
  | 1 | Build Solution | F6 | build | `build.build-solution` | 1 |
  | 2 | Rebuild Solution | | none | `build.rebuild-solution` | 2 |
  | 3 | Clean Solution | | none | `build.clean-solution` | 2 |
  | 4 | Run Code Analysis on Solution | Alt+F11 | none | `build.run-code-analysis` | 5 |
  | — | | | | | |
  | 5 | Build Shop.Core | Shift+F6 | build | `build.build-project` | 2 |
  | 6 | Rebuild Shop.Core | | none | `build.rebuild-project` | 2 |
  | 7 | Clean Shop.Core | | none | `build.clean-project` | 2 |
  | 8 | Pack Shop.Core | | none | `build.pack` | 2 |
  | 9 | Publish Selection | | globe with an arrow | `build.publish` | 5 |
  | — | | | | | |
  | 10 | Batch Build... | | none | `build.batch-build` | 4 |
  | 11 | Configuration Manager... | | none | `build.configuration-manager` | 4 |
  | — | | | | | |
  | 12 | Cancel | Ctrl+Break | the build blocks with a small red cross | `build.cancel` | 1 |

  Row 12 and the separator before it are there only while a build runs (public documentation); rows, order and place
  are confirmed (observed).
- **BUILD-002** (stage 1) — **Shortcuts.** Build Solution runs with F6 (capture: the solution's context menu, SECTX-006)
  and with Ctrl+Shift+B (public documentation). Both work, and menus show F6, the captured one (decision). Shift+F6
  builds the project (observed on the menu); Ctrl+B, which the documentation names, is the first key of a chord in the
  operator's product and builds nothing (observed). Ctrl+Break cancels (public documentation). All work wherever the
  keyboard focus is in the main window (public documentation: global shortcuts).
- **BUILD-003** (stage 2) — **Which project rows 5 to 8 name**: the project of the item selected in Solution Explorer
  while that window has the focus, otherwise the project of the active document (observed). With several projects
  selected the rows read "Build Selection", "Rebuild Selection" and so on, and there is no Pack row (observed). With
  none, for example with the solution selected, they read the same, again without Pack, and are disabled (observed).
  A file that belongs to several projects stands for the first of them in Solution Explorer's order (decision). While
  another tool window than Solution Explorer has the focus, the active document decides as well; without a document of a
  project, the project that was used last in Solution Explorer does (decision, 2026-12-30). "Publish Selection" does not
  follow the project before it works (decision, 2026-12-30).
- **BUILD-004** (stage 1) — **When rows are enabled**: the solution rows while a solution is open and no build runs, the
  project rows while they name a project and no build runs, Cancel while a build runs and is not being cancelled yet
  (observed, apart from the time while it is being cancelled). During a build rows 10 and 11 are disabled too
  (observed). Opening the menu does not count as moving the focus, as in MENUBAR-030. Rows 10 and 11 need an open
  solution. A red row that has no rule yet is enabled while a solution is open and no build runs, so that choosing it
  says that it is not available yet (decision, 2026-12-19).

### Context menus

- **BUILD-005** (stage 1) — The build rows of the Solution Explorer context menus (SECTX-010 to SECTX-014) run the same
  commands as the Build menu: Build Solution, Rebuild Solution, Clean Solution, Batch Build... and Configuration
  Manager... on the solution; Build, Rebuild, Clean, Pack and Publish... on a project (capture for the rows). There is
  one command for each action, whichever menu runs it; the context menu passes the node it was opened on (AGENTS.md
  rules 57 and 58), through the commands of SECTX-045. The rows start to work in the stages of BUILD-001.
- **BUILD-006** (stage 2) — Build and Rebuild on a solution folder build every project in it, at any depth, with what
  those need. Without a project in it they are disabled (capture for disabled, SECTX-011; the rest inferred).
- **BUILD-007** (stage 4) — Project Dependencies... and Project Build Order... on the solution, and the rows of the same
  names in a project's Build Dependencies submenu, open the dialog of BUILD-060, with the tab the row names (capture for
  the solution's rows, public documentation for the submenu's).

### What is built

- **BUILD-010** (stage 1) — **Build Solution** builds the projects that take part in the active solution configuration,
  each in the configuration and platform mapped to it (public documentation). In stage 1 the active one is always the
  default of BUILDCONFIG-020.
- **BUILD-011** (stage 1) — Building compiles only what changed since the last build (public documentation). A project
  for which nothing had to be done counts as up to date, not as succeeded (public documentation: the published summary
  counts them separately).
- **BUILD-012** (stage 1; operator, 2026-12-19, before that stage 2) — **Projects up to date are not started at all.**
  Rustide finds out first which projects have nothing to do, by comparing their files with what it recorded after their
  last good build. When in doubt the project is built, and MSBuild decides again what there is to do (public
  documentation). [up-to-date.md](up-to-date.md) has the details.
- **BUILD-013** (stage 2) — **Rebuild** deletes what earlier builds produced for the project and builds it from scratch;
  for the solution, for all its projects (public documentation). It is Clean followed by Build: "clean" the solution
  "and then build all project files and components"
  (https://learn.microsoft.com/en-us/visualstudio/ide/building-and-cleaning-projects-and-solutions-in-visual-studio).
  Whether the product cleans all projects first or each one right before building it is not documented. Rustide cleans
  all that take part first and then builds them, so that a project cannot delete what another one has just written to
  the same folder (decision, 2026-12-19). Whether the restore is needed is decided as for Build; the documentation says
  nothing about it (decision, 2026-12-19). It comes before the cleaning, since cleaning reads what packages bring. What
  the cleaning says belongs to no project yet, like the lines of the restore; a project counts as started when it is
  built. A project that cannot be cleaned has failed, and those that need it are skipped (decisions, 2026-12-30).
- **BUILD-014** (stage 2) — **Clean** deletes the intermediate and final output files that builds produced, and builds
  nothing (public documentation). It leaves other files in those folders alone (inferred). It restores no packages,
  the order of the projects does not matter, and one that cannot be cleaned keeps no other one from it. A cleaned
  project counts as succeeded, also when there was nothing to delete (decisions, 2026-12-30).
- **BUILD-015** (stage 2) — **One project.** Build and Rebuild of a project first build the projects it needs, where
  they are out of date; Rebuild starts only the chosen project from scratch, and Clean touches only the chosen project
  (inferred). Projects that need the chosen one are not built (inferred). A project that takes no part in the active
  configuration is still built when the user asks for it by itself (inferred). Packages are restored for the projects
  of the build only. The projects that the command does not cover count nowhere, not even as skipped, and their entries
  in the Error List stay (decisions, 2026-12-30). A path that names no project of the solution, or a shared project, which
  is never built by itself, is refused with the reason (decision, 2026-12-30).
- **BUILD-016** (stage 1) — **Order.** A project starts only after the projects it depends on, through references or
  through dependencies written in the solution file, have ended (public documentation). Independent projects build at
  the same time, at most as many as the setting `build.maximum-parallel-projects` says: a whole number from 1 to 32, by
  default the number of the computer's processors, at most 32 (public documentation; OPTPROJ-004). A change counts from
  the next build on. A value outside these limits is not used, and the default holds (decision, 2026-12-19).
- **BUILD-017** (stage 1) — **After a failure** the build goes on with every project that does not need the failed one
  (public documentation: stopping at the first failure is an option that is off by default). A project that needs a
  failed one is not built and counts as skipped, and the output names the project that failed (decision, open
  question 4; the product builds it all the same, and it fails with an error about the missing file). A setting stops
  the build instead (OUTCOLOR-040).
- **BUILD-018** (stage 1) — Projects that take no part in the configuration count as skipped (inferred). A project whose
  kind Rustide cannot build, or that cannot be read, counts as failed, with the reason as an error entry, never as
  succeeded (AGENTS.md rule 30; decision).

- **BUILD-019** (stage 2) — **Pack** builds a project with those it needs, as Build does, and then makes its NuGet package
  with MSBuild's target `Pack` (public documentation: https://learn.microsoft.com/en-us/nuget/reference/msbuild-targets).
  Where the package goes and what is in it is for the project's properties to say; the output names the file. The project
  counts as succeeded, also when nothing had to be compiled. When its property `IsPackable` is `false` no package is
  made, and a warning of the project says so (AGENTS.md rule 30). A project without the target, such as one of the older
  format, fails with MSBuild's own message (decisions, 2026-12-30).

### Before it starts

- **BUILD-020** (stage 1) — **Changed files are saved first**, without a question: all documents with unsaved changes,
  and the solution and project files (public documentation: the default). It works like Save All (FILECMD-030), except
  that a document that was never saved is left alone and asks for no name, since no project contains it (decision).
- **BUILD-021** (stage 1) — When a file cannot be saved, the build does not start. The status bar names the file and the
  reason (FILECMD-035), and nothing that is shown of the last build is removed (decision). The number the command has
  returned is not lost: `build.status` shows it as not started, with the reason. Cancelling while the files are being
  saved ends it as cancelled, and files that are saved by then stay saved (decision, 2026-12-18). This holds for the build
  of a start too: the status bar goes on naming the file, and not only that nothing was started. When another program
  changed one of the files, Rustide asks first (OUTSIDE-040 of [changes-outside.md](../shell/changes-outside.md)), and
  after Cancel the build did not start either (decisions, 2026-12-25).
- **BUILD-024** (stage 1) — **An agent's build and files outside its folders** (decision, 2026-12-23; BUILDBASE-053,
  MCPOPTIONS-059). The save before a build is done for whoever builds. A changed solution or project file outside the
  folders an agent may use is not written for it (BUILDCONFIG-054), so it counts as a file that cannot be saved, and the
  agent's build does not start (BUILD-021): `build.status` shows it as not started, and the reason names the file to a person
  with the sentence of MCPOPTIONS-059. An agent, also the one that builds, reads there what FILECMD-053 says of
  [file-commands.md](../shell/file-commands.md). The other changed files are saved all the same.
- **BUILD-022** (stage 1) — The user can go on editing and saving while a build runs. Whether the build still sees what
  is saved meanwhile depends on how far it is (inferred).
- **BUILD-023** (stage 1) — **Packages are restored first** when they are missing or out of date, as part of the build
  (public documentation: the .NET command line does this, and published output shows it). When nothing can have changed
  for them, the restore is left out (UPTODATE-040). Two settings turn it off (RESTORE-030, RESTORE-031), and a build waits
  for a restore that runs already (RESTORE-020).

### While it runs

- **BUILD-030** (stage 1) — **One build at a time.** While one runs, all commands that start one are disabled; their
  shortcuts do nothing, and nothing is queued (observed for F6). An agent that may
  build (BUILDBASE-054) gets a result that names the running build (AGENTS.md rule 30).
- **BUILD-031** (stage 2) — The configuration boxes, and the dialogs of stage 4, are disabled until the build has ended,
  since they would change what is being built (observed). So are New Project, both start buttons and Hot Reload on the
  toolbar (observed). Everything else keeps working.
- **BUILD-032** (stage 1) — A build started by an agent and one started by a person are the same: both see it, and
  either can cancel it (AGENTS.md rule 61). Starting one needs the permission Run Programs for an agent, cancelling
  needs none (BUILDBASE-055).

### Cancelling

- **BUILD-040** (stage 1) — Build > Cancel and Ctrl+Break stop the running build (public documentation). For keyboards
  without a Break key, the menu row and the status bar's cross (BUILD-054) do the same (decision).
- **BUILD-041** (stage 1) — Nothing new is started, and programs that run are asked to end. The status bar shows
  "Cancelling build..." at once. What has not ended after five seconds is ended by force, with everything it started
  (decision).
- **BUILD-042** (stage 1) — A cancelled build ends as **cancelled**, neither succeeded nor failed (public documentation:
  it is told apart from a failure). Projects that had ended keep their result, the others count as skipped. Output and
  entries that arrived stay (inferred). A build that Rustide stopped because a project failed is not a cancelled one
  (OUTCOLOR-041).
- **BUILD-043** (stage 1) — **Closing the solution or Rustide** during a build cancels it without a question. The window
  closes at once; BUILD-041's limit applies in the background (decision, open question 5). When Rustide exits, its process
  waits for that without a window and then ends what is left; a build never runs on after Rustide (BUILDBASE-026;
  decision, 2026-12-19).

### What the output says

- **BUILD-045** (stage 1) — Rustide adds these lines of its own to the "Build" output (OUTPUT-010). What they say is as
  in the published output, the wording is ours (AGENTS.md rule 15):

  | When | Line, for example |
  |---|---|
  | the build starts | `Building solution Shop (Debug, Any CPU) at 14:03:27` |
  | a project starts | `1> --- Shop.Core: building (Debug, Any CPU)` |
  | a project is skipped | `2> --- Shop.Web: skipped, because Shop.Core failed` |
  | a project is up to date | `3> --- Shop.Tests: up to date` |
  | the build ends | `=== Build finished in 12.4 seconds: 1 succeeded, 1 failed, 1 up to date, 0 skipped ===` |
  | it is cancelled | `=== Build cancelled after 3.1 seconds: 1 succeeded, 0 failed, 0 up to date, 2 skipped ===` |

  For Rebuild and Clean the words are "Rebuilding", "rebuilding", "Rebuild finished", "Cleaning" and so on, for Pack
  "Packing". Building one project says "Building project Shop.Core", building several "Building 3 projects". A project
  that is only built because a chosen one needs it says "building" also in a rebuild or a pack (decisions, 2026-12-30).
  Settings add further lines (OUTCOLOR-041 to OUTCOLOR-044).
- **BUILD-046** (stage 1) — **Project numbers.** Every line that belongs to a project starts with the project's number
  in this build and ">", as in `1>` (public documentation: published output). Numbers are given in the order in which
  the projects start or are found to need nothing (inferred). Lines that belong to no project, such as those of the
  restore, have none (public documentation: published output).
- **BUILD-047** (stage 1) — Lines of MSBuild, compilers and other tools follow unchanged, at the level of detail that
  shows errors, warnings and messages of high importance, such as each project's output file (public documentation: the
  usual level, "Minimal"). Choosing another level is stage 5 (open question 6).

### Windows and status bar

- **BUILD-050** (stage 1) — **When a build starts**, the "Build" output is emptied, and the Output window is shown with
  it (public documentation: an option; that it is on is a decision, shared-behavior.md, open question 1). An auto-hidden
  Output window slides out and stays auto-hidden: neither its pin nor anything else about its place changes (operator,
  2026-12-19). The keyboard focus stays where it is (BUILDBASE-004), so the user can go on typing while it is out. It
  stays out, also after the build has ended, until the user goes on elsewhere with the mouse (DOCK-061) or another window
  takes its place; typing does not slide it in (decision). The build of a test run chooses the output and shows no window
  (TESTEXP-032 of [../test/test-explorer.md](../test/test-explorer.md)).
- **BUILD-051** (stage 1) — **When a build fails**, the Error List is shown (public documentation: on by default, only
  if a project failed). When it succeeds, with warnings too, or is cancelled, no window is shown (public documentation
  for success; inferred for cancelled). An auto-hidden Error List slides out as the Output window does (BUILD-050), in
  place of it if that is out (observed; operator, 2026-12-19). If the Error List is docked and a window that is out
  lies over the edge it is docked at, that one slides in, so that the errors can be seen (decision). The status bar says that the build failed, and clicking
  that text shows the list. After a cancelled build the Output window stays in front (observed).
  When the build of a test run fails, the Error List also takes the focus, unless an agent started the run (TESTEXP-032).
- **BUILD-052** (stage 1) — A window the user has closed is opened again by these two rules, at its last place (public
  documentation for the Error List: it opens; its place is inferred). If its group is auto-hidden, its tab comes back at
  the edge and it slides out. The keyboard focus stays where it is, also in a floating window; only when the window in
  use is covered by the one that is shown, because both are in one group or because only one auto-hidden window can be out at a time, the focus goes on to
  that one (decision, 2026-12-19).
- **BUILD-053** (stage 1) — **Status bar** (MAINWIN-033, MAINWIN-034). While a build runs, the text names it and its
  progress (the texts are decisions):

  | State | Text, for example |
  |---|---|
  | saving, starting | Build started... |
  | running | Building 3 of 12 (0:41): Shop.Web |
  | being cancelled | Cancelling build... |
  | succeeded | Build succeeded |
  | succeeded with warnings | Build succeeded, 4 warnings |
  | nothing to do | Build succeeded, everything is up to date |
  | failed | Build failed, 2 errors |
  | cancelled | Build cancelled |

  **Nothing else in the bar moves when the text changes** (operator, 2026-12-19; MAINWIN-046). The project's name comes
  last, so that the numbers and the time before it stay where they are when the name changes, and a name that is too
  long for the room is what gets cut off (decision, 2026-12-19). All digits are equally wide, so a running time does not
  shift the name either; it may shift by one digit, at ten minutes or at the tenth project. The first number is the
  number of projects that have ended, plus one; the name is that of the project started last. Until the first project
  starts the text stays "Build started...", and the first number is never more than the second. Before a count of one
  stands "1 error" or "1 warning"; a failure without an error in the list reads "Build failed"; warnings are named
  rather than that everything is up to date, skipped projects do not count for either; when no project takes part, it
  reads "Build succeeded, there was nothing to build" (decision, 2026-12-19). The time is the running time, updated once
  a second, from an hour on as 1:02:41. Rebuild, Clean and Pack use their own words, such as "Rebuilding 3 of 12",
  "Cancelling clean..." and "Pack failed, 2 errors". The result stays until another message
  replaces it (observed). The product shows less: "Build started..." for about a second, then "Ready" until the end,
  then "Build succeeded", "Build failed" or "Build canceled"; its whole status bar has a violet fill while a build runs
  (THEMEDARK-300), and a glyph of small blocks moves at the right, before the Git items, without a tooltip (observed). A
  progress bar stands left of that glyph, at the place and with the size of MAINWIN-047, while the text at the left
  reads "Ready" (observed on the operator's capture of a larger solution; in our small sample none was seen).
- **BUILD-054** (stage 1) — In the place for what runs (MAINWIN-047) stand, from left to right: a progress bar, 100 ×
  15 px (observed), filled by the share of projects that have ended and never moving back (decision; what share the
  product shows is not known); from stage 2 on the moving glyph, 15 px after it (observed); and a small cross that runs
  `build.cancel`, with the tooltip "Cancel Build (Ctrl+Break)" (decision). All are there from the moment the build
  counts as running until it has ended, "Cancelling build..." included, at fixed places and with fixed sizes, so that
  nothing shifts while a build runs (operator, 2026-12-19; colors THEMEDARK-219). Clicking the text shows the Output
  window, or after a failed build the Error List (decision). In a narrow window bar and cross stay longer than the items
  of other features, and the cross longest, so that a build can always be cancelled there (MAINWIN-048; decision,
  2026-12-19).
- **BUILD-055** (stage 1) — **Progress on the taskbar button** (MAINWIN-049). A build also shows its progress there, in
  green (operator, 2026-12-19, who sees this in the product; everything in the table is a decision, since details of the
  product's behavior were not observed):

  | While the build | The taskbar button shows |
  |---|---|
  | saves, restores and finds out what to do, so that the amount is not known | nothing for the first second, then the moving band without a share. So a build with nothing to do does not flicker there |
  | builds projects | the same share as the bar of BUILD-054, at the same moment, also within the first second |
  | is being cancelled | the share stays where it is, in the same color. The yellow state is not used: it stands for something that can be continued (documented), and a cancelled build cannot |
  | goes on after a project has failed | the share goes on growing, in the red error state, since the result is known to be a failure (Microsoft's guide: red says that there is a problem) |
  | has succeeded, with warnings or nothing to do too | nothing more, at once (documented: take it away when the work is done) |
  | was cancelled | nothing more, at once |
  | has failed, while a window of Rustide is active | nothing more, at once, as the status bar and the Error List say it |
  | has failed, while the user works in another program | the full button in red, until a window of Rustide becomes active, the next build starts or the solution is closed |

  The button never blinks, which the guide keeps for what needs an answer at once (documented). Once a share was shown,
  the band does not come back in the same build. A build that did not start (BUILD-021) shows nothing. Rebuild, Clean
  and builds started by an agent do the same. The share may follow the bar's by one frame. A Rustide without any window
  has no button, and a failure leaves nothing in its state (decision, 2026-12-19).

### Project dependencies and build order

- **BUILD-060** (stage 4) — **Dialog "Project Dependencies"** with two tabs (public documentation, published
  screenshots; look BUILDBASE-010 and BUILDBASE-011):
  - "Dependencies": a drop-down "Projects:" with all projects, and a list "Depends on:" with a check box for every other
    project. A checked project is built before the chosen one;
  - "Build Order": a list "Projects build in this order:", which can only be read, and below it a line of our own saying
    that the order follows from the other tab.

  "OK" applies the changes to the solution file (BUILDCONFIG-052), "Cancel" drops them.
- **BUILD-061** (stage 4) — A dependency that comes from a project reference is checked and cannot be unchecked here,
  and a project that would close a circle cannot be checked (inferred). The reason is the row's tooltip, in our own
  words. The product draws both kinds of rows dimmed and shows a message box with the reason when one is clicked
  (observed for both). With fewer than two projects both rows of BUILD-007 are disabled (public documentation: more than
  one project is needed; that they are disabled is inferred).

### Batch Build

- **BUILD-065** (stage 4) — **Dialog "Batch Build"** (public documentation, published screenshot; look BUILDBASE-010 and
  BUILDBASE-011): the line "Check the project configurations to build:", a grid with the columns "Project",
  "Configuration", "Platform", "Solution Config" and "Build", and at the right the buttons "Build", "Rebuild", "Clean",
  then "Select All", "Deselect All" and, at the bottom, "Close" (observed). There is one row for each project and each
  of its configurations; a drop-down in "Solution Config", such as "Debug|Any CPU", says which solution configuration it
  is built under, and "Build" holds a check box.
- **BUILD-066** (stage 4) — Build, Rebuild and Clean close the dialog and start one build of all checked rows (public
  documentation: it starts at once, with all output in the Output window; that the dialog closes is observed). They are
  disabled while nothing is checked (observed); once a row is checked, Build is the default button (observed). The
  checks are remembered for the solution (public documentation), where BUILDCONFIG-022 says.

### Automation

- **BUILD-070** (stage 1) — **State `build.status`**, read whole: whether a build runs; for the running or last build
  its number, kind (build, rebuild, clean, pack), scope (`solution`, or a list with the paths of the projects asked
  for), configuration and platform,
  state (running, cancelling, succeeded, failed, cancelled), start time and duration, numbers of projects in total,
  succeeded, failed, up to date and skipped, numbers of errors and warnings, and the project started last. It also holds
  number, kind, state and duration of the last 20 builds (AGENTS.md rule 61). OUTCOLOR-091 adds whether a build was
  stopped after a failure. A build that could not begin (BUILD-021) has the state `notStarted` and a `reason`, and is in
  the list of the last 20 too (decision, 2026-12-19). While changed files are saved first (BUILD-020), and
  while Rustide asks about them (OUTSIDE-041), the state is `waiting`: a build runs, but nothing is built yet, and it can
  be cancelled (decision, 2026-12-25).
- **BUILD-071** (stage 1) — **State `build.projects`**, a long state (LONGSTATE-001): the projects of the running or
  last build in the order of their numbers, each with number, name, path, configuration, platform, result and duration.
- **BUILD-072** (stage 2) — `build.build-project`, `build.rebuild-project`, `build.clean-project` and `build.pack` take
  one or more projects in `projects`; without any they act on what the menu row would name (BUILD-003) (AGENTS.md rule
  22). `projects` holds full paths of project files, or names of projects, separated by semicolons; one with a semicolon
  in it stands in double quotes. A project outside the folders that an agent may use is not found for it (decisions,
  2026-12-30; BUILDBASE-053).
- **BUILD-076** (stage 2) — **What other features hear** of a rebuild, a clean and a pack is what they hear of a build,
  except that a clean names no project as built again: it made nothing new (decision, 2026-12-30; TESTEXP-025).
- **BUILD-074** (stage 1) — **Permissions for agents**: everything in this spec that builds, rebuilds, cleans, packs or
  analyses needs Run Programs, publishing needs Push too, and cancelling, opening the dialogs and reading the states are
  harmless; BUILDBASE-055 lists each command. Every way to start a build counts, the context menus' rows, the buttons of
  Batch Build and the restore of BUILD-023 included. Saving changed files (BUILD-020) is part of the build and does not
  happen when the permission is missing (ADR 0006). When the files are saved, it is asked again whether the agent may
  build (MCPOPTIONS-066). If Run Programs or MCP was switched off meanwhile, no process starts, `build.status` shows the
  build as not started with the text of MCPOPTIONS-043, and the files stay saved (decision, 2026-12-26).
  When an agent answers the question before saving (OUTSIDE-041) for a person who builds or starts, that answer needs what
  the agent's own build needs at that moment, so Open Solutions too once an agent has written what the projects are built
  from (MCPOPTIONS-061). Refused, it saves nothing, and the question stays open. The build is the agent's then: what
  agents have written goes on waiting for a person (decision, 2026-12-26; QUESTION-062). So is what follows the build: the
  start or the restart of the program, and the run of the tests.
- **BUILD-075** (stage 4) — **Commands of the dialogs**: `build.project-dependencies` and `build.project-build-order`
  open the dialog of BUILD-060. `build.set-project-dependency` takes two project paths and whether the first needs the
  second. `build.start-batch-build` takes what to do (build, rebuild or clean) and a list of projects, each with its
  configuration and platform (AGENTS.md rule 22).
- **BUILD-073** (stage 1) — The status bar's state carries the text, the progress and whether the cross is shown
  (AGENTS.md rule 61).

## Icons

Rustide draws its own (AGENTS.md rule 16).

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Build | Small light gray blocks with a blue arrow pointing down onto them, as in the context menus. | The same drawing as the context menus' Build row. |
| Publish | A blue globe with an arrow. | The same drawing as the context menus' Publish row. |
| Build running, status bar | Small white blocks into which an arrow drops, about 16 px, moving (observed). | Our own small blocks that appear one after the other, light gray as the other status glyphs (THEMEDARK-047). |
| Cancel, status bar | The product has none; Rustide's own addition. | The close cross of the title bars, 10 px. |

## Measurements

The Build menu is drawn as the other menus (MENUBAR-008 to MENUBAR-016); the published screenshots are scaled, so no
sizes were taken from them. The status bar's sizes are in main-window.md.

| Item | Value | How measured |
|---|---|---|
| Batch Build | 695 × 401 px; grid 537 × 287 px, heading row 24 px, rows 25 px; columns Project 107, Configuration 107, Platform 80, Solution Config 161, Build 81 px; buttons 122 × 24 px | capture at 100%, pixel extents |
| Project Dependencies | 443 × 418 px; box 394 × 23 px; list 392 × 214 px with 18 px rows | the same |

## Edge cases

- **A solution without projects**: Build Solution is enabled, and the build succeeds at once with zero projects
  (inferred).
- **A circular reference**: the projects in the circle fail with MSBuild's own message; the others are built.
- **A project built for several target frameworks** counts as one project (inferred).
- **A project file changed on disk by another program**: the build uses the file on disk.
- **Ctrl+Break with no build running** does nothing, and no message appears.

## Out of scope

- What Publish and code analysis do (stage 5).
- Building single files, containers and C++ projects.
- Building before running, and whether that builds everything or only the startup project: stage R.
- Writing a detailed build log to a file.

## Open questions

The operator confirmed all defaults of the questions below on 2026-12-18. What asks for a capture or a try in the
product is still open.

1. *Answered (observed, 2026-12-18):* the Build menu at rest and during a build (BUILD-001 to BUILD-004).
2. *Answered (observed, 2026-12-18):* F6 during a build does nothing (BUILD-030).
3. *Answered (observed, 2026-12-18):* the status bar during and after a build (BUILD-053).
4. *Answered (observed, 2026-12-18):* in the product a project that needs a failed one is still tried. It fails with an
   error of its own about the missing file of the other, so the list holds an error that only follows from another one,
   and the summary counts two failed and none skipped. Should Rustide do the same? Default: no, as the operator
   confirmed: not tried, counted as skipped (BUILD-017).
5. Should closing the solution during a build ask first? Default: no, it cancels the build (BUILD-043).
6. Should the level of detail of the output be choosable before there is a settings page? Default: no (BUILD-047).
7. Should Rustide's status bar turn violet while a build runs, as the product's does (THEMEDARK-300)? Default: no, since
   the text and the progress bar of BUILD-053 and BUILD-054 show it.
