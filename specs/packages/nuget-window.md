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
  Package Sources (inferred; OPTNUGET-022).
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
- **NUGET-022** (stage 1) — **The list of versions** starts with the installed version, or with the range that the project names, then "Latest stable" and its
  version, then a separator, then all versions, newest first (observed 2026-12-29); with Include prerelease also "Latest prerelease" (inferred). A package that
  is not installed has no first entry. The user may type in it (inferred from its look).
  - **With a range** (observed 2026-12-29) "Installed:" shows the version in use and "Version:" the range, as the project has it, with Update disabled until
    a version is chosen. Choosing the range in the list goes back to that. The version in use is the marked one among all versions. Choosing it is a change too,
    because one version takes the place of the range. A range in a central file is shown as NuGet writes it, such as `[1.0.0, 2.0.0)`, because evaluating the
    project does not tell its text. On Browse and Updates the latest version is chosen at first, as for every package (decision, 2026-12-30).
- **NUGET-023** (stage 2) — **For the solution** (observed) a table stands above these lines: a check box per project
  and one for all in the heading, then the columns Project, Version, Installed and Package Level ("Top-level" or
  "Transitive"). Above it "Versions:" and the number of different versions. The buttons act on the checked projects and
  are disabled without one. The column Version has the text of the project file, so also a range, and Installed the version in use (observed 2026-12-29).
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
  with links, and the buttons I Accept and I Decline; declining changes nothing (observed 2026-12-29). The dialog "License Acceptance" is 436 × 443 px.
  For each package the box has its name in bold, a line "Author(s):" and its license as a link by its short name, without a version. Below stands
  what accepting means. *Different on purpose* (decision, 2026-12-30): the keyboard starts on I Decline, and Esc declines, as in all our questions.
- **NUGET-034** (stage 1) — **The preview**, if switched on, lists before every change what is installed, updated and
  removed in which project, with Apply and Cancel (observed 2026-12-29). It comes before the licenses.
  - The dialog "Preview Changes" is 484 × 491 px. A line says that the solution is about to be changed, with Copy at its right. The box has the name of the
    project in large text, and below it bold headings, "Updates:", "Installing:" and "Uninstalling:", each with a line for each package, also those that come
    along, in the order of their names: `Name.1.0.0 -> Name.1.1.0` or `Name.1.0.0`.
  - **What else changes** has headings of its own in the same box (decision, 2026-12-30): each version in a central file with every project that it reaches,
    a central version that stays although another one was chosen, and each range that one version replaces. A central change reaches the projects that follow
    the file and reference the package without a `VersionOverride`.
  - At the bottom are the check box "Don't show this again", Apply and Cancel. The keyboard starts on Apply. *Different on purpose* (decision, 2026-12-30): Esc
    cancels. The check box is empty at first, because the preview is switched on then; ticking it switches the preview off at once, whatever button
    follows, and unticking it on again.
  - Cancel changes no file. The packages are downloaded already by then.
  - The setting is `packages.show-preview`, off by default, and the check box "Show preview window" (NUGET-025) and `packages.toggle-preview` change it. An
    agent needs for that what a change needs, because the preview protects the person who has switched it on.
  - A change of an agent shows it too. An agent can answer Apply with the permissions of a change (NUGET-043).
- **NUGET-035** (stage 1) — **Uninstall** goes on when another package or project needs this one (decision): the package
  then stays as a transitive one, and the output and the status bar say so in our own words and name who needs it.
  It does not ask (observed).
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
- **NUGET-043** (stage 1) — **Permissions for agents** (decision): installing, updating and removing need **Run Programs**
  (BUILDBASE-054), since a package can bring code that runs in the build. Everything that asks a source (NUGET-063), so
  searching and the versions, details, texts and pictures from it, needs **Ask Package Sources**, a permission of its own, off
  by default: what an agent searches for leaves the computer, and nobody can take it back. A change needs both. Listing
  the sources and the installed packages needs none. What a person has searched for, and what was found, is not told to an
  agent without Ask Package Sources. An agent cannot accept a license.
- **NUGET-044** (stage 1) — Account names, passwords and addresses with them in a source never appear in state, output
  or logs (AGENTS.md rule 56).
- **NUGET-070** (stage 1) — **What the window lists, in detail** (decision, 2026-12-29):
  - **Asking after typing.** Installed and Updates follow the search text at once, by the names of the packages. On Browse the sources are asked when
    the text has not changed for 300 milliseconds. The last 20 texts that were asked for are the earlier searches of the window.
  - **Several sources.** The results stand in the order of the sources, and within a source in its order; a package stands where it was found first. What the
    source with the highest version does not say, such as the downloads, comes from the others.
  - **Updates** has the top-level packages with a newer version, except those that the SDK brings (NUGET-036). A version before a release counts only
    with Include prerelease.
  - **The first version chosen** is the installed one on Installed, and the latest one on Browse and Updates. A version can be chosen that is not
    in the list, as long as it is one plain version.
  - **Nothing is selected** after another page was chosen. A package that is selected stays so when the list of its page changes.
  - **What nobody needs any more is cancelled**: a search when its text, the source or Include prerelease changes; the details when another package or version is
    selected; pictures that are out of view; everything when the tab closes.
  - **A host that says nothing** for 60 seconds, although it was asked, counts as hanging: it is ended, and NUGET-046 holds as when it stops by itself.
  - **The project**: when it is read again, as after a restore, the installed packages are listed again and their news is asked for again. The tab closes when
    the solution closes or no longer has the project, also under its old name.
- **NUGET-071** (stage 1) — **Commands** (decision, 2026-12-29). They act on the NuGet window that was in front last, except for the first, which takes the
  path of a project. *Sources* means that an agent needs Ask Package Sources, *Changes* that it needs Run Programs as well.

  | Command | Does | Needs |
  |---|---|---|
  | `packages.manage` | opens the window of a project | none |
  | `packages.manage-solution` | opens the window of the solution (NUGET-093) | none |
  | `packages.show-page` | shows Browse, Installed or Updates, and Consolidate in the window of the solution | Sources for Browse |
  | `packages.check-project`, `packages.check-all-projects` | check boxes of the table of projects (NUGET-096) | none |
  | `packages.search`, `packages.include-prerelease`, `packages.choose-source`, `packages.refresh`, `packages.load-more` | as they say | Sources |
  | `packages.show-rows` | says which rows are in view, whose pictures are then loaded | none |
  | `packages.toggle-group`, `packages.toggle-options` | folds and unfolds | none |
  | `packages.toggle-preview` | switches the preview on or off (NUGET-034) | Changes |
  | `packages.select-package` | selects a package | Sources, unless the package is installed |
  | `packages.choose-version` | chooses a version of the selected package | Sources |
  | `packages.show-details` | shows the README, the details or the text of the license | none |
  | `packages.check-update`, `packages.check-all-updates` | check boxes of Updates | Sources |
  | `packages.install`, `packages.update`, `packages.uninstall`, `packages.update-checked` | change packages (NUGET-030, NUGET-090) | Changes |
  | `packages.cancel-change` | cancels the change of this window (NUGET-056) | none, like `packages.cancel-restore` |
  | `packages.focus-search` | goes to the search box, Ctrl+L while the keyboard is in the window | none |
  | `packages.move-splitter` | divides the width between the list and the details | none |
  | `packages.open-link` | opens a page of the web in the browser | Run Programs |
  | `packages.hide-license-note` | hides the note of NUGET-009 for good | none |

  Without these arguments the commands act on the selected package and the version chosen for it. A named package has to be installed, found by the
  search or selected; any other is refused, and so is what is not one plain version.

  The buttons of the window give `packages.install` and `packages.update` the arguments `package` and `version`, and `packages.uninstall` the
  argument `package`.

- **NUGET-092** (stage 1) — **Uninstalling before the packages are known** (decision, 2026-12-29). `packages.uninstall` with a named package in a window
  that has just opened, and does not know yet which packages are installed, waits until it does. When it cannot be done then, the status bar says why. When
  the window is closed meanwhile, nothing is uninstalled. Remove in the Solution Explorer relies on this (REFS-023).

- **NUGET-072** (stage 1) — **What an agent without Ask Package Sources gets** (decision, 2026-12-29): the project, the page, the sources and all installed
  packages, whatever a person has searched for. Of the selected package it gets the name and what this computer knows, if it is installed and was selected on
  Installed. Everything else is replaced by the sentence that names the permission. Its commands ask only this computer. When a person goes on in the
  window, the sources are asked for them.

**What the window shows, in detail** (decisions, 2026-12-29, where nothing else is said)

- **NUGET-080** (stage 1) — **Texts of strangers.** Names, descriptions, authors, messages and READMEs are written by anybody. The window shows each
  control character and each character that turns the direction of writing as U+FFFD, so that no text can look like another or reach out of its place.
  What stands in one line is cut off at the end of its room. A link shows the address that it opens when the pointer rests on it. Only whole
  addresses with `http` or `https` are links; any other is plain text.
- **NUGET-081** (stage 1) — **The README** is drawn by Rustide itself from these parts of Markdown: headings, paragraphs, lists, quotations, code in lines
  and in blocks, tables, lines across, bold, italic and links, also those by reference and bare addresses. Of a picture only its
  description is shown, and no picture is loaded, whatever its address. HTML does nothing: its tags and comments are left out and its text stays. What
  is broken is shown as text. It is read in the background, and only what is in view is laid out. A license that comes as a text is shown as it is,
  without any Markdown.
- **NUGET-082** (stage 1) — **Pictures of packages** that are more than 1,024 pixels wide or tall, or do not say how large they are, are not drawn: a small
  file can unpack to a very large picture. The common icon stays in their place.
- **NUGET-083** (stage 1) — **The note about licenses** (NUGET-009) stands below the list until its check box is ticked. The setting
  `packages.show-license-note`, on by default, brings it back.
- **NUGET-084** (stage 1) — **What went wrong with a source** stands above the list, one line for each source with its name, and the rest of the list stays usable
  (NUGET-038). What makes the whole list impossible stands in its place.
- **NUGET-085** (stage 1) — **The keyboard in the list**: Up and Down select the package before or after, Page Up and Page Down one that is a page
  further, Home and End the first and the last. Headings of groups are passed over. Tab goes from the search box to the list, to the version and to the
  text below, and Shift+Tab back.
- **NUGET-086** (stage 1) — **Which buttons a row has** follows what can be done (NUGET-036, NUGET-057): a top-level package can be removed, and updated when
  there is an update; a transitive one, or one that is not installed, can be installed; one that the SDK brings, or that only some frameworks
  reference, has none, and a bold line says why. A package whose version is central, or that is named by a range of versions, has the same buttons as any other
  (observed 2026-12-29).
- **NUGET-087** (stage 1) — **The package to use instead** of a deprecated one is a link that shows Browse with a search for its name.
- **NUGET-088** (stage 1) — **Downloads in short form** have at most three digits that count, cut off and not rounded: 999, 12.3K, 187M, 1.32B. The details
  show the whole number.
- **NUGET-089** (stage 1) — **Which rows are in view** the window finds out itself while it is drawn and loads their pictures on behalf of whoever used the
  window last: drawing it never counts as a person who goes on (NUGET-072).

**The window of the solution, in detail** (decisions, 2026-12-30, where nothing else is said)

- **NUGET-093** (stage 2) — **Opening it.** The command `packages.manage-solution` opens the one window of the solution, or brings it to the front. It stands
  in the context menu of the solution (SECTX-010), as the only row of Tools > NuGet Package Manager, and in the Project menu, where it is dimmed without a
  solution. The window stands beside those of the projects, stays while the solution is open, and has no color of a project.
- **NUGET-094** (stage 2) — **What its lists hold.** Browse, Installed and Updates have each package once, whatever number of projects use it.
  - The row shows the highest version in use, as a top-level package if a project names it itself, and otherwise as a transitive one (observed 2026-12-29 for
    the version). A package can be changed as long as one of its projects can change it.
  - Updates has a package when one of the projects that name it has a lower version than the latest one. Update Checked updates it in each of these.
  - The rows have no buttons to install, update or remove (observed 2026-12-29): the projects are chosen at the right.
  - What is new about a package is asked for the version that the row shows.
  - A project that is still being loaded is waited for. One whose packages cannot be read is named in a line above the list, and the others are listed.
    Only when none can be read does the reason stand in the place of the list.
- **NUGET-095** (stage 2) — **Consolidate** is the fourth page and only in this window. It lists the packages of which projects that name them themselves, or
  get them through others, use different versions, as long as at least one names the package itself. The number of these packages stands at the name of the page, and nothing when there are none. The
  version chosen at first is the highest one in use.
- **NUGET-096** (stage 2) — **The table of projects** has every project of the solution whose packages are known, in the order of their names, and scrolls.
  - The columns Version, Installed and Package Level are empty for a project without the package.
  - Which projects are checked at first depends on the page: on Consolidate all that name the package themselves (observed 2026-12-29), on Updates those that name it
    in a lower version than the latest, on the others none (observed 2026-12-29). Selecting another package or page begins anew.
  - The check box in the heading checks all projects, or none if all are checked.
  - "Installed:" has the version in use, or says that there are several.
- **NUGET-097** (stage 2) — **What the buttons do.** Install brings the chosen version to each checked project: the package is installed where the project does
  not name it, and updated where it does in another version. A checked project that has that version already is left as it is. Uninstall takes the
  package out of each checked project that names it itself. A button is disabled when it would change no project. If one of the checked projects
  cannot be changed, such as for a condition (NUGET-057), nothing is, and the message names the project.
- **NUGET-098** (stage 2) — **One change for all projects.** It is tried out for each project, with the changes of the other projects it builds on in place. There is one
  preview, with the changes under the name of each project, one question about the licenses, in which each package stands once, one restore and
  one message at the end. The files of all projects and their central files are written, or none: if one cannot be written, or the restore fails, each file that was
  written gets its former text back (NUGET-055). A central file that several of the projects follow is changed once.
- **NUGET-099** (stage 2) — **When the solution changes meanwhile.** A project that is added, changed or removed is followed in the lists without asking for the packages
  of the others again. If a project of a running change is removed from the solution before the files are written, nothing is written, and the
  message names it. What a change does in each project is worked out (NUGET-102) for the solution as it is once the change has its turn. If the solution changes while that is
  going on, it is worked out again. The checked projects, the package and the version are those of the moment of the click.
- **NUGET-100** (stage 2) — **For agents** the permissions are those of the window of a project. An agent may not change a project, or a central file, outside of
  the folders that it may use: if one of the checked projects is there, the whole change is refused before anything begins. The states name such a project only by its name,
  without its path and its packages: a package that such a project has is there without its version, and without its name when no other project has it.
  - An agent that selects a package which only such a project has, or checks its update, or checks such a project by its path, gets the same answer as for one that
    does not exist.
  - An agent may change a central file inside of its folders although an unchecked project outside follows it, as it may edit that file as text. Nothing
    outside is written for it, and the restore leaves the projects outside alone, except for one that a project inside needs, without which that could not be restored.
    The projects outside are neither named nor counted to the agent. The next restore for a person, or the next build, restores them too.
  - What a person changes in such a project is not told to an agent: neither the lines of the preview about it, nor the message, nor the output "Package Manager" until
    the solution is closed. The Error List, which every agent reads, says only that the output says why. An agent cannot apply such a change.
- **NUGET-101** (stage 2) — **State and commands of this window.** `packages.window` has `isSolution`, which is `true` here, where `project` is `null`, `consolidateCount`, and
  `checkedProjectCount`. `packages.projects` has the table of the selected package: for each project `name`, `path`, `isChecked`, `version`, `installed` and `level`, and
  `projectCount`. It is long and read in parts (LONGSTATE-011). `packages.window` also has `projectTroubles`, the projects whose packages cannot be read. `packages.check-project`
  and `packages.check-all-projects` change the check boxes. In this window `packages.install`, `packages.update` and `packages.uninstall` act on the checked
  projects of the selected package; one that names another package is refused.
- **NUGET-102** (stage 2) — **Speed.** Reading, bringing together and comparing the packages of the projects happens in the background, for at most eight projects at a time.
  Only the rows in view are drawn, in the list and in the table. Whether the buttons below the table can do something is found out when the packages, the checks, the
  selected package or its version change, and not with each frame.
  - Working out what a change does in each project, and which other projects a central version reaches, happens in the background too, also in the window of one project.
    From the click on the window counts as changing (NUGET-090), so that a second click does nothing. While the change is worked out its step is `preparing` and the
    status bar says that it is being prepared. It can be cancelled then, which changes nothing.
  - What cannot be done is still refused at once (NUGET-090, NUGET-100). Only what shows when it is worked out ends the change with a message.

### How it works
All of this is decided (2026-12-29). The messages are defined in `crates/rustide-host-protocol`, with the meaning of
each field.

**Who does what**

- **NUGET-045** (stage 1) — **Three parts, each with what it does already elsewhere:**

  | Part | Does | Why it |
  |---|---|---|
  | A language host for packages, started as `Rustide.Host.dll packages` | asks the sources, reads what is installed, and tries a change out | a source that hangs, or an answer that breaks NuGet's library, never touches the language services or a build. It is the same program and the same way of starting, asking and ending as for builds, tests and new projects |
  | The frontend | writes the project file | it writes references to projects too, with the same checks for links, agents, encoding and what has changed meanwhile |
  | The restore of [restore-on-open.md](restore-on-open.md) | brings the packages, with its output, errors, status bar and cancelling | there is one way of restoring |

- **NUGET-046** (stage 1) — **The host for packages** takes many requests, unlike the hosts for builds and new projects,
  because a search follows every pause in typing and a new process for each would cost more than the answer.
  - It works on up to eight requests at the same time; the others wait in their order. It does not answer a request of
    another kind, except for a line on standard error.
  - The existing `cancelRequestNotification` cancels a request, also a waiting one. The answer is `cancelled`, comes at
    once whatever the source does, and is the last thing said about the request.
  - It starts when a NuGet window first needs it, is shared by all of them, and ends when the last one closes, when the
    solution closes and when Rustide exits: when its input is closed it ends everything, waits for no source, and
    exits with code 0. Whatever it has started is ended with it.
  - When it stops by itself, what was asked has failed, the window says so, and the next request starts a new one.
- **NUGET-047** (stage 1) — **One request asks one source.** For "All" the frontend asks each source that is switched
  on with a request of its own and shows what each says as it comes. So a slow source delays nobody and one that fails
  hides nothing (NUGET-038). A package that several sources have is one row, with the highest version.
- **NUGET-048** (stage 1) — **A source has a limited time.** Each request that asks a source carries the longest time
  that it may take, with all attempts; Rustide gives 15 seconds. After that the answer is a failure with the reason
  `timedOut`. Trying a change out and restoring have no such limit as a whole, since a large package may take long. NuGet's
  own limits for a source that is silent hold there, and Cancel works at any moment.
- **NUGET-049** (stage 1) — **NuGet's library is that of the .NET SDK** that the solution's folder chooses, as with MSBuild
  and the kinds of projects. It is not shipped: a second version beside the one that MSBuild loads would disturb it, and what
  is tried out has to behave like the restore that follows. Without an SDK the answer is `noSdk`. One that a folder brings
  along is not used (NEWPROJ-114), because searching must not run what lies in a solution: `sdkBroughtAlong`. The window
  shows both in place of the list.

**What is read**

- **NUGET-050** (stage 1) — **The installed packages** are read from what the last restore wrote about the project
  (`project.assets.json`) and from the packages on this computer. No project is evaluated, no program runs and no source is
  asked for it. When the project was never restored the answer is `notRestored`, and the window shows the packages that the
  evaluated project names, as top-level ones.
- **NUGET-051** (stage 1) — **What is new about them** is asked afterwards, for at most 100 packages in a request, those in
  view first: the latest stable version, the latest one of all, and whether the installed version is deprecated or
  vulnerable. A package that a source does not know, or could not be asked about, takes nothing away from the others.
- **NUGET-052** (stage 1) — **Pictures and texts** are asked for one by one, only for what is in view. The host looks at the
  packages on this computer first, and at the source only when it is named in the request.
  - From a source it loads them only from the server of the source or one that the source's own index names, over a
    connection that is no less safe than the source's, and follows no redirection to another place. An address
    that the author of a package has chosen is never loaded.
  - A picture is a PNG or a JPEG file by its contents, whatever its name says. Any other counts as none.

**Changing**

- **NUGET-053** (stage 1) — **A change has four steps**, and the first that fails ends it:
  1. **Is it a simple case?** The frontend looks at the text of the project file, and the host at what the last restore
     knew (NUGET-057). If the packages were not restored yet, or RESTORE-003 says that they are out of date, they are restored
     first.
  2. **It is tried out.** The host has NuGet work out the packages with the change, from the notes of the last restore
     (`<project file>.nuget.dgspec.json`), with the same library, sources and rules as a restore. New packages are
     downloaded to the package folder, as by a restore. Nothing is written into the project or the folder of its notes, and
     no build, no target and no script of a package runs. What does not fit, such as a framework or a version, shows here.
  3. **The preview and the licenses.** If the preview is switched on, it goes on only with Apply (NUGET-034). The answer also names the packages that come
     new, or in another version, and want their license accepted. Only when the user has accepted (NUGET-033) does it go on.
  4. **The project file is written, and the packages are restored.**
- **NUGET-054** (stage 1) — **The frontend writes the project file** once for all packages of a change, in one piece. A new
  reference stands with the other package references, in the order of their names if they are in it, otherwise as the last;
  without any, in a new `ItemGroup` of its own. Everything else in the file stays as it is. If the versions in the files have changed since they were
  checked, so that the change would lead to something else than was shown, nothing is written, and the message says so.
- **NUGET-055** (stage 1) — **If the restore fails or is cancelled, the project file gets its former text back**, byte for
  byte. Afterwards the packages are restored once more (RESTORE-045), since a failed restore leaves notes about the change.
  If something else has changed the file meanwhile, it is left alone, and the output says that the reference is still in it.
  When Rustide itself ends between writing and restoring, the reference stays, as if written by hand; the next
  opening restores it.
- **NUGET-056** (stage 1) — **Cancelling** a change before the file is written changes nothing. During the restore it cancels
  the restore, and NUGET-055 holds.
- **NUGET-057** (stage 1) — **Only the simple case is changed**: one `PackageReference` in the project file itself, with
  one version or range of its own or a central one, without a condition. Everything else is recognized before anything is written, is said in our own
  words, and changes nothing:

  | Case | Known by | Stage 1 |
  |---|---|---|
  | Central package versions | evaluating the project: it names its central file | works, see below |
  | A range or a floating version, such as `[1.0,2.0)` or `1.*` | the text: frontend | works: an update puts one plain version in place of the range (observed 2026-12-29), and the preview says so |
  | Several target frameworks | the notes: host | a reference without a condition is for all of them: works, and is tried out for each |
  | A package that only some of them reference | the notes: host, `someFrameworks` | update and uninstall are refused |
  | A condition on the reference, on its group or around it | the text: frontend | update and uninstall are refused |
  | The version is a property or an `Update` entry, or the package is referenced twice; `VersionOverride` without central versions | the text: frontend | the same |
  | The reference is in an imported file, such as `Directory.Build.props` | the project file does not name it: frontend | the same |
  | A package of the SDK (NUGET-036) | the notes: host, `fromSdk` | the same |
  | `packages.config` | the file, or no package references in the notes: `notSupported` | read-only |

  **Central versions** (observed 2026-12-29; the cases that were not tried are decisions of 2026-12-30). The central file is the one that evaluating the
  project names, usually `Directory.Packages.props` in a folder above it.

  - **Update** changes the version in the central file and leaves the project file alone. It holds for every project that follows the file.
  - **Install** adds a `PackageVersion` with the version to the central file, placed as NUGET-054 says, and a `PackageReference` without a version to the
    project. If the central file names the package already, its version stays there, also when another one was chosen: only the reference is added, and the
    preview and the message at the end say which version counts.
  - **Uninstall** takes the reference out of the project and leaves the central version where it is.
  - **`VersionOverride`**: a project that has its own version for the package gets the new one there, and nothing central changes.
  - The entry in the central file has to be as simple as a reference: one, without a condition, whose version is no property. Otherwise update and install
    are refused with the reason. A range there is replaced like one in a project.
  - A central file with unsaved changes is not written (NUGET-090), and one outside of the solution's folder is refused to an agent like any other file there
    (AGENTS.md rule 63).
  - The central file is written before the project file. If the second cannot be written, or the restore fails, each file that was written gets its former text
    back (NUGET-055).

- **NUGET-058** (stage 1) — **One change at a time** in a solution. While a build or a restore runs, a change waits for its
  end, and a build that is started during a change waits as for a restore (RESTORE-020). Between the steps nothing else
  restores the solution.
- **NUGET-067** (stage 1) — **For an agent** the permissions of NUGET-043, and Open Solutions where RESTORE-048 asks for it, are
  looked at before trying out, before writing and before restoring (MCPOPTIONS-041). Without them the change ends there,
  and NUGET-055 holds for a file that is already written. If a license has to be accepted, an agent's change ends
  with a message that names the packages.
- **NUGET-090** (stage 1) — **Changing in detail** (decision, 2026-12-29):
  - **What is changed.** Install takes the selected package in the chosen version, unless the project file names it already; a transitive package can be
    installed. Update takes the selected top-level package to the chosen version, which may also be a lower one. Uninstall takes the selected top-level
    package. Update Checked takes every checked update, all of them in one change, at most 100. What cannot be done is refused at once, and nothing begins.
  - **While it runs**, from the moment it begins to wait, the commands of this window are refused, except `packages.cancel-change` and
    `packages.show-rows`, which only tells what is in view. Other NuGet windows stay usable, and a change that is started in one of them waits (NUGET-058).
  - **Unsaved edits.** A project file that is open with unsaved changes is not written: the change is refused, at once or right before writing, and says so.
  - **Restoring is switched off** (OPTNUGET-001): nothing begins, because the project would name packages that are not there.
  - **Closing the tab** cancels a change whose file is not written yet. After that it goes on to its end, so that NUGET-055 holds. Closing the solution ends
    it like exiting: a reference that is written stays.
  - **An agent's writing meanwhile** is not restored with a person's change (RESTORE-045). The change ends then as when its restore fails.
  - **Output "Package Manager"** can name what a person has found, so an agent reads it only with Ask Package Sources. So it is with the status bar. In the
    Error List, which every agent reads, an installation that has failed before the file was written is told without the name of the package.
  - **The license dialog** (NUGET-033) opens the license in the browser when its link is clicked.
    A license that is a text in the package has no address; the window shows it on the page License of the details.
- **NUGET-091** (stage 1) — **State.** `packages.window` has `isChanging`, which every agent reads, and `change`, which needs Ask Package Sources: the `step` of
  the change that runs (`waiting`, `preparing`, `trying-out`, `previewing`, `asking-about-licenses`, `writing`, `restoring` or `taking-back`), or the `result` of the last
  one (`succeeded`, `failed` or `canceled`) with its `message` (decision, 2026-12-29).

**Sources and secrets**

- **NUGET-059** (stage 1) — **An account and a password that the NuGet configuration files hold** for a source are used by
  NuGet for that source alone, as in a restore. Rustide neither asks for one nor keeps one. A source that wants another is
  a failure with the reason `needsSigningIn`.
- **NUGET-060** (stage 1) — **Credential providers are programs**, so searching and reading never start one: the host gives
  NuGet no service for credentials, and leaves out those parts of its library that start plug-ins. Trying a change out and
  restoring may start them, as every restore does, without a question to the user.
- **NUGET-061** (stage 1) — **What leaves the host about a source** is its name, and for a server only the scheme, the
  host and the port. The rest of the address can hold a key, so it is never told. If the name itself is an address,
  it is shortened in the same way. In every message and every line of output the host replaces the address of each source by
  its name and leaves out accounts and passwords. A link with an account in it, or one that is neither `http` nor `https`,
  counts as none.
- **NUGET-062** (stage 1) — **What asking sends out.** Every request tells the source this computer's network address and
  NuGet's own name and version, and its account if it has one. Besides that:

  | Request | Sends |
  |---|---|
  | Search | the text, as typed, and whether prerelease versions count |
  | What is new about the installed packages | their names, not their versions |
  | Versions, details, README, picture | the name, and mostly the version |
  | Trying out, restoring | names and versions of all packages that are not on this computer |

  Nothing about the solution, its files or the user is sent. If the configuration maps packages to sources, a source is only
  asked about names that are mapped to it (`notMapped`), so that names of private packages stay private.

- **NUGET-068** (stage 1) — **Sources in detail** (decision, 2026-12-29):
  - **Failures.** A server that answers with an error, such as 404 or 500 for its index, is `invalidAnswer`; a connection that cannot be made or
    breaks off is `unreachable`. If no package of a check could be asked about, the whole check is `failed`, with the reason of the first; that
    includes `notMapped`. A package on this computer that cannot be read is `failed` when it is described. A source that offers no texts or
    pictures has none: `missing`.
  - **Mapped sources can be searched**, since a search text is no name of a package. Results that are mapped to other sources only are left out, because they
    could not be installed from here; `mayHaveMore` and the counting of parts follow what the source said.
  - **Redirections.** For its index, searches and versions NuGet may follow one to another place, never over a connection that is less safe. The
    account of the source goes to no other server than its own. NUGET-052 holds for texts and pictures.
  - **Headers.** NuGet's library also tells the operating system, the language of its messages and a random number for the process. That is allowed;
    nothing of it names the user or the solution.
  - **Always fresh.** The host asks the source each time and uses no answers that NuGet has kept on the disk. The window keeps what it was told while it
    is open, and asks again with Refresh and after a change.
  - **Names of sources are unique**: if two are the same after shortening (NUGET-061), the later ones get " (2)", " (3)" and so on. Control and
    bidirectional characters in the name of a source are shown and taken as U+FFFD.
  - **Packages and owners** with such characters in their names, or whose name NuGet does not allow, are left out. In descriptions, authors
    and messages these characters stay in the message; the window shows them harmlessly, as the other lists do.
  - **Owners, downloads and the reserved name** may be missing in the details, when only a search knows them. The window then shows what the row says.

- **NUGET-069** (stage 1) — **Trying out in detail** (decision, 2026-12-29):
  - **Effects** are changes of versions only. A package that keeps its version is none, also when it becomes top-level or stays as a transitive one
    after uninstalling; the latter is among those still needed.
  - **The version asked for has to exist.** NuGet would take the next higher one and only warn. For a package that the change names, that is `failed`,
    because the project file would then name a version that is not used. For the others it is as in any restore.
  - **A package that only some frameworks reference, or in different versions**, is the obstacle `someFrameworks`, also for installing it. An obstacle is
    said before `alreadyInstalled`.
  - **A version in a request is one plain version.** A range or a floating one is `failed`, before anything is asked.
  - **Central versions** (decision, 2026-12-30). An update is tried out with the new version also for the other projects that follow the central file, which the
    request names in `centralProjectPaths`, as far as this project builds on them; otherwise their old version would stand against it. An installation of
    a package that the central file names is tried out with the version there.
  - **Several projects at once** (decision, 2026-12-30). One request tries out one project. The changes that other projects get in the same change stand in
    `otherProjects`, as far as this one builds on these projects, and count as made. A project there that the notes of this one do not know changes nothing.
  - **The configuration files count as they are now**, not as they were at the last restore, because the restore afterwards reads them too.
  - **Trouble with a source** ends as `source` with its trouble, as for the other requests, not as `failed`.
  - **A project with a `packages.config`** is `notSupported`, whether it was restored or not.
  - **How much a package unpacks to** has no limit of ours: the restore afterwards has none either. NuGet's own checks of paths and signatures hold.

**Messages**

- **NUGET-063** (stage 1) — **The requests**, each answered by one response with the same name:

  | Request | Asks a source | Successful outcome |
  |---|---|---|
  | `listPackageSourcesRequest` | no | `listed`: the sources in their order, also those that are switched off |
  | `listPackageFilesRequest` | no | `listed`: the paths of the NuGet configuration files that count, the highest priority first, each with whether it is for the whole computer (OPTNUGET-012) |
  | `searchPackagesRequest` | yes | `found`: a part of the results and whether there may be more; an empty text finds the most used ones |
  | `listInstalledPackagesRequest` | no | `listed`, or `notRestored` |
  | `checkPackagesRequest` | yes | `checked`: one entry for each package asked about, in the same order |
  | `listPackageVersionsRequest` | yes | `listed`: newest first, without those that the author has hidden; or `notFound` |
  | `describePackageRequest` | if it names one | `described`, or `notFound` |
  | `readPackageTextRequest` | if it names one | `read`: the README or the license as text; or `missing` |
  | `readPackageIconRequest` | if it names one | `read`: the picture in Base64; or `missing` |
  | `preparePackageChangeRequest` | yes, all that a restore asks | `prepared`: what changes, the licenses to accept, and which packages need one that is uninstalled; or `refused` |

  Every one can also end as `cancelled` or as `failed`, whose `failure` says why. While a change is tried out, NuGet's words
  come as `buildOutputNotification`s, with the pace of `buildOutputTakenNotification`, as in a build. The paths of the project
  and of its notes come from the frontend, which knows them from evaluating. The version of the protocol is 30, which
  the messages about the properties of a project, the parameters of a call and the list of all declarations came with too;
  `listPackageFilesRequest` came with version 33. With version 36 evaluating a project says which central file it follows (`centralVersionsFile`),
  `preparePackageChangeRequest` has `centralProjectPaths` and `otherProjects`, and central versions and ranges are no obstacles any more.
- **NUGET-064** (stage 1) — **What is refused**, before anything is asked or downloaded: `notRestored`; `notSupported`, a project
  without package references; `obstacle`, with the package and the case of NUGET-057; `notInstalled`, to update or uninstall
  something that is not a top-level package; `alreadyInstalled`, to install one that is. A transitive package can be installed
  (NUGET-021).
- **NUGET-065** (stage 1) — **Limits**, in characters (Unicode code points) and in entries:

  | What | At most |
  |---|---|
  | a name: of a package, source, owner or framework; a version or range; a date | 256 characters |
  | the text of a search | 1,024 characters |
  | the description in a row, and the authors | 512 characters |
  | the description in the details; a message; a line of output | 4,096 characters |
  | an address; the expression of a license | 2,048 characters |
  | a path | 32,767 characters |
  | a README or a license as text | 262,144 characters |
  | a picture | 1,048,576 bytes, before Base64 |
  | sources; configuration files | 256 of each |
  | results in a part; packages in a check; packages in a change | 100 of each |
  | results that a search can leave out before a part | 10,000 |
  | installed packages; packages that a change affects | 10,000 of each |
  | versions of a package | 5,000 |
  | owners; vulnerabilities; reasons of a deprecation; packages named as needing another | 32 of each |
  | other projects in a change, and projects that follow the same central file | 10,000 of each |
  | frameworks | 100 |
  | dependencies of a version, for all frameworks together | 1,000 |
  | the time for asking a source | 100,000 milliseconds |

  The host cuts descriptions, authors, messages, lines and texts that are longer, and ends them with "…" within the limit; a README
  or license that was cut says so. It never cuts anything that names something: an entry with such a name is left out. Of
  too many entries the first ones stay, and the answer says how many are missing where the window needs to know. A change with
  more effects than allowed fails. Both sides reject a message past a limit as no message.
- **NUGET-066** (stage 1) — **What the frontend does not trust.** Besides the limits it rejects an answer with an address that
  holds an account or is neither `http` nor `https`, a place of a server with more than scheme, host and port, a picture that is
  no Base64, and an effect that says neither a version before nor one after. It ignores answers to requests it has not sent, or
  has cancelled. Texts of packages are shown as text; a README follows NUGET-027.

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
| List and details | 65% of the width for the list, 4 px between them | capture, approximate |
| Headings of the groups | 22 px high, 22 px of room above the first | capture, approximate |
| Second version of a row | 25 px below the first; both end 30 px before the scroll bar | capture, approximate |
| Line above the updates | 40 px high | capture, approximate |
| Insets of the details | 24 px at the left and right; labels 94 px wide | capture, approximate |
| Table of projects | rows 20 px; the table 451 × 168 px | capture |
| Dialog of the preview | 484 × 491 px with its title bar of 30 px | capture |
| Dialog of the licenses | 436 × 443 px with its frame | capture |
| Buttons of both dialogs | 86 × 24 px, 6 px apart | capture |

## Edge cases

- **Central package versions** (a `Directory.Packages.props` file): versions are changed there, as NUGET-057 says.
- **A project of the old format** with `packages.config`: shown read-only until a later stage (decision).
- **The project is unloaded or the solution is closed**: the tab closes (inferred).
- **Two windows change packages at the same time**: the second change waits until the first is done (decision).

## Out of scope

- A console for package commands.
- Making and publishing packages.
- Sources that need signing in.

## Open questions

1. How does the window look with central package versions?
   **Observed 2026-12-29** (100% display scale, dark theme; a solution of our own with `Directory.Packages.props`, three
   projects that follow it and one that does not; captures in `plan/inspiration/observer-2026-12-29/`): **like any
   other, and everything can be changed in it.** Nothing in the window of a project or of the solution says that the
   versions are central.
   - **The window of a project** shows the central version as the installed one, offers all versions, and has Uninstall
     and Update as usual (2026-12-29-22-59-41.png). In the window of the solution the columns Version and Installed both
     show the central version (2026-12-29-23-06-40.png).
   - **Update** in the window of one project wrote the new version into `Directory.Packages.props` and left the project
     file alone. So the version changed for all projects that follow the file: three were restored
     (2026-12-29-23-01-05.png), and the window of the solution showed the new version for another one too
     (2026-12-29-23-06-40.png).
   - **Install** of a package that the central file did not name added a `PackageVersion` with the version there, in the
     order of the names, and a `PackageReference` without a version to the project.
   - **Uninstall** took the reference out of the project and left the central version where it was.
   - **How the files are written:** the central file was on the disk at once, the project file only after Save All
     (compare NUGET-032). The first change also took the empty lines out of the central file.
   - *Taken over into NUGET-057 and NUGET-086,* which refused a change here until 2026-12-30.
   - Not tried: `VersionOverride`, and installing a package that the central file names already. NUGET-057 decides both.
2. The dialogs for the license and for the preview: the look of both. Our package asked for neither.
   **Observed 2026-12-29.** With both, the preview comes first and the license second. Both dialogs have a white title
   bar with a close cross, a body of #1F1F1F, buttons of 86 × 24 px (#3D3D3D, 6 px apart), and are in the middle of the
   main window. While one is open the window behind is dimmed. **Esc does nothing in either of them.**
   - **The preview** ("Preview Changes", 484 × 491 px with its title bar of 30 px; 2026-12-29-23-00-09.png,
     2026-12-29-23-01-53.png) came for an update and for an installation after "Show preview window" had been switched
     on.
     - A line says that the solution is about to be changed; at its right is Copy (not tried). Below is a box with a
       scroll bar: the name of the project in large text, then a bold heading, "Updates:" or "Installing:", and a line
       for each package, `Name.1.0.0 -> Name.1.1.0` or `Name.1.0.0`. Packages that come along are listed like the chosen
       one, all in the order of their names.
     - At the bottom are the check box "Don't show this again", Apply and Cancel. *Taken over into NUGET-034.*
     - The check box **was ticked each time** the dialog came, but the preview stayed switched on after Cancel and after
       Apply. Unticking it was not tried.
     - Apply has the keyboard at first: Enter applied the change. Tab goes to Cancel and, after two stops that show no
       mark, to the check box. Cancel changes no file.
     - The packages had been downloaded before the dialog came, as the output said.
   - **The license dialog** ("License Acceptance", 436 × 443 px with its frame; 2026-12-29-23-02-40.png) says that these
     packages want their license accepted. A box with a scroll bar lists each with its name in bold, "Author(s):" and
     the authors, and below that the license as a link, by its short name such as MIT. It lists the packages that come
     along too, but only those that ask for it. No version is shown. Below are a sentence on
     what accepting means, and I Accept and I Decline.
     - The keyboard is probably on I Accept at first: the first Tab went to I Decline and the next ones through the
       links (2026-12-29-23-03-06.png, 2026-12-29-23-03-10.png). *NUGET-033 differs on purpose:* I Decline is chosen at
       first. Enter was not tried.
     - I Decline changed no file, and the details still showed the package, with Install (agrees with NUGET-033).
3. What does the Version column show for a project that names a range of versions?
   **Observed 2026-12-29,** with `[13.0.1,14.0.0)` and `3.*`: **the text of the project file.** The column Installed
   shows the version in use, 13.0.1 and 3.1.1.
   - **The column is 60 px wide** and cuts the range off without a mark, as `[13.0.1,14` (2026-12-29-23-06-40.png,
     2026-12-29-23-06-46.png). "Versions:" counts the versions in use, not the ranges: `3.1.1` and `3.*` count as one.
   - **In the window of the project** "Installed:" and the row in the list show the version in use, and "Version:" the
     range, with Update disabled. The list of versions begins with the range, then come "Latest stable", a line and all
     versions; the version in use is bold among them (2026-12-29-23-04-50.png, 2026-12-29-23-05-11.png). With one plain
     version the list begins with that one in the same way (2026-12-29-22-59-52.png): *taken over into NUGET-022.*
     Versions known to be vulnerable say so in parentheses.
   - **The row has the blue arrow** when there is a newer version, inside the range (13.0.4) and outside it (4.4.2 for
     `3.*`), and Updates counts both.
   - **Update is possible** once another version is chosen. It wrote that one version, `13.0.3`, into the project file,
     and the range was gone. *Taken over into NUGET-057 and NUGET-086.*
   - **Consolidate,** empty until now (NUGET-016), listed the package that had two versions in use. All projects that
     name it themselves were ticked at first, the one that gets it through another package was not; "Installed:" says
     that there are several versions (2026-12-29-23-06-56.png).
4. Does an agent need a permission to ask a source? *Settled by NUGET-043.*
5. Does uninstalling fail if another package needs the package? *Settled by NUGET-035.*
