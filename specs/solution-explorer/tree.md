# Solution Explorer tree

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-17; revised by an agent session, 2026-12-18, from the capture of the options page and
the operator's decision on the defaults (SETREE-033, SETREE-034); revised 2026-12-24 from the observations of 2026-12-23
that the open questions hold
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/use-solution-explorer ;
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio

## Summary

Solution Explorer is the tool window that shows the open solution as a tree: the solution at the root, then solution
folders, projects, the folders and files of each project, and the dependency groups of each project. A user keeps it
open all the time to find files, see how the solution is organized and start file and project commands from its
context menus. This spec covers the window's layout, the tree's rows, node kinds, icons, order and selection look.
The toolbar, search box, context menus and file nesting have their own specs in this folder.

Examples in this spec use a neutral solution: `SampleSolution` with a web project `Sample.App`, a class library
`Sample.Library` and a test project `Sample.Library.Tests`, folders `Models` and `Services`, and a file `Customer.cs`.

## Requirements

### Window

- **SETREE-001** — The tool window's title is "Solution Explorer".
- **SETREE-002** — By default the window is docked as a pane at the upper right of the main window (public
  documentation).
- **SETREE-003** — **View > Solution Explorer** and the shortcut Ctrl+Alt+L show the window when it is hidden
  (public documentation).
- **SETREE-004** — From top to bottom the window shows: its title bar (see `specs/shell/docking.md`), the toolbar
  (see `toolbar.md`), the search box (see `search.md`), then the tree, which fills the rest of the window.
- **SETREE-005** — The tree's background is the same color as the toolbar and title bar background (see
  Measurements); there are no grid lines and no alternating row colors.

### Rows

- **SETREE-006** — Every node is one row of the same height. A row shows, from left to right: indentation for its
  depth, an expand chevron slot, a status glyph slot, the node's icon, a small gap, and the node's text.
- **SETREE-007** — Each level of depth indents the row by the same fixed step (see Measurements).
- **SETREE-008** — Rows at the same depth start their icon and text at the same horizontal position, whether or not
  the row shows a chevron or a status glyph. The chevron and status glyph slots are reserved even when empty.
- **SETREE-009** — A node that has children shows a chevron. A collapsed node's chevron is a hollow (outlined)
  triangle pointing right. An expanded node's chevron is a filled triangle pointing down and to the right.
- **SETREE-010** — A node with no children shows no chevron, only the empty slot.
- **SETREE-011** — The root row (the solution) shows no chevron. Its children start one indentation step to the
  right of it. It is always expanded: neither a double click nor a key collapses it (observed 2026-12-23), and the command
  that collapses a node refuses it and says why (decision).
- **SETREE-012** — Node text is drawn in the regular UI font, in near-white. The solution row's text is in the regular weight
  too (observed 2026-12-23).
- **SETREE-013** — Text that does not fit is cut off at the right edge of the tree, with no ellipsis. The user can scroll to
  it (SETREE-039), and the full text shows in a tooltip (SETREE-040).
- **SETREE-014** — When the rows are taller than the tree, a vertical scroll bar appears at the right edge of the tree.
  It has an arrow button at each end (a small filled triangle pointing up or down), a track and a thumb whose length
  is proportional to the visible fraction of the rows. What the mouse does on it is in SCROLLBAR-010 to SCROLLBAR-014
  ([../shell/scroll-bars.md](../shell/scroll-bars.md)).
- **SETREE-039** — **Horizontal scroll bar.** As soon as a visible row is wider than the tree, a horizontal scroll bar
  appears at the bottom of the tree, as high as the vertical one is wide, with the same parts (observed 2026-12-23).
  - The rows in view decide, so it comes and goes while the user scrolls up and down, and the rest of the tree need not be
    measured (decision). When the widest row in view needs less than the tree is scrolled to the side, the tree goes back as
    far as that row needs (decision).
  - The rows move as a whole, chevrons and icons included. The fill and border of a selected row go on to span the width of
    the tree (decision).
  - A wheel that turns to the side, or with Shift, scrolls to the side (decision, as in the lists with columns).
  - Where both bars show, the square between them is plain and lighter than their tracks and thumbs (THEMEDARK-126), and
    both bars end before it. With one bar there is no square, and that bar goes to the end (observed 2026-12-29).
- **SETREE-040** — **Tooltip of a cut-off row.** When the pointer rests on the text of a row that is cut off at either edge
  of the tree, a tooltip over the row shows the full text in one line, moved to the left as far as it must to fit
  (observed 2026-12-23; that it stays inside the window, as every tooltip does, is a decision). A row whose text shows as a
  whole has no tooltip (observed 2026-12-23).

### Root node

- **SETREE-015** — The root row is the solution. Its text is `Solution '<solution name>' (<n> of <m> projects)`, for
  example `Solution 'SampleSolution' (3 of 3 projects)`. The solution name is the solution file's name without its
  extension. (What `n` counts is an open question.)
- **SETREE-016** — The root row's icon is the solution icon (see Icons).

### Node kinds and their text

- **SETREE-017** — A solution folder shows its name and the folder icon. Solution folders can contain projects, other
  solution folders and files.
- **SETREE-018** — A project shows its name without the project file's extension, and an icon that depends on the
  kind of project (see Icons): class library, web application, test project.
- **SETREE-042** — **A project that is not loaded**, because it failed to load or because the user unloaded it, shows its
  name with ` (unloaded)` after it, such as `Sample.Library (unloaded)`, in the same near-white as other rows, and an icon
  of its own instead of the one of its kind (see Icons) (observed 2026-12-23).
  - It has a chevron, and is collapsed at first. Expanding it shows one row without an icon that repeats the text of the
    project, and none of its files (observed 2026-12-23). The place of the icon stays empty, so that the text starts where
    that of other rows at its depth does (decision). That row stands for nothing on the disk: it has no context menu, Enter
    does nothing on it, and a search does not find it beside the project (decision).
  - It has no status glyph (observed 2026-12-23).
  - Neither row's text says why the project failed to load (observed 2026-12-23). The row below the project has the reason
    as its tooltip, below the row, also when its text shows as a whole (operator, 2026-12-24; in the product neither row has
    a tooltip, observed 2026-12-23). It is the `message` that the state `workspace.solution` has for the project.
  - The reason comes from the tool that failed, so the tooltip shows it as text from outside: each of its lines on one line,
    without the empty ones, at most 20 lines of 160 characters, with "..." where something is left out. A tab becomes a
    space, and a character that could disguise the text, such as one that changes the direction of writing, shows as the
    replacement character (decision). The state `solution-explorer.tree` gives the row the same text as `tooltip`; the whole
    message is in `workspace.solution`.
  - *Revised (observed 2026-12-30):* below a project that the user unloaded, the row says in our own words that the project
    file was unloaded: "The project file is unloaded.", and has no tooltip. Such a project is collapsed when it is
    unloaded (SECTX-056). Below one that failed to load the row stays as it is.
- **SETREE-046** — **A container project**, one whose project file ends with `.dcproj` in any letter case, has an icon of its
  own (see Icons), here and wherever projects are listed with icons (operator, 2026-12-30). Its row shows the name without
  the extension, as that of any project (SETREE-018), and below it stand the files that the project names, with the icons of
  their types and nested as `file-nesting.md` says (SENEST-003) (capture, 2026-12-30). There is a **Dependencies** node only
  if the project is one of the .NET SDK style (SETREE-022), which such a project usually is not. While it is not loaded it
  looks like any other project that is not (SETREE-042).
- **SETREE-047** — **A container project is no C# project** (operator, 2026-12-30), whatever properties it has: a file that
  MSBuild includes in all projects of a folder can give it those of a test project or packages, for example. So Rustide
  (decision):
  - does not count it among the web projects or the test projects, and runs no tests in it;
  - does not start it, and does not list it among the projects that can be started (STARTBAR-014);
  - shows no NuGet window for it, leaves it out of the one for the solution, and does not miss packages in it;
  - gives it no references to projects, and does not offer it as one that others can reference;
  - does not hand it to the C# language services;
  - shows no page with properties for it (PROJPROP-051).

  It loads like any project, by its evaluation with MSBuild, and building it is what MSBuild makes of it. Nothing of this
  starts a container engine or asks one.
- **SETREE-019** — A folder inside a project shows its name and the folder icon.
- **SETREE-020** — A folder icon looks the same whether the folder is expanded or collapsed. This holds for solution
  folders and for project folders.
- **SETREE-021** — A file shows its full file name, including its extension, and an icon that depends on its type
  (see Icons).
- **SETREE-043** — **A linked file**, one that belongs to a project and lies outside the folder of its project file, has a
  small arrow over the lower left of its icon (see Icons), whatever its type (observed 2026-12-23 for a C# file and a YAML
  file; other types are a decision). Its row shows the name that the project gives the link, or else the file's own, and
  stands among the other files in the order of names (observed 2026-12-23). The state says `isLinked` (decision).
- **SETREE-022** — A .NET SDK-style project shows a **Dependencies** node as its first child (after any nodes listed as
  out of scope below). Its children are groups, in this order where present: **Analyzers**, **Frameworks**,
  **Packages**, **Projects**.
- **SETREE-023** — The **Projects** group lists each project the project references, by project name, each with the
  project reference icon. The referenced projects are listed alphabetically.
- **SETREE-024** — A project shows a **Properties** node, with the properties folder icon (a folder with a wrench),
  directly after **Dependencies**. It expands to the files the project keeps in its properties folder.
- **SETREE-025** — A web project shows a **wwwroot** node, with a globe icon, directly after **Properties** and before
  the project's other folders.
- **SETREE-026** — A file that has dependent (nested) files shows a chevron and expands to them. The nested files
  appear one indentation step deeper than the file they belong to. Which files nest under which is set by file
  nesting (see `file-nesting.md`).

### Order

- **SETREE-027** — Under the solution, solution folders come first, then projects. Each group is in the order of names
  (SETREE-038), for example `build`, `docs`, `Solution Items`, `src`. Projects that failed to load come after all other
  projects (observed 2026-12-23, directly under the solution; that it is the same in a solution folder is a decision), in
  the order of names among themselves (decision).
- **SETREE-028** — Under a project, the special nodes come first in this order: **Dependencies**, **Properties**,
  **wwwroot** (where present). Then the project's folders in the order of names (SETREE-038), then its files in that
  order.
- **SETREE-029** — Under a folder, subfolders come first, then files, each group in the order of names (SETREE-038).
  For example, in a folder holding `Models/`, `Services/`, `Customer.cs` and `appsettings.json`, the order is
  `Models`, `Services`, `appsettings.json`, `Customer.cs`.
- **SETREE-038** — **The order of names** is that of their characters, one after the other, without regard to case:
  - Digits are characters like others: `File1`, `File10`, `File2` (observed 2026-12-23, for files and folders).
  - A dot comes before an underscore, and both before letters: `.dotted.txt`, `_scored.txt`, `alpha.txt`, `Beta.txt`
    (observed 2026-12-23). Other signs are in the order of their Unicode numbers (decision).
  - Hyphens at the beginning do not count: `-dashed.txt` stands between `Beta.txt` and `File1.txt` (observed
    2026-12-23). Of two names that are the same without them, the one with fewer comes first (decision).
  - Nodes under **Dependencies** are in this order too (decision).

### Status glyphs

- **SETREE-030** — The status glyph slot sits between the chevron slot and the icon. In the captures it holds one of
  four small glyphs: a blue padlock, a red check mark, a green plus sign, or a red disc with a dark bar across it. The
  solution row's glyph sits just left of the solution icon. (The glyphs come from source control, which is outside
  the milestone; see Out of scope.)

### Selection

- **SETREE-031** — The row a context menu was opened on is drawn with a gray fill spanning the full width of the tree
  and a lighter one-pixel border around it (see Measurements). (How selection looks in other situations is an open
  question.)
- **SETREE-032** — A selected row with no context menu open looks the same as the row of an open context menu
  (SETREE-031): the same gray fill spanning the full width of the tree, the same lighter one-pixel border, and the
  node's text in its usual near-white (see Measurements). Seen in one capture, on an expanded node at depth one with
  its children shown below it. That capture does not show whether the tree had keyboard focus; how a selected row looks
  without keyboard focus is an open question.
- **SETREE-045** — **Several selected rows** (FILEOP-140, FILEOP-144) each have the look of SETREE-031 with a border of their own, also next to
  another selected row (observed 2026-12-23), and without the focus that of THEMEDARK-122 (decision). While their context menu is open, all of them
  keep it (observed 2026-12-23).
- **SETREE-041** — A row under the pointer does not change, neither at once nor later (observed 2026-12-23).
- **SETREE-033** — **Keys and double click.** While the tree has the keyboard focus, Up Arrow and Down Arrow select the
  row above or below and scroll it into view, stopping at the first and the last row (Down Arrow observed in the
  searched tree, SESEARCH-024, which behaves like the full tree by SESEARCH-026; the rest inferred). Enter, and a double
  click on a row, do this:

  | Node | Enter or double click |
  |---|---|
  | File | opens it in its editor, which gets the focus (observed, SESEARCH-021 and SESEARCH-050) |
  | Project | opens its project file (SETREE-034) |
  | Project that is not loaded | expands or collapses it (observed for Enter 2026-12-23; the double click inferred) |
  | Any other node with children | expands or collapses it (Enter on a folder observed, SESEARCH-021; the rest inferred) |
  | The solution, and a node without children | nothing (observed for a double click on the solution 2026-12-23; the rest inferred) |

  The other keys are in SETREE-034 to SETREE-037.
- **SETREE-034** — **Opening project files.** Enter and a double click on a project open its project file as text in the
  editor, which gets the focus, exactly as "Edit Project File" in its context menu does (SECTX-012) (capture: the
  options page has "Open project files with double-click or the Enter key when supported", on).
  - It is the setting `solution-explorer.open-project-files-with-enter-or-double-click`, on by default (operator,
    2026-12-18), which agents may change. Off, both expand or collapse the project (inferred).
  - **Expanding a project** is done with its chevron, and with the keyboard: Right Arrow expands the selected node, or
    goes to its first child if it is expanded; Left Arrow collapses it, or goes to its parent if it is collapsed or has
    no children. Both work on every node but the solution, which is always expanded, and with either value of the
    setting (decision, as in the options window's tree, OPTIONS-066). Opening the project file does not change whether
    the project is expanded.
  - "When supported": Rustide edits a project file while the project is loaded or still loading. A project that is not
    loaded expands or collapses instead (observed 2026-12-23), whatever the setting says; "Edit Project File" in its context
    menu goes on to open its file (decision). If the file is missing or cannot be opened, the message is that of opening any
    file (decision).
  - In the searched tree it is the same (SESEARCH-026). `solution-explorer.open` goes on to refuse nodes that are no
    files; a project's file is opened by `solution-explorer.edit-project-file` (decision).
- **SETREE-035** — **Going far with the keyboard.** While the tree has the keyboard focus, and in the searched tree too
  (SESEARCH-026):
  - Home and End select the first and the last row and scroll there (observed 2026-12-23).
  - Page Down selects the row as far below the selected one as makes the selected row the first and the new one the last
    of those in view: one row less than fit whole. Page Up goes as far up. Both stop at the last and the first row
    (observed 2026-12-23; that the way up is as long as the way down is inferred). At least one row is always gone
    (decision).
  - When the selected node is inside a collapsed one, they go on from that one, as Up and Down Arrow do; with nothing
    selected, Page Up and Page Down select the first row (decision).
- **SETREE-036** — **Numpad `+`, `-` and `*`** expand the selected node, collapse it, and expand it with everything below
  it (observed 2026-12-23).
  - On a node without children none of them does anything, and on the solution, which is always expanded, `+` and `-` do
    nothing (decision).
  - The `+`, `-` and `*` of the main keys do the same, because not every platform tells the two apart. While a word is
    being typed (SETREE-037) and a visible row begins with that word and the sign after it, the sign belongs to the word
    (decision).
  - The command of `*` is `solution-explorer.expand-all-descendants`, "Expand All Descendants", which takes the key of a
    node, or else the selected one. It is the counterpart of `solution-explorer.collapse-all-descendants` (decision).
  - However much there is below the node, the window never waits: what is to be expanded is worked out in the background
    and shown when it is complete. The state says so meanwhile with `isExpandingDescendants`. Collapsing anything by
    command, key or mouse before it is complete gives it up, and what is expanded or selected meanwhile stays (decision).
- **SETREE-037** — **Typing selects.** Typing letters while the tree has the keyboard focus selects the next row whose
  text begins with them, without regard to case (observed 2026-12-23):
  - Only visible rows count; nothing is expanded.
  - The first letter looks from the row below the selected one on, and after the last row from the first one on, the
    selected row last. So the same letter again, after the pause, goes to the next match.
  - Letters that follow quickly add up to a word. A letter that comes 0.6 seconds or more after the one before begins a
    new word (observed: after 0.5 seconds it was still added, after 0.7 seconds it was not; 0.6 is a decision).
  - Each further letter looks from the selected row on, itself included, so the selection stays while it still matches
    (decision). When nothing matches, the selection stays where it is (decision).
  - Digits and other signs count as letters. A space counts only within a word (decision). Keys with Ctrl or Alt are no
    typing.
  - The row that is selected scrolls into view.

### Changes of the solution

- **SETREE-044** — **The tree follows the solution without holding up the window** (decision). When the solution changes,
  such as when a project has loaded, a file was added or the nesting of files was switched, however many nodes are
  expanded:
  - The rows of the changed solution are worked out while the window goes on, and shown all at once when they are complete.
    Until then the rows are those from before, and they can be used as usual. Rows of two states of the solution are never
    mixed.
  - When the solution changes again before the rows are complete, they are still completed and shown, and those of the
    latest change follow; the changes in between are left out. So a solution that keeps changing, as while it loads, is
    shown meanwhile and not only once it stops. When the solution is closed or another one is opened, everything that is
    being worked out is given up.
  - What is expanded, collapsed and selected meanwhile stays, and so does how far the tree is scrolled.
  - The state says with `isFollowingSolution` that the rows of a changed solution are being worked out.

## Icons

Rustide draws every icon itself (AGENTS.md rule 16). This table records the metaphor and dominant colors seen; the
drawings must be our own and visibly different in detail.

| Node | Metaphor and dominant colors |
|---|---|
| Solution | A small window outline (light gray) with a violet product emblem in its lower right corner. Our emblem must be our own, not the observed product's logo. |
| Solution folder, project folder | A folder with a tab at top left, closed; light gold outline, muted tan fill. The same icon when expanded. |
| Class library project (C#) | A light gray rectangular frame with a green "C#" mark inside. |
| Web application project | A window outline (light gray, with a title strip) with a blue globe over its lower left corner. |
| Test project | A window outline (light gray) with a green laboratory flask over its lower left corner. |
| Container project (`.dcproj`) | A small blue whale that carries containers (operator, 2026-12-30). The observed one is another company's logo, so ours is a drawing of its own: a whale with an eye that looks to the right, its tail raised at the left, and three pale blue boxes in one row above its back. |
| Project that failed to load | Two overlapping light gray window outlines with a blue disc over the lower right corner, in which there is a mark. |
| Project unloaded by the user | The same two window outlines without the disc. |
| Dependencies | Three small light gray boxes joined by connector lines, like a tiny dependency graph. |
| Analyzers group | A few short horizontal light gray lines with a small marker, like a checklist. |
| Frameworks group | A small light gray box with a dotted row inside. |
| Packages group | A cluster of round dots, light gray and white. |
| Projects group, project reference | A light gray window outline with a header strip. |
| Properties folder | The folder icon with a white wrench over its lower left corner. |
| wwwroot folder | A blue globe. |
| C# file | A green "C#" mark, no page outline. |
| Linked file, over the icon of its type | A small white square, about 9 × 9 px, over the lower left of the icon, with a dark arrow that points up and to the right. |
| JSON file | A light gray page with a folded corner and curly braces on it. |
| YAML file inside a project | A light gray page with a folded corner and a brace-like mark. |
| Markdown file (`.md`) | A light gray page with a folded corner, on it a blue letter M and an arrow that points down (operator, 2026-12-30: not the plain page; our own drawing). |
| HTTP request file (`.http`) | A light gray page with a folded corner and a blue globe over its lower right corner (operator, 2026-12-30: not the plain page; our own drawing). |
| Nested YAML file with arrow | A light gray page with a folded corner and a small blue arrow at its left. Meaning unknown (open question). |
| Image file (`.ico`) | A small picture glyph. |
| Chevron, collapsed | A hollow light gray triangle pointing right. |
| Chevron, expanded | A filled light gray triangle pointing down and right. |
| Status: padlock | A small blue padlock. |
| Status: check | A small red check mark. |
| Status: plus | A small green plus sign. |
| Status: disc | A small red disc with a dark horizontal bar. |

## Measurements

The display scaling of the captures is unknown (the image files carry the default 96 DPI tag, and menu capital letters
are 9 image pixels tall, which suggests 100% scaling, but this is not confirmed). All sizes are in image pixels, as
measured in the captures. Colors were sampled from single pixels of the PNG captures with a script (System.Drawing
GetPixel); text is drawn with subpixel antialiasing, so text colors are the brightest sampled value, not an exact
value.

| Item | Value | How measured |
|---|---|---|
| Row height | 19 px | distance between the same feature on consecutive rows, several captures |
| Indentation step per depth | 18 px | text start of parent and child rows |
| Icon box | 16 × 16 px | extent of drawn icons (folder drawn 14 × 12 inside it) |
| Text start relative to icon box | icon box ends about 6 px before the text | project row |
| Status glyph | about 6–9 px wide, centered about 28 px left of the text start | padlock and check rows |
| Chevron | about 6 px wide, centered about 39 px left of the text start | collapsed and expanded rows |
| Tree background, Dark | #1F1F1F | pixel sample |
| Node text, Dark | near-white, brightest sample #FAFAFA | brightest pixel of glyphs |
| Chevron, collapsed, Dark | #CBCBCB | pixel sample |
| Chevron, expanded, Dark | #D6D6D6 | pixel sample |
| Row with open context menu: fill, Dark | #3D3D3D | pixel sample |
| Row with open context menu: border, Dark | #707070, 1 px | pixel sample |
| Selected row, no context menu: fill, Dark | #3D3D3D, across the whole width of the capture | pixel sample along the row |
| Selected row, no context menu: border, Dark | #707070, 1 px (only the bottom edge is inside the capture) | pixel sample |
| Selected row, no context menu: text, Dark | brightest sample #FAFAFA, same as an unselected row | brightest pixel of glyphs |
| Scroll bar width | 17 px | track extent |
| Scroll bar track, Dark | #2E2E2E | pixel sample |
| Scroll bar thumb, Dark | #4D4D4D, 9 px wide, centered in the track | pixel sample |
| Scroll bar arrows, Dark | #999999 filled triangles | pixel sample |
| Folder icon, Dark | outline #FFDE91, fill #8F7E58 | pixel sample |
| C# mark | green, about #7EE07E | pixel sample |
| Project frame | light gray, about #B2B2B2 | pixel sample |
| Solution emblem | violet, about #6A41B1 | pixel sample |
| Globe, wwwroot and web project | blue, about #51B4FF | pixel sample |
| Status padlock | #55AAFF | pixel sample |
| Status check and disc | #F44B56 | pixel sample |
| Status plus | #73D073 | pixel sample |

## Edge cases

- A file with no children (for example a JSON file with nothing nested) shows no chevron (SETREE-010).
- A C# file shows a chevron in the captures, except one that has no code elements to show (see Out of scope and the
  open questions).
- Long names are cut at the tree's edge (SETREE-013).
- A project whose project file lies outside the folder of the solution file, so that the solution names it with a path
  that goes up (`../tests/...`), shows its folders and files like any other project (SETREE-019, SETREE-029; observed,
  the operator's side-by-side comparison of 2026-12-22).

## Out of scope

These appear in the captures but belong to features outside milestone 1 (see the roadmap's backlog). Only their
appearance is recorded here.

- **Code elements under C# files.** The product shows a collapsed chevron on most C# files, which expands to the
  types and members in the file. That needs the language host.
- **Source control status glyphs** (SETREE-030 records only their look and position).
- **A source-hosting integration node** at the top of the solution, above the solution folders, with the hosting
  service's logo. It lists workflow files with their own icon (a page with a red "YML" label). Rustide must not use
  that service's logo.
- **A connected services node** at the top of a web project, above **Dependencies**, with a blue cloud-like icon,
  listing configured services (one child seen: a secrets entry with a gold key icon and the text
  `<name>.json (Local)`).
- **Container build files** with a blue whale-like icon. Rustide must draw its own container metaphor and must not use the
  container vendor's logo. (The nodes of container projects are in SETREE-046.)
- **The warning triangle of a package that was not restored** (open question 19): what the language host reports of a project
  does not say whether its packages were restored.
- **The References node** of a project of the older format (open question 18): the language host does not report such a
  project's references to assemblies.
- What comes back with a solution that is opened again: SOLSTATE-040 and SOLSTATE-041 in
  [../shell/solution-folder-state.md](../shell/solution-folder-state.md).

- The bold name of the startup project (open question 1): the tree gets no word of which project that is.

## Open questions

1. In `Solution '<name>' (<n> of <m> projects)`, what does `n` count: loaded projects, or projects shown? Please
   capture a solution with one unloaded project.
   **Observed 2026-12-23:** the projects that are loaded. With five projects, one of which cannot be loaded, the text
   says 4 of 5; after unloading another by its menu it says 3 of 5, although all five rows are shown
   (2026-12-23-23-25-37.png, 2026-12-23-23-33-31.png). *Differs from SETREE-012:* the solution row's text is in the
   regular weight. The only bold text in the tree is the name of the startup project.
2. Does the root solution row ever show a chevron? Can the user collapse the root? Please try double-clicking it and
   pressing Left Arrow on it.
   **Observed 2026-12-23:** no chevron at any time. A double click on it and Left Arrow leave the tree as it
   is; the root cannot be collapsed (2026-12-23-23-25-39.png, 2026-12-23-23-25-46.png).
3. SETREE-032 records a selected row with no context menu, but its capture does not show where keyboard focus was.
   Please capture: a row selected with a click, so the tree has focus; the same row after clicking into the document
   area, so the tree has lost focus; and a hovered row with no selection. For comparison, a capture of another tool
   window's tree (the source control changes window), taken while that window's title bar was not highlighted, draws
   its selected row with a #383838 fill spanning the tree's width, no border and near-white text. Whether Solution
   Explorer's unfocused selection looks like that is not known. *Answered (2026-12-18), except for hover:* with focus the
   row looks as in SETREE-031; without it, it is filled #383838 with no border (THEMEDARK-122), like the other tree.
   **Observed 2026-12-23 (hover):** a row under the pointer does not change at all, neither at once nor after 1.5
   seconds (2026-12-23-23-25-51.png, 2026-12-23-23-25-53.png).
4. How does multiple selection look (Ctrl+click, Shift+click)?
   **Observed 2026-12-23:** every selected row has the full look of SETREE-031, fill and border; neighboring selected
   rows are not joined, each keeps its own border. Ctrl+click adds a row; Shift+click selects from the row
   clicked before it to this one, across kinds of node (a solution folder and three projects) (2026-12-23-23-25-48.png,
   2026-12-23-23-25-49.png).
5. Which mouse actions expand and collapse a node? *Answered (2026-12-18):* a click on the chevron always; a double
   click except on files, and on projects by default (SETREE-033, SETREE-034).
6. Keyboard (Right and Left Arrow are decided, SETREE-034): what do numpad `+`, numpad `-`, numpad `*`, Home, End, Page
   Up and Page Down do? Does typing letters jump to a matching row (type to select), and how long is the typing pause
   before it restarts?
   **Observed 2026-12-23:**
   - Home and End select the first and the last row of the tree and scroll there.
   - Page Down selects the row one page further (the selected row moved to the top and the new one stood at the bottom,
     42 rows on) or the last row; Page Up from the last row selected the first row that was visible.
   - Numpad `+` expands the node and numpad `-` collapses it. Numpad `*` expands the node and everything below it (tried
     on a folder with five subfolders).
   - Right Arrow on a file without children does nothing.
   - Typing selects the next row, below the selected one, whose text begins with the letters typed, ignoring case, and goes
     on from the top after the last row. Only visible rows count: nothing is expanded. Letters typed quickly add up; the
     same letter again after the pause goes to the next match. The pause is between 0.5 and 0.7 seconds: a second letter
     after 0.5 seconds was still added, after 0.7 seconds it began a new word.
   (2026-12-23-23-28-04.png to 2026-12-23-23-28-13.png, 2026-12-23-23-28-27.png to 2026-12-23-23-30-00.png)
7. Is there a horizontal scroll bar when names are wider than the tree, or is text only clipped?
   **Observed 2026-12-23:** there is one, as soon as a visible row is wider than the tree: at the bottom, 17 px high like
   the vertical one, with an arrow button at each end. The text is clipped at the edge without an ellipsis. Where both bars
   show, the square between them is filled light gray (2026-12-23-23-27-57.png, 2026-12-23-23-28-05.png). *SETREE-014
   names only the vertical bar.*
8. Are expanded nodes and the scroll position restored when the solution is opened again?
   **Observed 2026-12-23:** the expanded nodes are, for the most part: after an exit and a start with the same solution a
   solution folder, its project, another project and a folder in it were expanded as before; the References node, which had
   been expanded, was collapsed. The scroll position and the selection are not: the tree stood at its top, with the startup
   project selected, where before it had been scrolled to its end with the last row selected. Show All Files of a project and
   a hidden solution folder are remembered as well (before: 2026-12-23-23-49-32.png, 2026-12-23-23-49-49.png; after:
   2026-12-23-23-51-12.png). **Decided by the operator (2026-12-30):** Rustide brings back all of it, the selection and the scroll
   position too (SOLSTATE-040).
9. How does the tree look with no solution open, and while a solution is loading?
   **Observed 2026-12-23 (in part):** with no solution open the window has its title bar, the toolbar with only the wrench of
   Properties at its left end, no search box, and below them an empty area in the background color, without any text
   (2026-12-23-23-55-12.png). While a solution is loading: not seen, because the small sample was loaded before the window
   could be captured. In the first moment afterwards the status glyphs were still missing and the names and icons were
   already complete (2026-12-23-23-54-32.png).
10. How do unloaded projects and projects that failed to load look (icon, text suffix)?
    **Observed 2026-12-23:** both show the project's name with `(unloaded)` after it, in the same near-white as other rows.
    The icon is not that of the kind of project but two overlapping light gray window outlines; for a project that failed to
    load, a blue disc with a mark in it lies over the lower right corner, for one unloaded by the user it does not. Neither
    has a status glyph.
    - Both have a chevron. Expanding shows one row without an icon that repeats the text of the project. No
      files are shown.
    - The project that failed to load stands after all other projects, not in alphabetical order (Broken after Web; not
      as SETREE-027 says). The one unloaded by the user was alone in its solution folder, so its order was not seen.
    - *Differs from SETREE-034:* Enter on a project that failed to load expands or collapses it, and opens nothing.
    (2026-12-23-23-32-18.png, 2026-12-23-23-33-31.png, 2026-12-23-23-34-05.png)
11. Does a row show a tooltip on hover (for example the full path, or the full name when it is cut off)?
    **Observed 2026-12-23:** only a row whose text is cut off: after a short time the full name appears in a tooltip over
    the row, moved to the left as far as it must to fit on the display. Rows that show their whole text (solution, folders,
    projects, files, a project that failed to load, a package that was not restored) show none, also after 3 seconds
    (2026-12-23-23-31-43.png, 2026-12-23-23-30-59.png).
12. Do numbers in names sort naturally (`File2` before `File10`) or character by character? Please capture a folder
    with `Item1`, `Item2` and `Item10`.
    **Observed 2026-12-23:** character by character: `File1`, `File10`, `File2`; `Item1`, `Item10` to `Item19`, `Item2`,
    `Item20`; the same for folders (`part10`, `part2`) (2026-12-23-23-27-57.png, 2026-12-23-23-28-04.png).
13. Do files and folders that start with a dot, or with an underscore, sort before letters?
    **Observed 2026-12-23:** yes, first the dot, then the underscore, then letters without regard to case: `.dotted.txt`,
    `_scored.txt`, `alpha.txt`, `Beta.txt`. A leading hyphen does not count: `-dashed.txt` stands between `Beta.txt` and
    `File1.txt`, where `dashed.txt` would be. A folder whose name begins with a dot is not in the tree of a .NET SDK-style
    project, because such a project does not include it (2026-12-23-23-27-57.png).
14. What does the corner badge on a C# file (a small page with an arrow) mean? Is it a file linked from outside the
    project folder?
    **Observed 2026-12-23:** yes. A C# file added from a folder outside the project has it, over the lower left of its icon,
    about 9 × 9 px, a white square with a dark arrow pointing up and to the right. The row shows the name given to the link
    and stands among the project's files in alphabetical order (2026-12-23-23-26-57.png).
15. What does the small blue arrow on a nested YAML file mean?
    **Observed 2026-12-23 (in part):** a YAML file linked from outside has the same white square with the arrow as a C#
    file (question 14). A small *blue* arrow was not seen on any file of this sample, so its meaning stays open.
16. What do the four status glyphs mean (padlock, check, plus, disc)? Recorded only for later; source control is
    outside the milestone.
17. A C# file in a Properties folder shows no chevron while other C# files do. Until code elements are supported,
    should Rustide show no chevron on any C# file? (Operator decision.)
    **Observed 2026-12-23:** in the product every C# file of the sample had a chevron. The decision stays with the
    operator.
18. Does a classic (non-SDK-style) C# project show **References** instead of **Dependencies**? Please capture one.
    **Observed 2026-12-23:** yes, **References**, as the first child and with the icon of Dependencies. It holds
    **Analyzers** first and then the references directly, alphabetically, each with an icon of two small boxes joined by a
    line; there are no groups for frameworks, packages and projects (2026-12-23-23-32-35.png). Other kinds of
    reference in such a project were not tried.
19. Does the Dependencies node look different when a package fails to restore (warning glyph)?
    **Observed 2026-12-23:** yes. A yellow warning triangle with a dark exclamation mark, about 9 px wide, lies over the
    lower right corner of the icon of **Dependencies**, of **Packages** and of the package itself. The texts stay as they
    are: the package is `<name> (<version>)` with the version that was asked for. The project's own row shows nothing.
    (2026-12-23-23-32-26.png, 2026-12-23-23-32-55.png)
