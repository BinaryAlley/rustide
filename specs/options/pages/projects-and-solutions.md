# Options: Projects and Solutions

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of every page of the section (not kept in the repository). Public documentation, as
of December 2026: https://learn.microsoft.com/en-us/visualstudio/ide/projects-and-solutions-options-dialog-box,
https://learn.microsoft.com/en-us/visualstudio/ide/configure-build-run-options, and for the compiler options of Visual
Basic the pages option-explicit-statement, option-strict-statement, option-compare-statement and option-infer-statement
under https://learn.microsoft.com/en-us/dotnet/visual-basic/language-reference/statements/

## Summary

The section Projects and Solutions holds how solutions are opened, shown, built and run. This file is a catalog: it
records what the captured pages contain and what Rustide should do with each. It decides no behavior beyond that. Each
page is built in a round of its own. How to read the tables is explained in [environment.md](environment.md).

**Proposal:** keep, with the changes named at the pages.

## Requirements

### Projects and Solutions > General

**Proposal:** keep.

- **OPTPROJ-001** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Always show Error List if build finishes with errors | check box | on | — | only when a project failed | as on (BUILD-051, OPTIONS-079) |
  | none | Track Active Item in Solution Explorer | check box | off | — | the tree selects the file of the active document by itself | as off (SETOOL-012 does it on request) |
  | none | Show Output window when build starts | check box | on | — | — | as on (BUILD-050, OPTIONS-079) |
  | none | Prompt before moving files to a new location | check box | off | — | asks before a move in Solution Explorer | as off (FILEOP-126) |
  | none | Allow parallel project initialization | check box | on | — | a solution opened before loads faster | not decided |
  | none | Reopen documents on solution load | check box | on | — | opens the documents that were open when the solution was closed | setting exists (SOLSTATE-020, SOLSTATE-050) |
  | none | Restore Solution Explorer project hierarchy state on solution load | check box | on | — | expanded nodes are expanded again; also the selection and the place of the tree | setting exists (SOLSTATE-040, SOLSTATE-050) |
  | none | Open project files with double-click or the Enter key when supported | check box | on | — | off only expands and collapses the project | as on (SETREE-034) |
  | frame without heading | Enable symbolic renaming when renaming files | check box | on | — | renames the type with its file | planned as on (FILEOP-081) |
  | same frame | ↳ Prompt for symbolic renaming when renaming files | check box | off | depends on the one above (inferred) | asks before that | planned as off (FILEOP-081) |
  | second frame without heading | Enable namespace update when moving files | check box | on | — | adjusts the namespace to the new folder | planned as on (FILEOP-128) |
  | same frame | ↳ Prompt to update namespace when moving files | check box | off | depends on the one above (inferred) | asks before that | planned as off (FILEOP-128) |

  "Search within external items" of OPTIONS-078 goes to the end of the settings without a frame.

### Projects and Solutions > ASP.NET Core

**Proposal:** keep.

- **OPTPROJ-002** (stage: its own round) — The page is one property grid (a new kind of control) with these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (from the page) | Rustide today |
  |---|---|---|---|---|---|---|
  | General | Auto build and refresh option | list | Auto build and refresh browser after saving changes | — | what happens to a running web program when its project changes; only where changes cannot be taken over while it runs | not decided |
  | General | Auto restart Kestrel server after build | yes or no | False | — | — | not decided |
  | General | CSS Hot Reload | list | Enabled | — | — | not decided |
  | General | Use advanced Web API endpoint discovery | yes or no | True | — | — | not decided |
  | Output Options | Launch external console minimized | yes or no | True | — | — | not decided |
  | Output Options | Run web server in | list | External Console | — | — | not decided |
  | Output Options | Use shared web server output window | yes or no | False | — | — | not decided |

### Projects and Solutions > Cloud Functions

**Proposal:** make general; in the tree in red until something uses it (operator, 2026-12-18). The captured
page is about one vendor's serverless functions; the general page, "Cloud Functions", manages the tools that run such
functions on the own computer, whoever offers the service.

- **OPTPROJ-003** (stage: its own round, once Rustide supports such projects) — What is left in general form:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Check for updates | button | enabled | — | looks for newer tools and templates (inferred) | not decided |
  | none | Installed release version: | text | a version number | — | — | — |
  | none | Check for unused toolsets | button | enabled | — | finds versions no project needs (inferred) | not decided |

  Left out: a check box that keeps the tools other versions of that product use.

### Projects and Solutions > Build And Run

**Proposal:** keep.

- **OPTPROJ-004** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | maximum number of parallel project builds | number, with its label at the right | 27 | at most 32; at first the number of processors (documentation) | — | as the default (BUILD-016) |
  | none | Only build startup projects and dependencies on Run | check box | on | — | off builds the whole solution before a start | not decided (STARTBAR-020) |
  | none | On Run, when projects are out of date: | list, label above | Always build | Prompt to build, Always build, Never build (documentation) | for C++ projects only | Start builds without asking (STARTBAR-020) |
  | none | On Run, when build or deployment errors occur: | list, label above | Do not launch | Prompt to launch, Launch old version, Do not launch (documentation) | for C++ projects only | not decided |
  | none | For new solutions use the currently selected project as the startup project | check box | off | — | — | not decided |
  | none | MSBuild project build output verbosity: | list, label above | Minimal | Quiet, Minimal, Normal, Detailed, Diagnostic (documentation) | how much of MSBuild's output the Output window shows | as seen (BUILD-047) |
  | none | MSBuild project build log file verbosity: | list, label above | Minimal | as above (documentation) | the same for the log file; for C++ projects only | no log file (out of scope in [../../build/building.md](../../build/building.md)) |
  | none | Run build at low process priority | check box | off | — | builds slower and leaves the computer responsive | not decided |

  The documentation also knows stopping at the first failure, in a later version; BUILD-017 goes on.

### Projects and Solutions > Locations

**Proposal:** keep.

- **OPTPROJ-005** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Project location: | text box with a "..." button, label above | a folder for sources in the user's home folder | the button opens the operating system's folder picker (inferred) | — | not decided |
  | none | User project template location: | as above | a folder of the product in the user's documents | as above | — | not decided |
  | none | User item template location: | as above | as above, another folder | as above | — | not decided |

### Projects and Solutions > Modernization

**Proposal:** leave out, because its one setting switches between that product's old upgrade tool and its assistant.

- **OPTPROJ-006** (stage: none) — The page holds one yes-or-no setting in a property grid, off; it has no meaning in
  Rustide.

### Projects and Solutions > SDK-Style Projects

**Proposal:** keep.

- **OPTPROJ-007** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does | Rustide today |
  |---|---|---|---|---|---|---|
  | Up to Date Checks | Don't call MSBuild if a project appears to be up to date. | check box | on | — | — | planned as on: `build.skip-up-to-date-projects` (UPTODATE-100) |
  | Up to Date Checks | Logging Level: | list | None | documentation: None, Minimal, Info, Verbose | — | planned as None: `build.up-to-date-log-level` (UPTODATE-093) |
  | File Nesting Settings | Ignore solution and project settings | check box | off | — | — | not decided ([../../solution-explorer/file-nesting.md](../../solution-explorer/file-nesting.md)) |
  | Multi-Targeting Settings | Prefer single-target builds when starting a project. | check box | on | — | the page says: a project for several frameworks starts faster when only one is built | not decided |
  | Multi-Targeting Settings | the sentence of the line above | description | — | — | — | — |

### Projects and Solutions > Service Dependencies > General

**Proposal:** make general; in the tree in red until something uses it (operator, 2026-12-18). Part of the page
is about templates of one vendor's cloud. What is left is starting the services a project needs, such as a database in a
container, under the same name.

- **OPTPROJ-008** (stage: its own round, once Rustide supports such services) — What is left in general form. The
  captured page is a property grid (a new kind of control):

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does | Rustide today |
  |---|---|---|---|---|---|---|
  | Local services run | Auto-start local services | yes or no | True | — | — | not decided |
  | Local services run | Auto-stop local services | yes or no | True | — | — | not decided |
  | Restore | Remote resource restore timeout | number | 15 | no unit shown | — | not decided |
  | Restore | Verbose restore output | yes or no | False | — | — | not decided |

  Left out: two yes-or-no settings about the cloud vendor's templates.

### Projects and Solutions > VB Defaults

**Proposal:** keep, for Visual Basic is a language of .NET; it needs the language first.

- **OPTPROJ-009** (stage: its own round) — Below the line "Default project settings:" the page holds these settings, for
  new projects:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (documentation) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Option Explicit: | list | On | On, Off (documentation) | every variable must be declared | not decided |
  | none | Option Strict: | list | Off | On, Off (documentation) | no implicit conversion that can lose data, no late binding | not decided |
  | none | Option Compare: | list | Binary | Binary, Text (documentation) | strings compared by character codes, or by the language's order without regard to case | not decided |
  | none | Option Infer: | list | On | On, Off (documentation) | a variable takes the type of its first value | not decided |

### Projects and Solutions > Web Package Management > External Web Tools

**Proposal:** keep.

- **OPTPROJ-010** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (from the page) | Rustide today |
  |---|---|---|---|---|---|---|
  | none | Locations of external tools: | list of check boxes to edit and reorder (new) | four entries, all on: the project's own tools folder of npm, the folder of the tools that came with the product, the system's path, the product's own Git | — | the folders are searched in this order for tools such as npm, Grunt and Gulp | not decided |
  | none | (four icon buttons above the list, at the right: plus, cross, arrow up, arrow down) | button | enabled | add, remove, move up, move down (inferred) | — | — |
  | none | Reset to Defaults | button below the list, at the right | enabled | — | — | — |
  | none | a sentence that says what the list is for | text | — | — | — | — |

  The list decides which programs run, so an agent must not be able to change it (OPTIONS-081).

### Projects and Solutions > Web Package Management > Package Restore

**Proposal:** keep.

- **OPTPROJ-011** (stage: its own round) — The page is one property grid (a new kind of control):

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does (from the page) | Rustide today |
  |---|---|---|---|---|---|---|
  | npm Project Properties Default Settings | Restore On Project Open | yes or no | False | — | for new projects: fetch the npm packages when the project is opened | not decided |
  | npm Project Properties Default Settings | Restore On Save | yes or no | False | — | — | not decided |

### Projects and Solutions > Web Projects

**Proposal:** keep; without the option about one vendor's web server, and with the one about workflows made general.

- **OPTPROJ-012** (stage: its own round) — The page holds these settings:

  | Group | Label | Kind | Value seen | Choices, limits, dependence | What it does | Rustide today |
  |---|---|---|---|---|---|---|
  | none | left out: which version of a vendor's web server for development is used | check box | on | — | — | — |
  | none | Warn before running web applications when there are errors in the error list | check box | off | — | — | not decided |
  | none | Stop debugger when browser window is closed, close browser when debugging stops | check box | on | — | — | not decided |
  | none | Automatically show data connections from web.config in Server Explorer. | check box | on | — | the page says: when off, they can be added by hand there | not decided; Rustide has no Server Explorer |
  | none | Show the build workflows of the code hosting service in Solution Explorer (requires restart) | check box | on | named after one vendor's workflows in the capture | — | not decided |

## New kinds of controls

Not in OPTIONS-041. Sizes in image pixels at what is likely 100% display scaling, read from the captures by eye, so to
within 2 px.

| Kind | Pages | Look |
|---|---|---|
| Property grid | ASP.NET Core, Modernization, Service Dependencies > General, Package Restore | fills the whole page: a framed white table, rows 19 px tall. A group is a row in bold with a chevron that collapses it; a setting is a row with its name at the left and its value at the right, bold on three of the four pages. The selected row's name is filled; a small arrow button stands at the right end of its value where there are choices. The border between the columns stands at about half the width. Below, 4 px further, is a framed area, 59 px tall, with the selected setting's name in bold and a description of one or two lines |
| List of check boxes to edit and reorder | External Web Tools | a framed list, rows 21 px tall, each with a check box and a text; above it at the right four icon buttons, 25 × 25 px, 30 px apart |
| Number with its label at the right | Build And Run | a number box, 50 × 21 px, then the label |

Rustide can draw a property grid's settings as check boxes, lists and numbers in frames, so that all pages look alike
(OPTIONS-040), with the descriptions below the labels; then no grid is needed (a proposal, to be decided with the first
such page).

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
- What the buttons of these pages open.
