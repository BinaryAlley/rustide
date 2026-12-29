# Build: stages and shared behavior

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: 22 operator-provided captures of the product (not kept in the repository), which show the toolbar's build and
start controls, their lists and tooltips, and the Configuration Manager with its dialogs;
https://learn.microsoft.com/en-us/visualstudio/ide/building-and-cleaning-projects-and-solutions-in-visual-studio,
https://learn.microsoft.com/en-us/visualstudio/ide/configure-build-run-options and
https://learn.microsoft.com/en-us/visualstudio/ide/projects-and-solutions-options-dialog-box (pages dated October 2026);
https://learn.microsoft.com/en-us/visualstudio/ide/find-and-fix-code-errors (page dated 2026-10-08), with its published
screenshots; https://learn.microsoft.com/en-us/visualstudio/msbuild/obtaining-build-logs-with-msbuild (2026-10-20);
https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-build (2026-05-27)

## Summary

Rustide builds the open solution, or a part of it, with MSBuild, shows what the build says while it runs, and lists the
errors and warnings so that the user can go from each to its line. This spec holds what all parts share: the stages the
work is split into, the rules for the two tool windows and all dialogs, what protects the IDE from the program being
built, what agents can do and read, and what the .NET host has to deliver.

| Spec | Prefix | What it covers |
|---|---|---|
| this file | BUILDBASE | what all parts share |
| [building.md](building.md) | BUILD | the Build menu and its commands, what is built, progress, cancelling, results, the status bar |
| [up-to-date.md](up-to-date.md) | UPTODATE | which projects a build does not start, because nothing changed |
| [configurations.md](configurations.md) | BUILDCONFIG | configurations and platforms: the toolbar boxes and the Configuration Manager |
| [output-window.md](output-window.md) | OUTPUT | the Output window |
| [output-coloring.md](output-coloring.md) | OUTCOLOR | colors and time stamps in the Output window, stopping after the first failure, the list of projects at the end; has stages of its own |
| [error-list.md](error-list.md) | ERRORLIST | the Error List |
| [start-toolbar.md](start-toolbar.md) | STARTBAR | the toolbar's start controls: startup item, Start, and what follows |

Each requirement names its **stage** in brackets after its id, and its source: **capture**, **public documentation**
(published screenshots included), **operator**, **inferred** (a reading of the evidence that a capture or the operator
should confirm) or **decision** (a choice of this project about something that cannot be seen in the product). No
capture shows a build running, the Output window, the Error List or the Build menu, so those parts rest on public
documentation and decisions.

Examples use an invented solution `Shop` with the projects `Shop.Core`, `Shop.Web` and `Shop.Tests`, and the file
`Customer.cs`.

## Stages

Each stage can be built and shipped on its own, after the ones before it. Until then its controls are shown and marked
as not implemented (BUILDBASE-040).

| Stage | Name | What the user can do after it |
|---|---|---|
| 1 | Build and see errors | build the solution, stop the build, watch the output, see errors and warnings, open their line |
| 2 | Every day | rebuild, clean, build and pack one project, choose configuration and platform, step through errors, sort, search and copy them, clear and wrap the output |
| 3 | Large solutions | narrow and group the Error List, choose its columns, find in the output and save it, output by project |
| 4 | Change how a solution builds | Configuration Manager, project dependencies and build order, Batch Build |
| 5 | Later | Publish, code analysis, settings pages |
| A | Live analysis | errors found while typing, in the same Error List; needs stage 1 and the language services |
| R1 | Start without the debugger | choose what Start starts, and start it without the debugger; needs stage 2 |
| R2 | Start with the debugger | Start, and applying changes to the running program; needs stage R1 and the debugger |

A and R2 belong to other features. They are named here so that their place is kept free. "Stage R" in older text means
both R1 and R2.

## Requirements

### Tool windows

- **BUILDBASE-001** (stage 1) — Output and Error List are tool windows and dock, float, auto-hide, close and come back
  as [../shell/docking.md](../shell/docking.md) says. Each exists once (decision).
- **BUILDBASE-002** (stage 1) — **First place.** In the default layout (DOCK-036) both are docked as one tab group along
  the bottom, under the document well and left of the pane with Solution Explorer. The tabs are "Error List", then
  "Output" (public documentation for both being tabs of one window below the editor; the order is that of the
  auto-hidden tabs in MAINWIN-031, inferred). The pane takes 30% of the dock area's height, and Error List is selected
  (decision). A layout saved before Rustide had these windows gets them auto-hidden at the bottom, in the same order, so
  that nothing the user arranged moves (decision). Code Coverage, once it exists, stands between the two
  (COVERAGE-051).
- **BUILDBASE-003** (stage 1) — **View > Error List** (Ctrl+W, E) and **View > Output** (Ctrl+W, O) show and activate
  them (capture, MENUBAR-024). The shortcuts of the public list, Ctrl+\, E and Ctrl+Alt+O, work too (public
  documentation; that both work is a decision).
- **BUILDBASE-004** (stage 1) — **A build never takes the keyboard focus.** Windows that a build brings forward
  (BUILD-050, BUILD-051) become the selected tab of their group, and slide out if they are auto-hidden. Typing in the editor goes on (decision). In the
  product an auto-hidden Output window slides out when a build starts and takes the focus, so what is typed then is lost
  (observed). There is one exception: when the build of a test run fails, the Error List takes the focus (TESTEXP-032 of
  [../test/test-explorer.md](../test/test-explorer.md)).
- **BUILDBASE-005** (stage 1) — **Places in the navigation history.** Going from a message or an entry to its line is a
  jump (NAVHIST-020). Output and Error List take part as Solution Explorer does: activating one records a place for it,
  and opening a line from it records the window with what was selected, then the document at the line (NAVHIST-024).
  Going to the next or previous message without activating the window records only the place in the document (decision).

### Dialogs follow the theme

- **BUILDBASE-010** (stage 2) — **Every dialog, list, grid and control of the build system is drawn by Rustide in the
  active theme**, and changes with it while it is open. In the Dark theme no surface of them is light: not the body, not
  a list, a grid, a drop-down, a text box, a button or the title bar. If the operating system draws the title bar,
  Rustide asks it for the variant that fits the theme. Only the pickers for opening and saving files are the operating
  system's own.

  **This differs from the product on purpose** (operator, 2026-12-18): the captured dialogs are white, because the
  product reuses old dialogs that ignore its own theme. The captures were used for layout, labels, controls and behavior
  only, never for colors or the style of the controls. Colors are those of every dialog Rustide draws, THEMEDARK-185,
  with THEMEDARK-204 to THEMEDARK-206 for what that one does not have.
- **BUILDBASE-011** (stage 4) — All these dialogs share the look of Rustide's other dialogs, the save prompt
  (EDITOR-121) and Git's questions (GITBASE-064), and the same controls (AGENTS.md rule 58). Grids, drop-down boxes and
  check boxes, which those dialogs do not have, are THEMEDARK-204 to THEMEDARK-206; the check box has an outline and no
  light fill (decision).
- **BUILDBASE-012** (stage 4) — They are modal and open centered over the main window (inferred). Esc and the title
  bar's close button do what Cancel does, or Close where there is no Cancel; Enter presses the default button; Tab and
  Shift+Tab move between the controls in reading order (inferred); Alt with an underlined letter reaches a control
  (capture for the underlined letters in the labels, inferred for the keys). The captured "?" button in the title bar is
  left out, since there is no help to open (decision).
- **BUILDBASE-013** (stage 4) — A dialog is also state and commands, so it works headless: the state holds its fields,
  lists, check boxes, which buttons are enabled and any message; commands set them and press the buttons (AGENTS.md
  rules 22 and 61). Its rows are a long state where they grow with the solution (LONGSTATE-001).

### Protection from what is built

- **BUILDBASE-020** (stage 1) — **The build runs outside the frontend**, in .NET processes it only talks to over the
  host protocol (AGENTS.md rules 4 and 26). Nothing on the UI thread waits for it, for its output or for the disk.
- **BUILDBASE-021** (stage 1) — **Building does not stop the language services.** Coloring, the completion list and
  loading projects keep working while a build runs, hangs, is stopped or crashes. Ending a stuck build by force does not
  end or restart them (decision).
- **BUILDBASE-022** (stage 1) — When the process that builds ends unexpectedly, the build ends as failed. The Output
  window and the Error List say in our own words that the build process stopped, the entries and output received so far
  stay, and the next build starts a new process (AGENTS.md rule 26; decision).
- **BUILDBASE-023** (stage 1) — When nothing at all arrives from a running build, it simply goes on: a compiler may be
  silent for minutes. There is no time limit; the status bar shows the running time (BUILD-053) and the user can cancel
  (decision).
- **BUILDBASE-024** (stage 1) — Programs run by a build open no console window (MAINWIN-038) and get no input: one that
  waits for an answer sees the end of its input at once (decision).
- **BUILDBASE-025** (stage 1) — Output that arrives faster than it can be shown never makes the frontend slow or lets
  its memory grow without limit: OUTPUT-040 to OUTPUT-044 and ERRORLIST-041 say what is kept (decision).
- **BUILDBASE-026** (stage 1) — After a build no process keeps the solution's output files open, so that the next build,
  Git or the user can replace and delete them. When Rustide exits, no process it started for a build stays behind
  (decision).
- **BUILDBASE-027** (stage 1) — **Building runs code from the solution**: its project files can start any program.
  Rustide builds only when a command for it is run, never by itself on opening, saving or typing (decision). For an
  agent such a command needs the permission of BUILDBASE-054.

### Speed

- **BUILDBASE-030** (stage 1) — The work on the UI thread for a running build depends on what is visible, not on the
  size of the output, the number of entries or the number of projects. Storing, sorting, filtering, searching and
  grouping happen in the background (AGENTS.md rules 24 and 46; decision).
- **BUILDBASE-031** (stage 1) — Targets for `perf/budgets.toml` (decision; none was measured on the product):

  | What | Target |
  |---|---|
  | UI thread work for one frame while 100,000 output lines arrive per second | within the 16 ms frame, typing included |
  | Scrolling an output of 1,000,000 lines, wrapped or not | no dropped frames at 60 Hz |
  | Scrolling an Error List of 50,000 entries | no dropped frames at 60 Hz |
  | A new sort order, filter or search over 50,000 entries | shown within 200 ms |
  | From a line leaving the build to its place on screen | within 250 ms |

### Not implemented yet

- **BUILDBASE-040** (stage 1) — From stage 1 on, the Build menu, the context menu rows and both tool windows show all
  their controls in their places. Those whose command belongs to a later stage are marked in the not-implemented red
  (NOTDONE-001 to NOTDONE-005). The toolbar's configuration boxes and start controls appear with stage 2. A control that
  needs an outside service Rustide does not work with is not shown at all (decision).

### Agents

- **BUILDBASE-050** (stage 1) — Everything a person can do in these specs has a command, which works headless and
  through MCP, and everything a person can see can be read as state (AGENTS.md rules 22 and 61 to 63). Which commands an
  agent may run without a permission is BUILDBASE-055. Commands that act on a selection also take the project, entry or
  line as an argument.
- **BUILDBASE-051** (stage 1) — **A build goes on after its command returns.** The result says that it has started and
  gives its number, which grows with each build. `build.status` tells how that build ended (BUILD-070). No result says
  "succeeded" before the build has ended (AGENTS.md rule 30).
- **BUILDBASE-052** (stage 1) — When `build.status` shows that a build has ended, all its output and entries can already
  be read in `output.text` and `error-list.entries` (decision).
- **BUILDBASE-053** (stage 1) — **Folders an agent may use.** A command that would open or write a file outside the
  solution's folder and the folders passed on the command line, such as opening a file of the .NET SDK named by a
  message, is refused for an agent, whatever its permissions (AGENTS.md rule 63). The message's text, path included, can
  still be read. What this means for a project that lies outside those folders is in BUILDCONFIG-054, BUILDCONFIG-065
  and BUILDCONFIG-066 for its configurations, and in BUILD-024 for the save before a build (decision, 2026-12-23).
- **BUILDBASE-054** (stage 1) — **Dangerous actions are off for agents** until the user turns them on by hand, which
  cannot be done yet (operator, 2026-12-18; AGENTS.md rule 63, ADR 0006). Building runs programs the solution names, so
  everything that builds, rebuilds, cleans or restores packages needs the permission **Run Programs**. Without it the
  command does nothing at all: no file is saved, no output is emptied, no window is shown and no question opens. The
  result says that it did not run, which permission is missing and that only the user can turn it on. This is checked
  before anything else, also before whether a build already runs. However an agent reaches an action, by its command, a
  menu row or a button of a dialog, the same permission applies. People are never asked for one.
- **BUILDBASE-055** (stage 1) — **What each command needs** when an agent runs it. "Harmless" needs no permission. A new
  command is added here with its permission before it is built (ADR 0006). Reading any state of these specs is harmless,
  and so are the commands that open or close a list, a menu or a dialog, set its fields, or press Cancel or Close
  (ADR 0006; the assignment of each command is a decision):

  | Commands | For an agent |
  |---|---|
  | `build.build-solution`, `build.rebuild-solution`, `build.clean-solution` | Run Programs |
  | `build.build-project`, `build.rebuild-project`, `build.clean-project` | Run Programs |
  | `build.start-batch-build`: Build, Rebuild and Clean in the Batch Build dialog | Run Programs |
  | `build.run-code-analysis`, `build.pack` | Run Programs |
  | `build.publish` | Run Programs and Push |
  | `build.cancel` | harmless |
  | `build.set-configuration`, `build.set-platform`, `build.manager-choose-solution-configuration`, `build.manager-choose-solution-platform`: the solution is loaded again, which runs what its project files say (BUILDCONFIG-062) | Open Solutions |
  | `build.batch-build`, `build.configuration-manager`, `build.project-dependencies`, `build.project-build-order`: they open a dialog | harmless |
  | `build.set-project-dependency`, `build.set-project-context`: nothing is lost, and it can be set back | harmless |
  | `build.create-configuration`, `build.rename-configuration`, `build.create-platform`, `build.rename-platform`, and the same through the dialogs: nothing is lost, and it can be set back | Open Solutions when the active configuration or platform of the solution would be another one afterwards (BUILDCONFIG-062), harmless otherwise |
  | `build.remove-configuration`, `build.remove-platform`: they ask first, and settings are lost | Delete Files, and Open Solutions as well when the active one is removed |
  | `view.output`, `view.error-list` | harmless |
  | `output.select-source`, `output.go-to-message`, `output.next-message`, `output.previous-message`, `output.toggle-word-wrap` | harmless |
  | `output.clear`: the text cannot be brought back | Discard Unsaved Work |
  | `output.save` to a new file | harmless |
  | `output.save` over a file that exists | Delete Files |
  | `edit.go-to-next-location`, `edit.go-to-previous-location` | harmless |
  | `error-list.show-help`: it starts the browser with an address that a package can choose | Run Programs |
  | all other `error-list` commands (ERRORLIST-061) | harmless |
  | `debug.start`, `debug.start-without-debugging`, `debug.hot-reload` | Run Programs |
  | `debug.refresh-linked-browsers`, `debug.open-linked-browsers-dashboard` | Run Programs |
  | `debug.select-startup-item`, `debug.select-web-browser`, `debug.toggle-script-debugging`, `debug.toggle-linked-browsers`, `debug.toggle-css-hot-reload`: they start nothing | harmless |
  | `debug.close-startup-item-list`, and `solution-explorer.set-as-startup-project`, which chooses the startup item as `debug.select-startup-item` does (STARTBAR-013): they start nothing | harmless |

  Building and cleaning delete and replace only what builds produce, so they do not need Delete Files as well.

### Details settled while writing the tests

All of this is a decision of 2026-12-18.

- **BUILDBASE-056** (stage 1) — **Messages** in the Error List are those that MSBuild reports with high importance and a
  code. Everything else is output text only.
- **BUILDBASE-057** (stage 1) — When the building process ends unexpectedly, projects that were being built count as
  failed, and those that had not started as skipped. The message that says so is an error of the build and counts as one
  (decision, 2026-12-19).
- **BUILDBASE-058** (stage 1) — A project that others need but that is not in the solution is built with them, and counts
  like any other. A project is up to date when nothing of it ran that writes a file; targets that only print or check do
  not change that.

## What the host has to deliver

What has to arrive at the frontend, not how it is produced. The number in brackets is the first stage that needs it.

1. (1) Build the whole solution in a given configuration and platform, with MSBuild from the .NET SDK that the
   solution's folder selects, as project evaluation already does.
2. (1) Restore the solution's packages before building when needed, as the .NET command line does, with its messages.
3. (1) Build projects in the order their references require, independent ones at the same time, up to a given number.
4. (1) Say that a build started, with how many projects it covers; that a project started, with its path, configuration
   and platform; and that a project ended, with its result (succeeded, failed, up to date, skipped), its time, and the
   reason for skipping.
5. (1) Each output line, live and in order within its project, with the project it belongs to, in batches. Text of
   MSBuild, compilers and tools unchanged.
6. (1) Each error, warning and message as data, not as text to be taken apart: severity, code, text, the tool or task it
   comes from, full path of the file, first and last line and column where known, project, target framework, and which
   output line shows it.
7. (1) Errors that belong to no file or no project, such as a missing SDK, a project that cannot be read or a circular
   reference.
8. (1) Stop a build on request, with all programs it started, within the time of BUILD-041, and confirm that it has
   ended. A build that does not react is ended by force.
9. (1) A pace the frontend sets: when it cannot keep up, the host holds back or leaves out lines of low importance and
   says how many, and never leaves out errors, warnings or results.
10. (1) A final result with the numbers of projects per result, of errors and of warnings, and the total time, after
    everything else.
11. (1) Separation from the language services (BUILDBASE-021), no locked output files and no processes left behind
    (BUILDBASE-026), no input and no window for tools (BUILDBASE-024).
12. (1) For each project, whether its code was compiled in this build or the earlier result was still good
    (ERRORLIST-031).
13. (2) Rebuild and clean the solution; build, rebuild and clean given projects.
14. (2) The solution's configurations and platforms, their mapping to each project's, and which projects take part, for
    both solution file formats.
15. (2) Evaluate the projects again for another configuration, and give the language services its settings.
16. (1) What a project read and wrote in a build, and whether it can be left out next time: all that the record of
    [up-to-date.md](up-to-date.md) needs.
17. (4) Add, rename and remove configurations and platforms of the solution and of projects, change the mapping, and
    write the solution and project files with everything else in them kept.
18. (4) The build order, and the dependencies written in the solution file, readable and changeable.
19. (4) Build a list of projects, each with its own configuration and platform, in one build.
20. (5) The level of detail of the output, from quiet to diagnostic.
21. (2) Pack a project; (5) publish one.
22. (R) Which projects can be started, and the solution's launch profiles.

## Edge cases

- **The solution is closed or Rustide exits during a build**: BUILD-043.
- **No .NET SDK, or not the one the solution asks for**: the build fails at once with one error entry without a file,
  which says what is missing and how to get it (decision). When a `global.json` asks for the version, the entry names the
  version and the file with its path, which is read like the text of any message (BUILDBASE-053). Finding or running
  tests says the same in its output (decision, 2026-12-26). MSBuild's own message, if there is one, goes to the Output
  window unchanged.
- **A solution with 1,000 projects**: lists, grids and dialogs draw only their visible rows.

## Out of scope

- Project systems without MSBuild. The commands, windows and states do not name MSBuild, so that a later language can
  bring its own way of building.
- Marks for errors in Solution Explorer and in the editor. They will use the same entries.
- Building on another machine.

## Open questions

The operator confirmed all defaults of the questions below on 2026-12-18. What asks for a capture or a try in the
product is still open.

1. Should the Output window come to the front when a build starts (BUILD-050)? Default: yes, without taking the keyboard
   focus. An auto-hidden one slides out (operator, 2026-12-19). *Observed (2026-12-18):* the product does so too, but
   gives it the focus; the same holds for the Error List after a failed build.
2. In which order and at which height do Error List and Output open in the product's default layout? Published
   screenshots show both orders. Default: below the editor, Error List first, 30% of the height (BUILDBASE-002).
