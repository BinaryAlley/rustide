# Solution Explorer context menus

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17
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
item was drawn disabled in the capture. Items whose state depends on the node are explained in the requirements.

## Requirements

### General

- **SECTX-001** — Right-clicking a node opens that node's context menu at the pointer. While the menu is open, the node's
  row has the context-menu row look (see `tree.md`, SETREE-031). Shift+F10 and the menu key open the menu of the
  selected node, directly below its row (observed; CTXMENU-010).
- **SECTX-002** — The menu's items depend on the kind of node, as listed below. Short labels are as shown.
- **SECTX-003** — **Collapse All Descendants** (shortcut text "Ctrl+Left Arrow", collapse icon) is in the menu of every
  node kind that can have children. It is enabled when the node is expanded and disabled when the node is collapsed
  (seen consistently in 15 captures). It collapses every node below the node, recursively (public documentation).
- **SECTX-004** — **Paste** is shown disabled, with shortcut text "Ctrl+V", in the menus that have it, when nothing has
  been cut or copied (assumed; see open questions).
- **SECTX-005** — **Scope to This** and **New Solution Explorer View** appear together, right after Collapse All
  Descendants, in the menu of every node kind in scope except the solution, whose menu has only New Solution Explorer
  View. New Solution
  Explorer View opens another Solution Explorer window whose root is the node; it can be docked or floated like any
  tool window (public documentation).
- **SECTX-006** — Shortcut text shown in the menus: Build Solution "F6", Collapse All Descendants "Ctrl+Left Arrow",
  Cut "Ctrl+X", Copy "Ctrl+C", Paste "Ctrl+V", Remove "Del", Delete "Del", Rename "F2", Properties "Alt+Enter".
- **SECTX-007** — Nodes that belong to a project on disk (project folders and files) offer **Delete**. Nodes that only
  exist in the solution or project structure (solution folders, projects) offer **Remove** instead. Both show "Del"
  and the red cross icon.

### Solution

- **SECTX-009** — **Modernize is left out** of the solution's and the projects' menus, where the capture shows it after
  Analyze and Code Cleanup and after Publish... (operator, 2026-12-18). It starts a coding agent of Microsoft that needs
  a subscription (public documentation:
  https://learn.microsoft.com/en-us/dotnet/core/porting/github-copilot-app-modernization/overview, updated 2026-12-10);
  agents work with Rustide through MCP. **Configure Application Insights...**, which the capture shows after it in a web
  project's menu, is left out too: it sets up a monitoring service of Microsoft's cloud (operator, 2026-12-18).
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
  Hide Unloaded Projects
  ---
  Properties  "Alt+Enter"   [icon: wrench]
  ```

  In this menu, New Solution Explorer View has no icon.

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

- **SECTX-013** — A C# test project's menu is the class library's menu (SECTX-012) with one extra item, **View ▸**,
  directly after **Clean**.
- **SECTX-014** — A web project's menu is the class library's menu (SECTX-012) with these differences:
  - **View ▸** directly after **Clean**;
  - a group of its own holding **Overview**, between the tests group and the Collapse All Descendants group;
  - **Manage Client-Side Libraries...** (icon: a globe with a small box) directly after **Manage NuGet Packages...**.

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
  **Browse With...**.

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

  A file's menu has no Paste.

- **SECTX-021** — A YAML file's menu (captured on a file with nested children, expanded) is the C# file's menu
  (SECTX-020) without the Run Tests and Debug Tests group, and with a group after **Code Cleanup ▸** holding **Task
  Runner Explorer** (icon: a right-pointing chevron) and **Configure External Tools...**.
- **SECTX-022** — A container build file's menu is the C# file's menu (SECTX-020) without the Run Tests and Debug Tests
  group, and with a group of its own after **Open With...** holding **Build Docker Image**.
- **SECTX-023** — **Two files selected** (observed): Open, Open With...; Code Cleanup ▸; Run Tests, Debug Tests;
  Collapse All Descendants and New Solution Explorer View, both dimmed; **Compare Selected**; Git ▸; Exclude From
  Project; Cut, Copy, Delete, and Rename, dimmed; Copy Full Path, Open Containing Folder; Properties. A semicolon stands
  for a separator. **Compare With...**, for one file, asks for the other file with a file picker (public documentation).
- **SECTX-024** — **Different kinds selected** (observed): a file and a folder have Run Tests, Debug Tests; Compare
  With...; Git ▸; Exclude From Project; Cut, Copy, Delete; Copy Full Path, Open Containing Folder; Properties. A file
  and a project have only Git ▸; Properties. So the menu holds what all selected items have in common.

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
| browser window | A small light gray window with a dark circle at its top left. |

## Measurements

Menu sizes and colors are in `specs/shell/context-menu.md`.

## Edge cases

- Collapse All Descendants on a collapsed node: shown disabled (SECTX-003).
- Build and Rebuild on a solution folder that holds no projects: shown disabled (SECTX-011; the reason is assumed).
- Reload Project and Unload Project on a solution folder: shown disabled (SECTX-011).

## Out of scope

Milestone 1 shows the items of features in the backlog, marked unsupported (AGENTS.md rule 30), and does not implement
them. From the menus above, those are:

- Builds: Build Solution, Rebuild Solution, Clean Solution, Batch Build..., Configuration Manager..., Build, Rebuild,
  Clean, Pack, Build Dependencies ▸, Project Dependencies..., Project Build Order..., Build Docker Image.
- Code analysis and language services: Analyze and Code Cleanup ▸, Code Cleanup ▸, Sync Namespaces, Remove Unused
  References....
- Package management: Manage NuGet Packages for Solution..., Update..., Manage Client-Side Libraries.... Restore NuGet
  Packages works (`specs/packages/restore-on-open.md`, RESTORE-022), and so does Manage NuGet Packages... of a project
  (`specs/packages/nuget-window.md`, NUGET-001), which is disabled while no feature is installed that has the window.
- Testing: Run Tests, Debug Tests, Show in Test Explorer.
- Debugging: Debug ▸. Set as Startup Project works: it chooses the startup item
  (`specs/build/start-toolbar.md`, STARTBAR-013), and is disabled while no feature is installed that keeps one.
  Configure Startup Projects... works too: it opens the page of `references.md` (REFS-040).
- Source control: Git ▸.
- Document editor: Open, Open With..., Compare With..., Edit Project File, View ▸, View in Browser, Browse With....
- Properties window and project property pages: Properties.
- Other tools: Publish..., Overview, Manage User Secrets, Task Runner Explorer,
  Configure External Tools..., Add COM Reference..., Add Shared Project Reference....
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
