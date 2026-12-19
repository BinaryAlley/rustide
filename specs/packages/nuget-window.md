# The NuGet window

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-19, on a small solution of our own with public packages from nuget.org
Sources: https://learn.microsoft.com/en-us/nuget/consume-packages/install-use-packages-visual-studio (page dated
2026-04-14: pages, searching, installing, updating, removing, the preview)

## Summary

The NuGet window manages the packages of a project or of the whole solution: it lists what is installed, finds new
packages, shows what is known about each, and installs, updates and removes them. It is a document tab, so it stands
beside the code.

Requirements are marked **observed**, **public documentation**, **inferred** or **decision** (Rustide's own choice).

## Stages

| Stage | Name | What the user can do after it |
|---|---|---|
| 1 | See and change | see the installed packages of a project, find, install, update and remove packages |
| 2 | The solution | the same for several projects at once; bring versions together |
| 3 | Safer choices | preview of the changes, vulnerable and outdated packages, sources per package |

## Words

- **Top-level package**: one the project file names. **Transitive package**: one that comes with another package.
- **Source**: the server or folder that packages come from, such as nuget.org.

## Requirements

### The window

- **NUGET-001** (stage 1; solution stage 2) — **Opening** (observed): "Manage NuGet Packages..." in the context menu of
  a project or its dependencies, and "Manage NuGet Packages for Solution..." in the one of the solution; also Project
  and Tools in the menu bar (inferred). Opened again for the same project, the tab comes to the front
  (inferred).
- **NUGET-002** (stage 1) — It is a document tab titled "NuGet: " and the project's name, or "NuGet - Solution"
  (observed). It takes the color of the project in the document well like any tab (inferred), opens on the page
  Installed (observed), and several may be open.
- **NUGET-003** (stage 1) — **At the top**, from left to right (observed): the pages Browse, Installed, Updates and, for
  the solution, Consolidate, with a line in the accent color under the current one; at the right end a heading, "NuGet
  Package Manager: " and the project's name, or "Manage Packages for Solution".
- **NUGET-004** (stage 1) — **Marks on the pages** (observed): Updates has a blue badge with the number of updates;
  Installed has a yellow triangle if an installed package is deprecated (observed) or vulnerable (inferred).
  They are loaded in the background after the window opens, and show on all pages.
- **NUGET-005** (stage 1) — **Second line** (observed): a search box, hint "Search (Ctrl+L)", with a list of earlier
  searches; Refresh; the check box Include prerelease; on Installed also Show only vulnerable (stage 3); at the right
  "Package source:" with a list of the sources and "All" (inferred); and a gear that opens the options page
  Package Sources (inferred).
- **NUGET-006** (stage 1) — Below are the **list** at the left and the **details** of the selected package at the right,
  with a splitter between them (observed). Nothing is selected at first, and the details are empty (observed).
- **NUGET-007** (stage 1) — The search text stays when the page changes and applies to each page (observed). Include
  prerelease and the source are remembered for the solution (inferred).
- **NUGET-008** (stage 1) — **Loading**: a small turning circle with "Loading..." in the list (observed). The window
  stays usable, and a list of the page before may never show meanwhile (decision; in the product the Updates page showed
  the found packages of Browse for some seconds, observed). **Nothing found**: "No packages found" in italics
  (observed).
- **NUGET-009** (stage 1) — At the bottom of the list the product shows a note about the licenses of packages, with a
  check box that hides it for good (observed). Rustide shows a note in its own words (decision).

### The list

- **NUGET-010** (stage 1) — **A row** (observed) is 72 px high: the package's icon, 32 px, or a common package icon
  until it is loaded or if there is none; the name in bold with "by" and the owners or authors; a description of at most
  two lines, cut off with "..."; and the version at the right.
- **NUGET-011** (stage 1) — **Browse** rows also show a blue check mark if the owner reserved the name, the owners as
  links to their pages, and the downloads in short form, such as "187M downloads" (observed). More results are loaded
  when the end comes into view (inferred). Without a search text the most used packages are listed (inferred).
- **NUGET-012** (stage 1) — **Installed** has two groups that can be folded, "Top-level packages (n)" and "Transitive
  packages (n)" (observed). The icon has a small mark at its lower right corner: a green check mark, or a blue arrow up
  if there is an update (observed). With an update the installed version stands above the latest one (observed).
- **NUGET-013** (stage 1) — **A deprecated version** has a yellow triangle before the version and a bold line under the
  description that says so and names the package to use instead, as a link (observed; text in our own words).
- **NUGET-014** (stage 1) — **Updates** lists the packages with an update, each with a check box, and above them a line
  with "Select all packages" and a button Update that is disabled until a package is checked (observed).
- **NUGET-015** (stage 1) — **Buttons in the row** under the pointer and in the selected row, right of the versions
  (observed): a red cross removes the package, a blue arrow up updates it to the latest version, an arrow down installs
  it. They do the same as the buttons of the details.
- **NUGET-016** (stage 2) — **Consolidate** lists packages of which the solution's projects use different versions
  (public documentation; observed empty: "No packages found").

### The details

- **NUGET-020** (stage 1) — **Head** (observed): icon, name, the check mark of NUGET-011, and at the right a link to the
  package's page at its source.
- **NUGET-021** (stage 1) — **For a project** (observed): for an installed package a line "Installed:" with the version
  and the button Uninstall, and a line "Version:" with a list and the button Update; for any other package only
  "Version:" with the button Install. A transitive package can be installed too, which makes it a top-level one
  (observed for the button). Update is disabled while the installed version is chosen (observed).
- **NUGET-022** (stage 1) — **The list of versions** starts with "Latest stable" and its version, then a separator, then
  all versions, newest first (observed); with Include prerelease also "Latest prerelease" (inferred). The
  user may type in it (inferred from its look).
- **NUGET-023** (stage 2) — **For the solution** (observed) a table stands above these lines: a check box per project
  and one for all in the heading, then the columns Project, Version, Installed and Package Level ("Top-level" or
  "Transitive"). Above it "Versions:" and the number of different versions. The buttons act on the checked projects and
  are disabled without one.
- **NUGET-024** (stage 3) — A line says whether sources are mapped to packages, with a link to the options page
  (observed).
- **NUGET-025** (stage 1) — **Options** is a part that can be folded, closed at first (observed). It holds "Show preview
  window", off in our observation.
- **NUGET-026** (stage 1) — **Two pages** below (observed): README, the package's own text rendered from Markdown, or a
  short note that there is none; and Package Details: description, version, owners, authors, license, downloads, date
  published, project address, a link to report the package, and the dependencies as a tree by framework, "No
  dependencies" where there are none. The page chosen last stays for the next package (observed).
- **NUGET-027** (stage 1) — **Links** open in the browser. A README may not run anything or load images from other
  places than its own without the user's doing (decision).

### Changing packages

- **NUGET-030** (stage 1) — **Install, Update and Uninstall** run in the background; meanwhile the whole window is
  dimmed and takes no input (observed). Other windows stay usable.
- **NUGET-031** (stage 1) — **Progress and result** are in the Output window, "Show output from: Package Manager"
  (observed), and errors also in the Error List (inferred). Afterwards the lists and numbers are loaded
  again (observed).
- **NUGET-032** (stage 1) — **The project file** gets the package reference. The product kept the change in memory until
  the project was saved (observed); Rustide saves the project file at once, because it edits projects by their files
  (decision).
- **NUGET-033** (stage 1) — **License**: if a package asks for its license to be accepted, a dialog lists these packages
  with links, and the buttons I Accept and I Decline; declining changes nothing (inferred).
- **NUGET-034** (stage 3) — **The preview**, if switched on, lists before every change what is installed, updated and
  removed in which project, with OK and Cancel (inferred).
- **NUGET-035** (stage 1) — **Uninstall** fails with a message if another package needs this one; our own words name it
  (inferred). Otherwise it does not ask (observed).
- **NUGET-036** (stage 1) — A package that the SDK itself brings is named as such and cannot be removed or updated
  (public documentation).
- **NUGET-037** (stage 1) — Restoring follows BUILD-023. Changes to project files from outside are taken over
  ([../shell/changes-outside.md](../shell/changes-outside.md)), and the lists
  are loaded again.
- **NUGET-038** (stage 1) — **Without a network** the installed packages are still listed, from the projects; the rest
  shows a message in the list with the source that did not answer (decision).

### Settings and automation

- **NUGET-040** (stage 1) — Sources, storage and formats come from the NuGet configuration files, as in
  [../options/pages/nuget-package-manager.md](../options/pages/nuget-package-manager.md); OPTNUGET-001 to OPTNUGET-004
  are part of the work on the stage that honors them (AGENTS.md rule 57).
- **NUGET-041** (stage 1) — Every command works headless and through MCP (AGENTS.md rules 22, 61 and 62): search, list,
  details, install, update, uninstall, choose the source.
- **NUGET-042** (stage 1) — **State**: page, search, source, busy or not, the packages with versions, marks and groups,
  long lists in parts ([../shell/reading-long-state.md](../shell/reading-long-state.md)).
- **NUGET-043** (stage 1) — **Permissions for agents**: installing, updating and removing need **Run Programs**
  (BUILDBASE-054), since a package can bring code that runs in the build. Searching and reading need none. An agent
  cannot accept a license (decision).
- **NUGET-044** (stage 1) — Account names, passwords and addresses with them in a source never appear in state, output
  or logs (AGENTS.md rule 56).

## Measurements

Sizes are screen pixels at 100%, measured on captures.

| Item | Value | How measured |
|---|---|---|
| Page names | 15 px text, 40 px from one to the next; line under the current one 2 px, #7160E8 | capture, most common pixels |
| Heading at the right | 18 px text | capture, approximate |
| Search box | 320 × 22 px, 20 px from the left edge | capture |
| Lines between the parts | 1 px, #B4B4B4 | most common pixels |
| Rows | 72 px, icon 32 px at 25 px from the left edge, text from 72 px | row pitch |
| Selected row and row under the pointer | fill #666666 | most common pixels |
| Badge with the number of updates | 12 × 14 px, fill #0078D7, text white | most common pixels |
| Buttons of the details | 100 × 24 px | capture |
| Background of the window | #1F1F1F | most common pixels |
| Table of projects | rows 20 px; the table 451 × 168 px | capture |

## Edge cases

- **Central package versions** (a `Directory.Packages.props` file): versions are changed there; what the window shows
  was not observed (open question 1).
- **A project of the old format** with `packages.config`: shown read-only until a later stage (decision).
- **The project is unloaded or the solution is closed**: the tab closes (inferred).
- **Two windows change packages at the same time**: the second change waits until the first is done (decision).

## Out of scope

- A console for package commands.
- Making and publishing packages.
- Sources that need signing in.

## Open questions

1. How does the window look with central package versions?
2. The dialogs for the license and for the preview: the look of both. Our package asked for neither.
3. What does the Version column show for a project that names a range of versions?
