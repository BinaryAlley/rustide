# Solution Explorer context menus

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; revised 2026-12-24 from the observations of 2026-12-23 that the open questions hold
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/use-solution-explorer

## Summary

Right-clicking a node in Solution Explorer opens a context menu with the commands that apply to that kind of node:
building, adding items, renaming, deleting, copying paths, opening the folder on disk, and so on. This is how most
users start file and project operations. This spec records the structure of each menu seen: the items, their order,
the separators, submenus, shortcut text, icons and disabled items. The look and keyboard behavior of the menu control
itself is in `specs/shell/context-menu.md`. What each command does is specified with its feature; this spec only says
where it appears.

## How the menus are written below

Each menu is listed top to bottom. `---` is a separator line. `▸` means the item opens a submenu (drawn as a small
arrow at the right edge). Quoted text after the label is the shortcut text shown in the menu's shortcut column, for
example `Rename  "F2"`. `[icon: …]` names the item's icon (see Icons); items without it have no icon. `(disabled)` means the
item was drawn disabled in the capture. Items whose state depends on the node are explained in the requirements. In a line of
text a semicolon stands for a separator.

## Requirements

### General

- **SECTX-001** — Right-clicking a node opens that node's context menu at the pointer. While the menu is open, the node's
  row has the context-menu row look (see `tree.md`, SETREE-031). Shift+F10 and the menu key open the menu of the
  selected node, directly below its row (observed; CTXMENU-010).
- **SECTX-028** — **One node, one menu.** A right click on a row that is not selected selects that row alone, also when
  several others were selected (observed 2026-12-23), so what is chosen from the menu acts on the node it was opened on. On
  one of several selected rows, all stay selected and the menu is for all of them (observed 2026-12-23): SECTX-023, SECTX-024,
  SECTX-042, SECTX-043 and SECTX-046. Its items act on what is selected, so it closes when something else is selected while it is
  open, such as by an agent (decision, 2026-12-30).
- **SECTX-002** — The menu's items depend on the kind of node, as listed below. Short labels are as shown.
- **SECTX-025** — **Items that are left out.** Some items are there only in some situations; the requirements say which. All
  others stay, and are disabled when they cannot be used. The rules are those of the menu bar's menus (MENUBAR-052; decision):
  - A separator stands only between two items that are there: a menu never begins or ends with one and never has two next to
    each other.
  - The command of an item that a menu leaves out in some situation still exists (AGENTS.md rule 22). Run where it cannot do
    anything, it does nothing and fails with the reason; one that is not implemented says so.
  - The state `solution-explorer.tree` has the same items as the drawn menu: one that is left out is not in it.
  - Items of a vendor, a cloud service or an extension, or of a language or tool that Rustide does not have, are never there,
    also in submenus, and have no command (operator, 2026-12-18; decision, 2026-12-24). An item that a spec of ours plans is
    listed, and red until it is implemented (AGENTS.md rule 30).
- **SECTX-003** — **Collapse All Descendants** (shortcut text "Ctrl+Left Arrow", collapse icon) is in the menu of every
  node kind that can have children. It is enabled when the node is expanded and disabled when the node is collapsed
  (seen consistently in 15 captures). It collapses every node below the node, recursively (public documentation).
  *Revised (observed 2026-12-23):* a file that can have no children does not have it, not even disabled. A C# file always
  has it, since its code elements will be its children; any other file has it while files are nested under it (decision).
- **SECTX-004** — **Paste**, with shortcut text "Ctrl+V", is enabled while the clipboard holds files that can go to the node
  (FILEOP-122, FILEOP-129). *Revised (observed 2026-12-23):* otherwise it depends on the node:
  - A project of the .NET SDK style and a folder in one have no Paste then.
  - In all other menus that have it, it is there and disabled: the solution, a solution folder, a project of the older format, a
    project that is not loaded, **Dependencies** and its **Projects** group. So it is in a folder of a project of the older
    format (inferred).
  - A copied file of a project leaves it disabled on the solution (observed) and on a solution folder. There the product
    enables it, but nothing can be pasted between projects and the solution's structure in this version (FILEOP-129).
  - A file's menu never has it (observed).
- **SECTX-005** — **Scope to This** and **New Solution Explorer View** appear together, right after Collapse All
  Descendants, in the menu of every node kind in scope except the solution, whose menu has only New Solution Explorer
  View. New Solution
  Explorer View opens another Solution Explorer window whose root is the node; it can be docked or floated like any
  tool window (public documentation).
- **SECTX-006** — Shortcut text shown in the menus: Build Solution "F6", Collapse All Descendants "Ctrl+Left Arrow",
  Cut "Ctrl+X", Copy "Ctrl+C", Paste "Ctrl+V", Remove "Del", Delete "Del", Rename "F2", Properties "Alt+Enter", Navigate to
  Project "F12" (the last observed 2026-12-23). F12 has this meaning only while the tree has the focus (decision).
- **SECTX-007** — Nodes that belong to a project on disk (project folders and files) offer **Delete**. Nodes that only
  exist in the solution or project structure (solution folders, projects) offer **Remove** instead. Both show "Del"
  and the red cross icon.
- **SECTX-026** — **Run Tests and Debug Tests** are there only where there are tests (observed 2026-12-23): in the menu of the
  solution and of every project while a loaded project of the solution is a test project, and in that of a C# file while its
  project is one. **Show in Test Explorer** comes and goes with them (decision).
- **SECTX-027** — **The submenus** (observed 2026-12-23, except where marked):

  | Submenu | On | Items |
  |---|---|---|
  | Add ▸ | the solution, solution folders, projects, folders | FILEOP-200 |
  | File Nesting ▸ | a project | Add Project Settings (icon: a green plus) |
  | File Nesting ▸ | the solution | Add Solution Settings (icon: a green plus; observed 2026-12-28) |
  | Build Dependencies ▸ | a project | Project Dependencies..., Project Build Order... |
  | Debug ▸ | a project | Start New Instance (icon: start), Start Without Debugging (icon: start without debugging), Step Into New Instance (icon: step into) |
  | View ▸ | a web project | View in Browser, with the default browser's name in parentheses once it works |
  | Analyze and Code Cleanup ▸, Code Cleanup ▸ | as listed | none yet, so they are red: not observed |
  | Git ▸ | as listed | GITLINK-025 |

### Solution

- **SECTX-009** — **Modernize is left out** of the solution's and the projects' menus, where the capture shows it after
  Analyze and Code Cleanup and after Publish... (operator, 2026-12-18). It starts a coding agent of Microsoft that needs
  a subscription (public documentation:
  https://learn.microsoft.com/en-us/dotnet/core/porting/github-copilot-app-modernization/overview, updated 2026-12-10);
  agents work with Rustide through MCP. **Configure Application Insights...**, which the capture shows after it in a web
  project's menu, is left out too: it sets up a monitoring service of Microsoft's cloud (operator, 2026-12-18).
  By the last rule of SECTX-025 these are left out as well (decision, 2026-12-24): **Overview** and **Manage Client-Side
  Libraries...** of a web project, **Task Runner Explorer** and **Configure External Tools...**, **Build Docker Image**,
  **Calculate Code Metrics** of several projects, and the entry for the interactive window of a project of the older format.
  *Revised (2026-12-29):* **Resolve Errors** is no longer left out, since it was seen what it does (SECTX-010).
- **SECTX-010** — The solution node's menu:

  ```
  Build Solution  "F6"   [icon: build]
  Rebuild Solution
  Clean Solution
  Analyze and Code Cleanup ▸
  Batch Build...
  Configuration Manager...
  Manage NuGet Packages for Solution...   [icon: packages]
  Restore NuGet Packages
  ---
  Run Tests   [icon: run tests]
  Debug Tests   [icon: debug tests]
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]
  New Solution Explorer View
  File Nesting ▸
  ---
  Project Dependencies...
  Project Build Order...
  ---
  Add ▸
  Sync Namespaces
  ---
  Configure Startup Projects...   [icon: gear]
  ---
  Git ▸
  ---
  Paste  "Ctrl+V"   [icon: paste]   (disabled)
  Rename  "F2"   [icon: rename]
  ---
  Copy Full Path   [icon: copy]
  Open Folder in File Explorer   [icon: go to]
  Open in Terminal   [icon: terminal]
  Save As Solution Filter
  Load All Projects
  Hide Unloaded Projects
  ---
  Properties  "Alt+Enter"   [icon: wrench]
  ```

  *Revised (observed 2026-12-23):*
  - New Solution Explorer View has its icon here too.
  - The group of Run Tests is there as SECTX-026 says.
  - **Load All Projects** is there only while a project is not loaded: it failed to load or was unloaded. One that is still
    loading does not count (decision).
  - **Resolve Errors** is there only while a project failed to load, in a group of its own after File Nesting ▸ (observed
    2026-12-23 and 2026-12-28). It loads the failed projects again, as Reload Project does for one (observed with one failed
    project).
  - **Unhide Folders** (icon: unhide) is there only while a solution folder is hidden, in a group of its own between Rename and
    Copy Full Path. Nothing can be hidden yet, so it is not there.

### Solution folder

- **SECTX-011** — A solution folder's menu (captured on a folder holding only files, collapsed):

  ```
  Build   [icon: build]   (disabled)
  Rebuild   (disabled)
  ---
  Add ▸
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]   (disabled)
  Scope to This
  New Solution Explorer View   [icon: new view]
  ---
  Cut  "Ctrl+X"   [icon: cut]
  Paste  "Ctrl+V"   [icon: paste]   (disabled)
  Remove  "Del"   [icon: remove]
  Rename  "F2"   [icon: rename]
  ---
  Reload Project   (disabled)
  Unload Project   (disabled)
  Hide Folder
  Unhide Folders   [icon: unhide]   (disabled)
  ---
  Properties  "Alt+Enter"   [icon: wrench]
  ```

  Unhide Folders stays disabled here, also while a folder is hidden (observed 2026-12-23); the solution's menu has the one
  that works. *Revised (observed 2026-12-30):* Reload Project and Unload Project are as SECTX-053 says.
- **SECTX-029** — A solution folder that holds a project has the same menu with Build and Rebuild enabled, and with **Unload
  Projects in Solution Folder** in the place of Unload Project, enabled (observed 2026-12-23). A project in a solution folder
  below it counts too (inferred, as BUILD-006).

### Projects

- **SECTX-012** — A C# class library project's menu (captured expanded):

  ```
  Build   [icon: build]
  Rebuild
  Clean
  Analyze and Code Cleanup ▸
  Pack
  Publish...   [icon: publish]
  ---
  Run Tests   [icon: run tests]
  Debug Tests   [icon: debug tests]
  Show in Test Explorer
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]
  Scope to This
  New Solution Explorer View   [icon: new view]
  File Nesting ▸
  ---
  Edit Project File   [icon: go to]
  ---
  Build Dependencies ▸
  ---
  Add ▸
  Manage NuGet Packages...   [icon: packages]
  Manage User Secrets
  Remove Unused References...
  Sync Namespaces
  ---
  Configure Startup Projects...   [icon: gear]
  Set as Startup Project
  Debug ▸
  ---
  Git ▸
  ---
  Cut  "Ctrl+X"   [icon: cut]
  Paste  "Ctrl+V"   [icon: paste]   (disabled)
  Remove  "Del"   [icon: remove]
  Rename  "F2"   [icon: rename]
  ---
  Unload Project
  Load Direct Dependencies
  Load Entire Dependency Tree
  ---
  Copy Full Path   [icon: copy]
  Open Folder in File Explorer   [icon: go to]
  Open in Terminal   [icon: terminal]
  ---
  Properties  "Alt+Enter"   [icon: wrench]
  ```

  *Revised (observed 2026-12-23):* this is the menu of a project of the .NET SDK style. The group of Run Tests is there as
  SECTX-026 says, and Paste as SECTX-004 says. While a project is still loading, its menu is this one, since what kind it is
  is not known yet (decision).
- **SECTX-013** — A C# test project's menu is the class library's menu (SECTX-012), without **View ▸**. *Revised
  (observed 2026-12-28, answer 6):* only a project with the web SDK has that submenu (SECTX-014). That the product keeps
  it in every project's menu once the solution has had a web project is not repeated (decision).
- **SECTX-014** — A web project's menu is the class library's menu (SECTX-012) with one extra item, **View ▸**, directly after
  **Clean**. *Revised (2026-12-24):* Overview and Manage Client-Side Libraries... are left out (SECTX-009).
- **SECTX-030** — **A project of the older format** has the menu of its kind (SECTX-012 to SECTX-014) without Pack, Publish...,
  File Nesting ▸, Edit Project File, Manage User Secrets, Remove Unused References... and Sync Namespaces (observed
  2026-12-23). Enter and a double click go on to open its project file (SETREE-034).
- **SECTX-061** — **A container project** (SETREE-046) has the menu of SECTX-030 without what is for C# projects only
  (decision, 2026-12-30, from SETREE-047): without Analyze and Code Cleanup ▸, the group of Run Tests, Manage NuGet
  Packages..., Set as Startup Project and Debug ▸. It has Edit Project File. Its **Add ▸** has New Item..., Existing Item...,
  Existing Item as Link..., New Folder and the row for an editor configuration, with nothing for references or classes. The
  menu is the same while the project is still loading, but for Paste (SECTX-004), since its file name says what kind it is.
- **SECTX-031** — **A project that failed to load** (observed 2026-12-23, except for Edit Project File):

  ```
  Reload Project
  Reload Project with Dependencies
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]   (disabled)
  Scope to This
  New Solution Explorer View   [icon: new view]
  ---
  Edit Project File   [icon: go to]
  ---
  Cut  "Ctrl+X"   [icon: cut]
  Paste  "Ctrl+V"   [icon: paste]   (disabled)
  Remove  "Del"   [icon: remove]
  ```

  The product has no Edit Project File here. Rustide keeps it, because the project file is where the failure is repaired
  (SETREE-034, decision). Collapse All Descendants is enabled while the project is expanded (SECTX-003).
- **SECTX-032** — **A project that the user unloaded** has the menu of SECTX-031 with a last group: Copy Full Path (icon:
  copy), Open Folder in File Explorer (icon: go to) (observed 2026-12-23).
- **SECTX-042** — **Several projects selected** (observed 2026-12-23): Build Selection "Shift+F6", Rebuild Selection, Clean
  Selection; Project Dependencies..., Project Build Order...; Git ▸; Cut, Copy (both disabled; Cut observed 2026-12-30), Remove; Configure Startup
  Projects...; Unload Project, Load Direct Dependencies, Load Entire Dependency Tree; Properties. The menu does not show
  Shift+F6 as long as that key builds one project only (BUILD-003; decision, 2026-12-30).

### Dependencies

- **SECTX-015** — The **Dependencies** node's menu:

  ```
  Add Project Reference...
  Add Shared Project Reference...
  Add COM Reference...
  ---
  Manage NuGet Packages...   [icon: packages]
  Remove Unused References...
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]
  Scope to This
  New Solution Explorer View   [icon: new view]
  ---
  Paste  "Ctrl+V"   [icon: paste]   (disabled)
  ```

- **SECTX-016** — The **Packages** group's menu:

  ```
  Update...
  Manage NuGet Packages...   [icon: packages]
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]
  Scope to This
  New Solution Explorer View   [icon: new view]
  ```

- **SECTX-017** — The **Projects** group's menu (under Dependencies):

  ```
  Add Project Reference...
  Add Shared Project Reference...
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]
  Scope to This
  New Solution Explorer View   [icon: new view]
  ---
  Paste  "Ctrl+V"   [icon: paste]   (disabled)
  ```

- **SECTX-033** — **A project reference** in the Projects group (observed 2026-12-23):

  ```
  Navigate to Project  "F12"
  ---
  Remove  "Del"   [icon: remove]
  ---
  View in Object Browser
  ---
  Scope to This
  New Solution Explorer View   [icon: new view]
  ---
  Copy Full Path   [icon: copy]
  Open Containing Folder
  ---
  Properties  "Alt+Enter"   [icon: wrench]
  ```

  Copy Full Path copies the path of the project file that is referred to (inferred).
- **SECTX-034** — **A package** in the Packages group (observed 2026-12-23):

  ```
  Update...
  ---
  Remove  "Del"   [icon: remove]
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]   (disabled)
  Scope to This
  New Solution Explorer View   [icon: new view]
  ---
  Properties  "Alt+Enter"   [icon: wrench]
  ```
- **SECTX-036** — The **Analyzers** and **Frameworks** groups have Collapse All Descendants, Scope to This and New Solution
  Explorer View. An entry in them has no menu (decision: neither was observed).
- **SECTX-035** — **References** of a project of the older format (observed 2026-12-23): Add Reference..., Add Service
  Reference..., Add Analyzer..., Manage NuGet Packages...; Collapse All Descendants, Scope to This, New Solution Explorer View;
  Paste. **One reference in it:** View in Object Browser; Remove "Del"; Scope to This, New Solution Explorer View; Properties.
  *Waits:* the tree has no References node yet (see `tree.md`, Out of scope).

### Folders

- **SECTX-018** — The **Properties** folder's menu:

  ```
  Open   [icon: go to]
  ---
  Add ▸
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]
  Scope to This
  New Solution Explorer View   [icon: new view]
  ---
  Git ▸
  ---
  Exclude From Project
  ---
  Cut  "Ctrl+X"   [icon: cut]
  Copy  "Ctrl+C"   [icon: copy]
  Paste  "Ctrl+V"   [icon: paste]   (disabled)
  Delete  "Del"   [icon: remove]
  Rename  "F2"   [icon: rename]
  ---
  Copy Full Path   [icon: copy]
  Open Folder in File Explorer   [icon: go to]
  Open in Terminal   [icon: terminal]
  ---
  Properties  "Alt+Enter"   [icon: wrench]
  ```

- **SECTX-019** — The **wwwroot** folder's menu is the Properties folder's menu (SECTX-018) with its first item,
  **Open**, replaced by two items: **View in Browser (`<default browser name>`)** (icon: a small browser window) and
  **Browse With...**. Until it works, the first reads "View in Browser" (decision).
- **SECTX-037** — **Any other folder of a project** has the Properties folder's menu (SECTX-018) without its first item,
  **Open** (observed 2026-12-23).
- **SECTX-043** — **Several folders selected** (observed 2026-12-23): Add ▸; Collapse All Descendants, New Solution Explorer
  View, both disabled; Git ▸; Exclude From Project; Cut, Copy, Delete, and Rename, disabled; Copy Full Path, Open Folder in File
  Explorer; Properties. The rows of Add ▸ are disabled, since something is added to one folder (FILEOP-141).

### Files

- **SECTX-020** — A C# file's menu:

  ```
  Open   [icon: go to]
  Open With...
  ---
  Code Cleanup ▸
  ---
  Run Tests   [icon: run tests]
  Debug Tests   [icon: debug tests]
  ---
  Collapse All Descendants  "Ctrl+Left Arrow"   [icon: collapse]
  Scope to This
  New Solution Explorer View   [icon: new view]
  ---
  Compare With...
  ---
  Git ▸
  ---
  Exclude From Project
  ---
  Cut  "Ctrl+X"   [icon: cut]
  Copy  "Ctrl+C"   [icon: copy]
  Delete  "Del"   [icon: remove]
  Rename  "F2"   [icon: rename]
  ---
  Copy Full Path   [icon: copy]
  Open Containing Folder
  ---
  Properties  "Alt+Enter"   [icon: wrench]
  ```

  A file's menu has no Paste. *Revised (observed 2026-12-23):* the group of Run Tests is there as SECTX-026 says.

- **SECTX-038** — **Any other file of a project** has the C# file's menu (SECTX-020) without the group of Run Tests, and with
  Collapse All Descendants only while files are nested under it (SECTX-003; observed 2026-12-23 on a markdown file). A nested
  file has the menu of its own kind (observed).
- **SECTX-021** — A YAML file's menu is that of any other file (SECTX-038). *Revised (2026-12-24):* the capture shows a group
  with Task Runner Explorer and Configure External Tools... after **Code Cleanup ▸**, which is left out (SECTX-009).
- **SECTX-022** — A container build file's menu is that of any other file (SECTX-038). *Revised (2026-12-24):* the capture
  shows a group with Build Docker Image after **Open With...**, which is left out (SECTX-009).
- **SECTX-039** — **A file in a solution folder** has the menu of SECTX-038 without Exclude From Project, and with **Remove** in
  the place of Delete (decision, from FILEOP-007 and SECTX-007). It belongs to no project, so a C# file there has no Run Tests
  either.
- **SECTX-040** — **A linked file** of a project (SETREE-043) has the menu of its kind without Exclude From Project and Rename,
  and with **Remove** in the place of Delete (decision, from FILEOP-007 and FILEOP-036).
- **SECTX-041** — **A file or folder that is not in the project**, which Show All Files shows, has the menu of its kind with
  **Include In Project** in the place of Exclude From Project (observed 2026-12-23); the command is
  that of FILEOP-210. In detail (decision, 2026-12-30):
  - Such a file has no Run Tests. A folder has Collapse All Descendants only while it is open.
  - Rename, Delete, Cut, Copy, Paste and dragging work on it as on any other item. What is moved or pasted into a folder that is not in
    the project gets no entry in the project file and is not in the project either.
- **SECTX-023** — **Two files selected** (observed): Open, Open With...; Code Cleanup ▸; Run Tests, Debug Tests;
  Collapse All Descendants and New Solution Explorer View, both dimmed; **Compare Selected**; Git ▸; Exclude From
  Project; Cut, Copy, Delete, and Rename, dimmed; Copy Full Path, Open Containing Folder; Properties. A semicolon stands
  for a separator. **Compare With...**, for one file, asks for the other file with a file picker (public documentation).
- **SECTX-024** — **Different kinds selected** (observed): a file and a folder have Run Tests, Debug Tests; Compare
  With...; Git ▸; Exclude From Project; Cut, Copy, Delete; Copy Full Path, Open Containing Folder; Properties. A file
  and a project have only Git ▸; Properties. So the menu holds what all selected items have in common. Compare With... is
  disabled there, since it is for one file (decision, 2026-12-30).
- **SECTX-046** — **The menus of several rows in general** (decision, 2026-12-30):
  - More than two rows of a kind have the menu of two. **Compare Selected** is enabled with exactly two files; the upper one is
    the left one.
  - **Exclude From Project** is there while every row can be excluded (SECTX-039, SECTX-040), and **Include In Project** while no
    row is in the project (SECTX-041). Rows of both kinds have neither. Where every row would have Remove
    in the place of Delete, the menu has Remove. Where some have the one and some the other, Delete is there and disabled
    (FILEOP-141).
  - **Run Tests and Debug Tests** are there while every file among the rows has them (SECTX-026), and disabled: Run Tests runs
    the tests of one file or project (SECTX-045). *Waits* for the tests of several.
  - **Copy Full Path** copies every path on a line of its own, from the top down.
  - **Open** opens the files from the top down, so that the last one is active. A file that cannot be opened does not keep the
    others from it; the message says how many failed and why the first did. More than 100 files are not opened at once, and the
    message says so.
  - **Build, Rebuild and Clean Selection** are one build of all selected projects.
  - Projects that failed to load have Reload Project, Reload Project with Dependencies; Cut, Paste (disabled), Remove. Solution
    folders have Cut, Paste (disabled), Remove; Properties. References and packages have Remove; Properties. Any other mix has Git ▸ and
    Properties, each while all have it, and without either there is no menu.
  - **Git ▸** has no items for several rows yet and is red (AGENTS.md rule 30).

- **SECTX-047** — **Open Folder in File Explorer and Open in Terminal** (decision, 2026-12-30). They start the program that the
  operating system has for it, away from the UI thread, as GITREMOTE-022 does for a repository:
  - The folder is that of the solution file or project file, or the project's folder itself. Anything else is refused.
  - On other systems than Windows the first label is "Open Folder in File Manager".
  - With several folders selected each one is opened, at most ten at once. A terminal is for one.
  - A folder that is not on the disk is not opened, and neither are those after it. The status bar says why something was not
    opened.
  - Only the desktop app starts programs. Rustide without a window says that folders cannot be opened there.
  - An agent needs Run Programs for both.

### Commands

- **SECTX-044** — **The commands that came with the revision of 2026-12-24.** Each acts on the selected node (decision for the
  ids and permissions; ADR 0006). Those of SECTX-045 work; the others are not implemented yet:

  | Command | Item | For an agent |
  |---|---|---|
  | `solution-explorer.load-all-projects` | Load All Projects | Open Solutions |
  | `solution-explorer.unload-projects-in-solution-folder` | Unload Projects in Solution Folder | Open Solutions |
  | `solution-explorer.reload-projects-in-solution-folder` | Reload Projects in Solution Folder | Open Solutions |
  | `solution-explorer.reload-project-with-dependencies` | Reload Project with Dependencies | Open Solutions |
  | `solution-explorer.start-new-instance` | Start New Instance | Run Programs |
  | `solution-explorer.start-without-debugging` | Start Without Debugging | Run Programs |
  | `solution-explorer.step-into-new-instance` | Step Into New Instance | Run Programs |
  | `solution-explorer.add-project-file-nesting` | Add Project Settings | to be decided before it is implemented: it can write a settings file (SENEST-008) |
  | `solution-explorer.add-solution-file-nesting` | Add Solution Settings | the same |
  | `solution-explorer.resolve-errors` | Resolve Errors | Open Solutions |
  | `solution-explorer.navigate-to-project` | Navigate to Project | harmless |
  | `solution-explorer.view-in-object-browser` | View in Object Browser | harmless |

  The commands `solution-explorer.overview`, `solution-explorer.manage-client-side-libraries`,
  `solution-explorer.task-runner-explorer`, `solution-explorer.configure-external-tools` and
  `solution-explorer.build-docker-image` are gone, since no menu has their items any more.
- **SECTX-045** — **Items that other features carry out** (decision, 2026-12-29). Each runs the command of that feature for the
  node, is disabled while that command is not there or cannot be used, and fails with that command's reason when it refuses:

  | Item | On | What it runs |
  |---|---|---|
  | Manage NuGet Packages for Solution... | the solution | `packages.manage-solution` (NUGET-093) |
  | Rebuild Solution, Clean Solution | the solution | `build.rebuild-solution`, `build.clean-solution` (BUILD-013, BUILD-014) |
  | Build, Rebuild, Clean, Pack | a project | `build.build-project`, `build.rebuild-project`, `build.clean-project`, `build.pack` with `projects`, the path of the project file (BUILD-015, BUILD-019) |
  | Build, Rebuild | a solution folder | the same with the paths of all projects in it, at any depth (BUILD-006) |
  | Run Tests | the solution | `test.run-all` |
  | Run Tests | a project | `test.run` with `project`, the path of the project file: the tests of that project, of all its frameworks |
  | Run Tests | a file | `test.run` with `file`, its path: the tests whose source is in it |
  | Show in Test Explorer | a project | `view.test-explorer`; it does not select anything there yet |
  | Start New Instance, Step Into New Instance | a project | `debug.start`, `debug.step-into` with `project` |
  | Start Without Debugging | a project | `debug.start-without-debugging` with `project` |
  | Update... | the Packages group, a package | `packages.manage` for the project, then `packages.show-page` with the updates; nothing is updated before the user chooses it there |

  With `project`, the commands that start something build the solution and start that project alone; the startup item and the
  chosen launch profile stay what they are. While a program is being debugged they refuse, since only one can be. **Navigate to
  Project** needs no other feature: it selects the project in the tree, and clears a search that does not show it. A reference
  to a project that the solution does not have leads nowhere, and the command says so.

### Unloading and reloading projects

All of this was observed on 2026-12-30 with three projects of our own; the captures are named under open question 13.

- **SECTX-056** — **Unload Project** takes the project out of the session without asking, unless files of it have unsaved
  edits. Its row stays in its place in the order, stays selected, is collapsed, and looks as SETREE-042 says. The number of
  loaded projects in the solution's row goes down (SETREE-012). The solution file and the project file do not change.
- **SECTX-057** — **Its documents.** All open documents of the project's files are closed. If some have unsaved edits, a
  question comes first, with a list of only these files below the names of the solution, the solution folder and the project,
  and the buttons Save (the default), Don't Save and Cancel. Don't Save loses the edits. Cancel, or Esc, unloads nothing and
  leaves the documents as they are. Documents of other projects stay open, and so does one that a project which stays loaded
  has too (decision, 2026-12-30). The question is `documents.save-changes-before-unloading`.
- **SECTX-048** — **Building.** An unloaded project is not built and not counted in the summary, not as skipped either. A
  project that references it is built against the files that the last build of the unloaded one left. Where there are none, the
  build fails with the compiler's errors for the missing file and the names in it. Its reference stays under Dependencies >
  Projects, without a mark. The editor and the Error List show the same: errors while there is no built file, none with one.
- **SECTX-049** — **The startup project.** When it is unloaded, the first project that is still loaded, in the order of the
  tree, becomes the startup project, a library too. Reloading the old one does not give it back its part while another project
  has it. With no loaded project the lists of configuration and platform are disabled.
- **SECTX-050** — **Reload Project** loads the project again, collapsed or expanded as it was when it was unloaded, and
  selected. Its documents are not opened again. If its project file is open with unsaved edits, the question of SECTX-057 comes
  first, for that file alone; the document of the project file is closed by reloading.
- **SECTX-051** — **Reload Project with Dependencies** also loads the unloaded projects that the project references. **Load
  Direct Dependencies**, on a project that is loaded, loads those that it references itself. The first goes on with what the
  loaded projects reference in turn, as soon as that is known (decision, 2026-12-30).
- **SECTX-052** — **Edit Project File** on an unloaded project opens its file in the editor as text, as for a loaded one. The
  project stays unloaded.
- **SECTX-053** — **On a solution folder** the two items are Reload Project and Unload Project. Each is replaced by an enabled
  "Reload Projects in Solution Folder" or "Unload Projects in Solution Folder" when the folder holds a project it applies to,
  and is dimmed otherwise. They act on all these projects.
- **SECTX-054** — **Several projects.** Unload Project in the menu of SECTX-042 unloads all selected ones. Several unloaded
  projects have: Build Selection, Rebuild Selection, Clean Selection, all dimmed; Cut and Copy, dimmed, Remove; Configure Startup
  Projects...; Reload Project, Reload Project with Dependencies.
- **SECTX-055** — **It is remembered.** After closing the solution and opening it again, an unloaded project is still
  unloaded. This is state of the user, kept apart from the solution file, which does not change. It is in `unloaded-projects.json` of
  the solution's hidden folder (SOLSTATE-014). What a person unloads or loads counts, and so does what an agent does in a solution that a
  person has opened (decision, 2026-12-30).
- **SECTX-058** — **What the rest of Rustide does with an unloaded project** (decision, 2026-12-30). It stays in the solution and in the lists
  that only need its path, such as the references dialog (REFS-068) and the configurations. It is not evaluated, its tests are not run and
  not looked for, its packages are neither shown nor changed nor restored for its own sake, and it cannot be started or be the startup project.
  The language services know no code of it; what others use of it comes from its built file (SECTX-048). A command that names it refuses and
  says that the project is unloaded. The state `workspace.solution` gives its state as `unloaded`.
- **SECTX-059** — **Speed** (decision, 2026-12-30). Unloading a project evaluates no other project again, and reloading evaluates only those
  that are loaded by it. Only the language services load the solution again, in the background, and what they know stays in use until then.
- **SECTX-060** — **For an agent** (decision, 2026-12-30). Every command that unloads or loads a project needs Open Solutions, since loading runs
  what the build files of the project say. Nobody asks an agent about unsaved edits: the command refuses while a document that it
  would close has some, and names the documents; the agent saves them first. An agent unloads and loads only projects in its folders:
  a command that names another one, or would load or unload another one with it, is refused with the sentence of MCPOPTIONS-059 and does
  nothing, and Reload Project with Dependencies leaves a referenced project outside as it is. In the question of SECTX-057 that a person
  has open, an agent reads that there are files it may not use, but not their names, as in FILEOP-217, and cannot answer Save or Don't Save.


## Icons

Rustide draws its own icons (AGENTS.md rule 16). Metaphors and dominant colors seen:

| Icon name used above | Metaphor and dominant colors |
|---|---|
| build | A light gray box made of small blocks, with a blue arrow pointing down into it from above. |
| packages | A blue rounded shape with round dots, like a cluster of packages. Our drawing must not copy the package manager's logo. |
| run tests | A green play triangle at the top left and a light gray laboratory flask with blue liquid. |
| debug tests | A green play triangle at the top left and a light gray page holding a flask with blue liquid. |
| collapse | A single light gray upward chevron. |
| new view | A light gray window outline with a small yellow spark at its top left corner. |
| gear | A light gray gear wheel. |
| paste | A light gray clipboard with a page on it. |
| rename | A light gray text box with a text cursor (an I-beam) at its right end. |
| copy | Two overlapping light gray page outlines. |
| go to | A blue curved arrow sweeping up and to the right. Used for Open, Edit Project File and Open Folder in File Explorer. |
| terminal | A light gray window outline with a prompt chevron and an underscore. |
| wrench | A light gray wrench, diagonal. |
| cut | Light gray scissors. |
| remove | A red diagonal cross. Used for Remove and Delete. |
| unhide | A disabled gray glyph of stacked windows; detail not legible when disabled. |
| publish | A blue globe with an arrow. |
| green plus | A green plus sign; the drawing of Add Custom Settings... in the toolbar's list (SENEST-006). |
| start, start without debugging, step into | The drawings of these commands in the toolbar and the Debug menu: a filled green triangle, a hollow one, and a blue arrow pointing down onto a dot. |
| browser window | A small light gray window with a dark circle at its top left. |

## Measurements

Menu sizes and colors are in `specs/shell/context-menu.md`.

## Edge cases

- Collapse All Descendants on a collapsed node: shown disabled (SECTX-003).
- Build and Rebuild on a solution folder that holds no projects: shown disabled (SECTX-011; with a project they are enabled,
  SECTX-029).
- Reload Project and Unload Project on a solution folder that holds no project they apply to: shown disabled (SECTX-053).

## Out of scope

Milestone 1 shows the items of features in the backlog, marked unsupported (AGENTS.md rule 30), and does not implement
them. From the menus above, those are:

- Builds: Batch Build..., Build Dependencies ▸, Project Dependencies..., Project Build Order....
- Code analysis and language services: Analyze and Code Cleanup ▸, Code Cleanup ▸, Sync Namespaces, Remove Unused
  References....
- Package management: Manage NuGet Packages for Solution... and Update... work (SECTX-045). Restore NuGet
  Packages works (`specs/packages/restore-on-open.md`, RESTORE-022), and so does Manage NuGet Packages... of a project
  (`specs/packages/nuget-window.md`, NUGET-001), which is disabled while no feature is installed that has the window.
- Testing: Debug Tests. Run Tests and Show in Test Explorer work (SECTX-045).
- Debugging: Debug ▸ works (SECTX-045). Set as Startup Project works: it chooses the startup item
  (`specs/build/start-toolbar.md`, STARTBAR-013), and is disabled while no feature is installed that keeps one.
  Configure Startup Projects... works too: it opens the page of `references.md` (REFS-040).
- Source control: Git ▸.
- Document editor: Open With..., View ▸, View in Browser, Browse With....
- Properties of anything but a project (`specs/projects/project-properties.md`, PROJPROP-001).
- Loading and hiding: Hide Folder, Unhide Folders, Hide Unloaded Projects, Load Entire Dependency Tree. What they do is not
  specified yet, only where they stand.
- Other tools: Publish..., Manage User Secrets, View in Object Browser, Add COM Reference..., Add Shared Project Reference....
- Solution filters: Save As Solution Filter.

Also out of scope: three menus seen on node kinds outside the milestone (see `tree.md`, Out of scope):

- the source-hosting integration node: "Open in `<service>`", "New workflow" (icon: a page with a yellow spark),
  "Settings" (gear), no separators;
- the connected services node: Collapse All Descendants "Ctrl+Left Arrow", Add ▸, Manage Connected Services (icon: a
  plus beside a box), Refresh (icon: blue circular arrow), Restore service dependencies (icon: two boxes with arrows),
  Settings, no separators;
- a secrets entry under it: Manage user secrets, Edit (icon: a pencil), Disconnect (icon: red cross).

## Open questions

1. Please capture the context menu of a plain project folder (not Properties, not wwwroot) and of a plain non-code
   file such as `readme.md`. The milestone needs both, and neither was captured.
   **Observed 2026-12-23:** a plain folder of a project (2026-12-23-23-41-17.png), with entries of source control as in
   the other menus; a semicolon stands for a separator: Add ▸; Collapse All Descendants (dimmed while collapsed), Scope to
   This, New Solution Explorer View; Git ▸; Exclude From Project; Cut, Copy, Delete, Rename; Copy Full Path, Open Folder in
   File Explorer, Open in Terminal; Properties. So it is SECTX-018 without **Open**. Once, later in the session, a group
   with Task Runner Explorer and Configure External Tools... stood before Add (2026-12-23-23-45-22.png); what brings it was
   not found.

   A markdown file (2026-12-23-23-41-15.png): Open, Open With...; Code Cleanup ▸; Scope to This, New Solution Explorer
   View; Compare With...; Git ▸; Exclude From Project; Cut, Copy, Delete, Rename; Copy Full Path, Open Containing Folder;
   Properties. It has no Collapse All Descendants, not even dimmed, because it can have no children.

   A C# file of a project without tests has no Run Tests and Debug Tests, and neither has the menu of the solution or of a
   project in a solution without tests (2026-12-23-23-41-25.png, 2026-12-23-23-41-42.png, 2026-12-23-23-41-44.png).
   *Differs from SECTX-010, SECTX-012 and SECTX-020,* which always show them.

   With Show All Files on, a file or folder that is not in the project has **Include In Project** in the place of Exclude
   From Project; the rest is the same (2026-12-23-23-41-19.png, 2026-12-23-23-41-21.png).
2. Please capture each **Add ▸** submenu open: on the solution, a solution folder, a project and a folder.
   **Observed 2026-12-23.** Entries that add an orchestrator, a machine learning model or a connected service are left out
   here. A semicolon stands for a separator.
   - The solution and a solution folder: New Project..., Existing Project..., Existing Web Site...; New Item...
     (Ctrl+Shift+A), Existing Item... (Shift+Alt+A), New Solution Folder; New EditorConfig
     (2026-12-23-23-42-17.png, 2026-12-23-23-42-21.png).
   - A project: New Item... (Ctrl+Shift+A), Existing Item... (Shift+Alt+A), New Folder; Project Reference..., Shared
     Project Reference..., COM Reference...; Service Reference...; Class... (Shift+Alt+C); New EditorConfig
     (2026-12-23-23-42-13.png).
   - A folder: New Item..., Existing Item..., New Folder; Class...; New EditorConfig, with the same shortcuts
     (2026-12-23-23-42-07.png).

   New Item has a page with a yellow spark, Existing Item a page with a green plus, New Folder and New Solution Folder a
   folder with a yellow spark, Class a small class diagram with a spark, New EditorConfig a plain page; the others have no
   icon.
3. Please capture the **File Nesting ▸**, **Build Dependencies ▸**, **View ▸** and **Debug ▸** submenus open, for
   their structure only.
   **Observed 2026-12-23,** on a class library: **File Nesting ▸** has one entry, Add Project Settings, with a green plus
   (2026-12-23-23-43-08.png); on the solution it was not opened. **Build Dependencies ▸** has Project Dependencies... and
   Project Build Order... (2026-12-23-23-42-41.png). **Debug ▸** has Start New Instance (filled green triangle), Start
   Without Debugging (hollow green triangle) and Step Into New Instance (blue arrow pointing down onto a dot)
   (2026-12-23-23-42-45.png). **View ▸** of a web project has one entry, View in Browser with the name of the default
   browser in parentheses (no capture kept).
   **Observed 2026-12-28: File Nesting ▸ of the solution** has one entry, Add Solution Settings, with the same green
   plus (2026-12-28-01-40-56.png). It was not chosen. **View ▸ of a test project**: answer 6.
4. What does the menu look like with several nodes selected: two files; a file and a folder; two projects; a project
   and a file? Please capture each. *Answered (observed, 2026-12-19), except for two projects:* SECTX-023 and SECTX-024.
   **Observed 2026-12-23,** two projects: Build Selection (Shift+F6), Rebuild Selection, Clean Selection; Calculate Code
   Metrics; Project Dependencies..., Project Build Order...; Git ▸; Cut, Copy (dimmed), Remove; Configure Startup
   Projects...; Unload Project, Load Direct Dependencies, Load Entire Dependency Tree; Properties (2026-12-23-23-49-29.png).
   Two folders: Add ▸; Collapse All Descendants, New Solution Explorer View, both dimmed; Git ▸; Exclude From Project; Cut,
   Copy, Delete, Rename (dimmed); Copy Full Path, Open Folder in File Explorer; Properties (2026-12-23-23-41-49.png).
5. Is Paste enabled after Cut or Copy of a file, on a folder, on a project, and on the solution? Is it ever enabled on a
   file's own menu (it has no Paste item)?
   **Observed 2026-12-23,** after Copy of a file of the project: Paste is enabled on a folder, a project and a solution
   folder, and dimmed on the solution. A file's menu has no Paste then either. While nothing that can be pasted has been
   copied, a folder and a project of the .NET SDK style have no Paste at all, instead of a dimmed one; a project of the
   older format and an unloaded one show it dimmed. *Differs from SECTX-004 and SECTX-012* (2026-12-23-23-41-40.png to
   2026-12-23-23-41-51.png; before: 2026-12-23-23-41-17.png, 2026-12-23-23-33-16.png, 2026-12-23-23-33-44.png).
   After Cut of a file Paste is enabled on a folder and a project as well; the row of the file that was cut stays, with its
   icon and status glyph faded and its text unchanged (2026-12-23-23-53-28.png, 2026-12-23-23-53-36.png,
   2026-12-23-23-53-37.png).
6. Why is **View ▸** present for the test project and the web project but not for the class library? Is it tied to
   the project kind?
   **Observed 2026-12-28:** it is tied neither to tests nor to the project alone, but to whether the solution **has had
   a web project in this session**.
   - A project with xunit had no View ▸, neither as an ordinary project of the .NET SDK nor with a framework reference
     to ASP.NET Core (2026-12-28-01-40-32.png, 2026-12-28-01-42-09.png). *Differs from SECTX-013.*
   - After its SDK had been changed to the web SDK and the project reloaded, View ▸ was there, with the other rows of
     SECTX-014 (2026-12-28-01-42-57.png). With the Razor SDK it was there alone, as SECTX-013 says
     (2026-12-28-01-43-32.png).
   - From then on **every** project had it, a plain class library too, also after the test project was an ordinary one
     again (2026-12-28-01-43-55.png, 2026-12-28-01-44-39.png). Before, that library had none (2026-12-28-01-42-30.png).
     Whether it is gone after starting again was not tried.
   - **What is in it** for a project that is not a web project: Task Runner Explorer, with an icon like an arrow head,
     and Configure External Tools..., without one (2026-12-28-01-45-04.png). These are the two rows that a folder's menu
     once had later in a session (answer 1), so the reason there is probably the same (assumed).
7. When does **Unhide Folders** become enabled: after Hide Folder? Where do hidden folders go, and is hiding
   remembered?
   **Observed 2026-12-23:** Hide Folder takes the folder with everything in it out of the tree at once, without a
   question. In the menu of the other solution folders Unhide Folders stays
   dimmed. It is in the **solution's** menu, in a group of its own between Rename and Copy Full Path, and only while a
   folder is hidden (*missing in SECTX-010*). Hiding is remembered: after closing the solution and starting again with it
   the folder was still hidden (2026-12-23-23-43-59.png, 2026-12-23-23-44-01.png, 2026-12-23-23-44-20.png,
   2026-12-23-23-51-12.png). A solution folder that holds a project has **Unload Projects in Solution Folder** in the place
   of Unload Project, and Build and Rebuild enabled.
8. Does right-clicking a row that is not selected change the selection to that row, or add to it?
   **Observed 2026-12-23:** the selection moves to that row alone, also when several other rows were selected
   (2026-12-23-23-41-51.png). On a row that is one of several selected, all stay selected and the menu is for all of them
   (2026-12-23-23-41-49.png).
9. What is in the menu of a project reference under Dependencies > Projects, of a package under Packages, and of a
   classic project's References node?
   **Observed 2026-12-23.** A semicolon stands for a separator.
   - A project reference: Navigate to Project (F12); Remove (Del); View in Object Browser; Scope to This, New Solution
     Explorer View; Copy Full Path, Open Containing Folder; Properties (2026-12-23-23-33-02.png).
   - A package: Update...; Remove (Del); Collapse All Descendants, Scope to This, New Solution Explorer View; Properties
     (2026-12-23-23-32-59.png, a package that was not restored).
   - **References** of a project of the older format: Add Reference..., Add Service Reference..., Add Analyzer..., Manage
     NuGet Packages...; Collapse All Descendants, Scope to This, New Solution Explorer View; Paste (2026-12-23-23-48-55.png).
   - One reference in it: View in Object Browser; Remove (Del); Scope to This, New Solution Explorer View; Properties
     (2026-12-23-23-49-00.png).
10. What does the menu of an unloaded project contain (Reload Project enabled)?
    **Observed 2026-12-23:** a project unloaded by the user: Reload Project, Reload Project with Dependencies; Collapse All
    Descendants (dimmed), Scope to This, New Solution Explorer View; Edit Project File; Cut, Paste, Remove; Copy Full Path,
    Open Folder in File Explorer (2026-12-23-23-33-57.png). It has no Rename and no Properties. A project that failed to load has
    the same without Edit Project File, Copy Full Path and Open Folder in File Explorer (2026-12-23-23-34-02.png): *differs
    from SETREE-034,* by which its file can be opened. After Reload Project the project comes back expanded, as it was.
11. Does the solution menu always omit Scope to This, or only when nothing is scoped?
    **Observed 2026-12-23:** it was missing every time the menu was opened. While the tree is scoped to a folder the
    solution's row is not shown, so its menu cannot be opened there (2026-12-23-23-45-35.png).
12. Which other entries does the solution's menu have in this version? **Observed 2026-12-23:** **Load All Projects** after
    Save As Solution Filter, while a project was not loaded; **Resolve Errors** in a group of its own after File
    Nesting ▸, while a project had failed to load (whether that is the reason was not tried); New Solution Explorer View
    has its icon, *which differs from SECTX-010* (2026-12-23-23-41-44.png). The menu of a project of the older format
    has no Pack, Publish..., File Nesting ▸, Edit Project File, Manage User Secrets, Remove Unused References... and Sync
    Namespaces, and has an entry for the interactive window after Debug ▸ (2026-12-23-23-33-16.png).
    **Observed 2026-12-28: what Resolve Errors does.** It is there only while a project **failed** to load; with a
    project that the user has unloaded the menu has Load All Projects, but not Resolve Errors (2026-12-28-01-45-16.png).
    - **It loads the failed project again,** as Reload Project does for one. The project's file was missing at first: a
      dialog with the red error mark named the file and had only OK, and the text behind the project's name changed from
      "(not found)" to "(load failed)" (2026-12-28-01-40-22.png, 2026-12-28-01-41-03.png).
    - With a file that is no valid XML the dialog gave the reason with line and position, and the Output window slid out
      with the same text, below that of the earlier attempts, in "Solution" (2026-12-28-01-41-28.png).
    - With a good file the project was loaded without a message and selected, the solution's row counted 3 of 3, and
      Resolve Errors was gone from the menu (2026-12-28-01-41-54.png, 2026-12-28-01-41-57.png).
    - It repairs nothing, opens no file and does not ask where a moved project is. With several failed projects it was
      not tried.
    - When a solution with such a project is opened, a dialog says that not all projects could be loaded and points to
      the Output window (2026-12-28-01-39-19.png).
13. What happens when a project is unloaded and loaded again?
    **Observed 2026-12-30** (dark theme, 100%; captures in `plan/inspiration/observer-2026-12-30/`; a program at the root that
    references two libraries in a solution folder, one of which references the other): SECTX-048 to SECTX-057.
    - The question about unsaved edits (2026-12-30-04-20-18.png). After Cancel the tree was collapsed to its first level with
      the startup project selected, although nothing was unloaded (2026-12-30-04-20-19.png): not worth copying.
    - The row, collapsed and expanded (2026-12-30-04-21-05.png, 2026-12-30-04-21-08.png). *Differs from SETREE-042:* the row
      below the project does not repeat its name but says in one short sentence that the project file was unloaded.
    - The menu (2026-12-30-04-21-16.png): that of SECTX-032.
    - Building without a built file of the unloaded library: 8 errors, 2 projects failed, 0 skipped (2026-12-30-04-21-32.png,
      2026-12-30-04-21-41.png). With one: 2 up to date, no error (2026-12-30-04-22-36.png).
    - The reference without a mark (2026-12-30-04-23-08.png); the project file open (2026-12-30-04-22-51.png); the question when
      reloading with unsaved edits in it (2026-12-30-04-23-23.png); reloaded and expanded as before (2026-12-30-04-23-33.png).
    - The startup project unloaded: the first library has the bold name and is in the toolbar (2026-12-30-04-23-57.png). With
      no project loaded the toolbar offers only to attach to a program, and after loading all three the program was the startup
      project again (2026-12-30-04-24-10.png, 2026-12-30-04-24-32.png). With the library loaded all the time it stayed the
      startup project (2026-12-30-04-25-17.png), until the solution was opened again: then it was the program.
    - The solution folder's menu with loaded and with unloaded projects (2026-12-30-04-24-01.png, 2026-12-30-04-24-13.png). A
      folder with one of each was not tried. *Differs from the edge case* that has both items always dimmed (SECTX-011).
    - Two loaded and two unloaded projects selected (2026-12-30-04-24-43.png, 2026-12-30-04-25-06.png). Cut was dimmed for the
      loaded ones, *which differs from SECTX-042*.
    - After opening the solution again: the library that had been loaded only by Reload Project with Dependencies of the other
      project was unloaded again, beside the one that had stayed unloaded (2026-12-30-04-26-34.png). After its own Reload
      Project it stayed loaded (2026-12-30-04-28-06.png). It looks as if loading by dependency does not count for the memory;
      SECTX-055 does not ask for that.
    - Neither the solution file nor any other file beside it was written; the hidden folder `.vs` is the only thing that
      came, so the memory is probably there (inferred; it was not opened).
    - Load Direct Dependencies of the program loaded the library that was unloaded (2026-12-30-04-28-23.png). Load Entire
      Dependency Tree was not tried.
