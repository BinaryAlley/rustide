# Options window

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: six operator-provided captures of the product (not kept in the repository): the Tools menu, the options dialog
with its first page, the same dialog with all sections collapsed, and, in a third size, with Text Editor, Projects and
Solutions, and Source Control expanded. Public documentation, as of December 2026:
https://learn.microsoft.com/en-us/visualstudio/ide/general-environment-options-dialog-box,
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-change-fonts-and-colors-in-visual-studio,
https://learn.microsoft.com/en-us/visualstudio/ide/personalizing-the-visual-studio-ide and
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio; for saving and
cancelling, the page about an older version,
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2017/ide/reference/options-dialog-box-visual-studio;
for the search box and resizing,
https://learn.microsoft.com/en-us/archive/blogs/zainnab/visual-studio-2013-preview-options-dialog-changes; for dialogs,
https://learn.microsoft.com/en-us/visualstudio/extensibility/ux-guidelines/application-patterns-for-visual-studio,
https://learn.microsoft.com/en-us/visualstudio/extensibility/ux-guidelines/layout-for-visual-studio and
https://learn.microsoft.com/en-us/visualstudio/extensibility/ux-guidelines/common-control-patterns-for-visual-studio.
The pages that name single option pages are listed in OPTIONS-030.

## Summary

The options window is where a user changes how Rustide behaves. On the left is a tree of sections and pages with a
search box above it, on the right the settings of the selected page. OK keeps the changes of all pages, Cancel drops
them. This spec covers the window, its tree, the kinds of controls on its pages, and what a feature hands over to get a
page of its own. Each page has its own spec; the first is [mcp-page.md](mcp-page.md), the MCP section that decides what
AI agents may do. The settings themselves are stored as ADR 0004 says.

Each requirement names its **stage** in brackets after its id, and its source: **capture**, **public documentation**,
**operator**, **inferred** (a reading of the evidence that a capture or the operator should confirm) or **decision** (a
choice of this project).

## Stages

| Stage | Name | What the user can do after it |
|---|---|---|
| 1 | The window with MCP | open the window, see all sections, choose on the MCP pages what agents may do, change the settings that already work |
| 2 | Find and fill in | search, controls for choices from a list, numbers and texts, a size that outlasts a restart, settings changed by agents |
| 3 | Section by section | each further section, after its own spec; the window itself no longer changes |

## Requirements

### Opening and closing

- **OPTIONS-001** (stage 1) — **Tools > Options...** opens the window (capture). It is the last row of the Tools menu,
  has a gear icon and no shortcut (capture; the public list of shortcuts has none either). Where it stands in the menu
  is MENUBAR-033. The command is `tools.options`.
- **OPTIONS-002** (stage 1) — **At a given page.** The command takes an optional page, so that a menu row or link of a
  feature can open the window there, as Git > Settings does (public documentation). The page's section is then expanded
  and the page selected. An unknown page is refused with a message and no window opens (decision).
- **OPTIONS-003** (stage 1) — **Without a page** it opens at the page selected when it was last closed, as long as
  Rustide runs, and after a start at the first page, MCP > General (decision; what the product does is open question 4).
- **OPTIONS-004** (stage 1) — **Only one.** There is never a second options window. If the command runs while it is
  open, the window comes to the front and goes to the given page, if any; changes made so far stay (decision).
- **OPTIONS-005** (stage 1) — **Modal.** While it is open, the main window and all floating windows take no clicks or
  keys (public documentation for dialogs in general). Everything behind it goes on: documents are drawn, builds, Git
  operations and agents keep working (AGENTS.md rule 24; decision). An agent's command that would open another dialog,
  such as the save prompt, is refused with a message that says which window is open (decision).
- **OPTIONS-006** (stage 1) — When Rustide has to close while the window is open, for example because the computer shuts
  down, the window's changes are dropped as with Cancel (decision).

### Look and size

- **OPTIONS-010** (stage 1) — **In the active theme.** The captured dialog is white because the product reuses an old
  dialog that ignores its theme. Rustide draws the window, its title bar and every control with theme tokens, and no
  surface of it is light in the Dark theme (operator; BUILDBASE-010 and BUILDBASE-011 apply). Colors: THEMEDARK-240 to
  THEMEDARK-246.
- **OPTIONS-011** (stage 1) — **Layout** (capture): a title bar with "Options" and a close button; at the left the
  search box and, right below it, the tree, which reaches down to just above the buttons; at the right the page area; at
  the bottom right "OK" and "Cancel". OK is the default button. The captured "?" button is left out, as in
  BUILDBASE-012. Sizes are under Measurements.
- **OPTIONS-012** (stage 1) — **Size and place.** The window opens centered over the main window (public documentation
  for dialogs). It can be resized at its edges and corners (public documentation; capture: several sizes, and a grip in
  the lower right corner). It has no minimize or maximize button (capture). At first it is 900 × 600 px, and never
  smaller than 640 × 420 px or larger than the screen's free area (decision).
- **OPTIONS-013** (stage 1) — **When resized**, the tree keeps its width and grows in height (capture: the same width in
  all sizes), the page area takes the rest, and the buttons stay in the corner (capture).
- **OPTIONS-014** (stages 1 and 2) — **The size is remembered** (public documentation for resizable dialogs), the place
  is not: until Rustide exits in stage 1, over a restart from stage 2 on. It is window layout, so it does not go into
  the settings file (ADR 0004; decision).
- **OPTIONS-015** (stage 1) — **A page taller than its area** has a scroll bar at its right, as tall as the search box
  and the tree together; tree, search box and buttons stay in place (capture). It is there only when needed (capture).
  Long texts wrap at the width of the area. Nothing is cut off at the smallest size (decision).

### The tree

- **OPTIONS-019** (stage 1) — **The product's sections are a reference, not a list to copy** (operator, 2026-12-18). What
  only makes sense with a Microsoft service, account or product is left out, such as the section for its coding
  assistant, since agents work through MCP. What is useful but tied to one vendor gets a general form and name, such as
  "Cloud" for its cloud service. What belongs to C# and .NET stays. A section that is left out is not in the tree at all,
  not even in red. Which is which is in the specs of the pages (`specs/options/pages/`).
- **OPTIONS-020** (stage 1) — **Sections, groups and pages.** The tree lists sections; inside them are pages and groups
  of pages, which can hold groups again: the captures show groups inside sections, and the public documentation names up
  to three further levels (Text Editor > C# > Code Style > Formatting > Indentation). An entry with something inside
  shows a chevron. Pages and groups of one level start at the same place, the group's chevron standing before its name
  (capture). Rows are 18 px tall, without icons (capture).
- **OPTIONS-025** (stage 1) — **The selected row** is filled over the tree's whole width, up to the scroll bar
  (capture). It looks different with and without the keyboard focus in the tree (capture; the colors are ours,
  THEMEDARK-241).
- **OPTIONS-021** (stage 1) — **MCP comes first**, before Environment, and is expanded when the window opens for the
  first time (operator for the place). All other sections start collapsed (decision). Which ones are expanded is
  remembered like the page (OPTIONS-003).
- **OPTIONS-022** (stage 1) — **Selecting** a page shows it at the right. Selecting a section shows its first page,
  while the section stays the selected row (capture: Environment, Projects and Solutions, and Text Editor show their
  page General, as the public documentation describes these pages, and Source Control shows Plug-in Selection, its first
  page). A group does the same with its first page (inferred). A click on the chevron, or a double click on the row,
  expands and collapses without changing the page (inferred).
- **OPTIONS-023** (stage 1) — Going to another page keeps what was changed on the one before (public documentation: OK
  and Cancel apply to all pages).
- **OPTIONS-024** (stage 1) — When the rows do not fit, the tree has the scroll bar of other trees (capture for the
  scroll bar; SETREE-014). It is the same tree control as in the rest of Rustide (AGENTS.md rule 58).

### Sections to come

- **OPTIONS-030** (stage 1) — **All sections of the product are planned**, one by one, each with a spec of its own
  (operator). Until then they stand in the tree in the captured order, below MCP. Their names and order are from the
  captures. Four sections were captured expanded; ▸ marks a group, whose own pages were not captured.

  | # | Section (capture) | Name in Rustide | Pages |
  |---|---|---|---|
  | 0 | none; first by the operator's decision | MCP | General, Dangerous Actions ([mcp-page.md](mcp-page.md)) |
  | 1 | Environment | same | capture, in this order: General, Accounts, AutoRecover, Documents, Extensions, Find and Replace, Fonts and Colors, Import and Export Settings, International Settings, Keyboard, Preview Features, Product Updates, Security, Tabs and Windows, Task List, Terminal |
  | 2 | Projects and Solutions | same | capture, in this order: General, ASP.NET Core, [serverless functions of a cloud service], Build And Run, Locations, Modernization, SDK-Style Projects, Service Dependencies ▸, VB Defaults, Web Package Management ▸, Web Projects |
  | 3 | Source Control | same | capture, in this order: Plug-in Selection, Git Global Settings, Git Repository Settings ▸; public documentation for the group: General, Remotes |
  | 4 | Work Items | same | none known |
  | 5 | Text Editor | same | capture, in this order: General, Advanced, Code Cleanup, File Extension, Inlay Hints, [notes above the code], All Languages ▸, ASP.NET Web Forms ▸, C# ▸, CSS ▸, Dockerfile ▸, F# ▸, HTML ▸, JavaScript/TypeScript ▸, JSON ▸, LESS ▸, Plain Text ▸, Razor (ASP.NET Core) ▸, Rest ▸, SCSS ▸, [the editor of a database server product] ▸, [that product's SQL dialect] ▸, Visual Basic ▸, XAML ▸, XML ▸, YAML ▸; public documentation for the groups: OPTIONS-034 |
  | 6 | Debugging | same | public documentation: General, Symbols, .NET/C++ Hot Reload |
  | 7 | [debugging .NET programs in the Linux system inside Windows] | Linux Debugging | none known |
  | 8 | [signing in to a cloud service] | Cloud Sign-In | none known |
  | 9 | Container Tools | same | public documentation: General, Single Project, Docker Compose |
  | 10 | Cross Platform | same | none known |
  | 11 | Database Tools | same | none known |
  | 12 | F# Tools | same | none known |
  | 13 | [a code hosting service] | Code Hosting | none known |
  | 14 | [coding suggestions] | Coding Suggestions | none known |
  | 15 | NuGet Package Manager | same | public documentation: General, Configuration Files, Package Sources, Package Source Mapping |
  | 16 | [tools for a database server product] | Database Server Tools | none known |
  | 17 | Test | same | public documentation: General |
  | 18 | Text Templating | same | none known |
  | 19 | Web Forms Designer | same | none known |
  | 20 | Web Live Preview | same | none known |
  | 21 | Web Performance Test Tools | same | none known |
  | 22 | Windows Forms Designer | same | public documentation: General |
  | 23 | XAML Designer | same | none known |

  A name in square brackets stands for one with a product name that Rustide must not use (AGENTS.md rule 19). For
  sections, the third column is what Rustide shows. For pages it is: "Cloud Functions" for the serverless functions,
  "Reference Hints" for the notes above the code, "Database Server Tools" for the database editor, as for section 16,
  and "SQL" for the dialect (decision, open questions 2 and 6). Names of languages, file types and frameworks stay as
  they are, because they say what the page is about (decision).

  What installed extensions added is left out: two sections, and two languages in Text Editor. The sections after
  Debugging are in the order of their names, extensions included, and so are the languages after All Languages
  (capture). Rustide keeps the captured places for its own names (decision).

  Sources for the pages that were not captured: options-text-editor-all-languages,
  options-text-editor-all-languages-tabs, options-text-editor-csharp-advanced, options-text-editor-csharp-intellisense,
  reference/options-text-editor-csharp-formatting, create-portable-custom-editor-options and
  configure-windows-forms-designer-options under https://learn.microsoft.com/en-us/visualstudio/ide/;
  version-control/git-settings,
  debugger/general-debugging-options-dialog-box, debugger/hot-reload, containers/container-tools-configure and
  test/test-explorer-faq under https://learn.microsoft.com/en-us/visualstudio/;
  https://learn.microsoft.com/en-us/aspnet/core/test/http-files; and
  https://learn.microsoft.com/en-us/nuget/consume-packages/nuget-visual-studio-options. They name the pages, not their
  order in the tree, and may leave some out.

- **OPTIONS-034** (stage 1) — **Pages inside the groups of Text Editor** that the public documentation names, order not
  seen: All Languages has General and Tabs; C# has Tabs, Advanced, a page for the completion list and the group Code
  Style with General, Naming and the group Formatting, which has Indentation, New Lines, Spacing and Wrapping; Rest, for
  files with HTTP requests, has Advanced. The tree lists these. A group of the table without a known page is listed
  without a chevron until its pages are known (OPTIONS-031).
- **OPTIONS-035** (stage 1) — **Languages.** An entry of a language belongs to the feature that brings the language. A
  language that Rustide gets and the table does not have, such as Rust or C++, is sorted in by name after All Languages
  (capture for the order; decision).
- **OPTIONS-031** (stage 1) — **Marked in red.** A page on which nothing works yet has its name in the not-implemented
  red (THEMEDARK-108), and so has a section or group in which no page works; the chevron takes the red too (operator;
  AGENTS.md rule 30, as NOTDONE-002). The pages of the table are in the tree in the same way. A section or group
  without a known page has no chevron.
- **OPTIONS-032** (stage 1) — **Selecting a red entry** shows its name as a heading and one sentence: "These settings
  are not available in Rustide yet." There are no controls, not even disabled ones (decision). A red section shows this
  for itself, not for its first page.
- **OPTIONS-033** (stage 1) — **The red goes by itself** as soon as a feature registers the page with a setting that
  works (NOTDONE-005). On a page where some settings work and others do not yet, the labels of the others are red and
  their controls disabled (NOTDONE-004).

### Page contents

- **OPTIONS-040** (stage 1) — **All pages are drawn the same way** by the window, from what the feature hands over
  (OPTIONS-070). A page is a column of settings and groups. A group is a thin frame around its settings, with a heading
  in its top line or without one, and can hold further groups (capture: "Sticky scroll" inside "Settings"). Settings
  outside any group stand above, between or below the frames (capture). Where the product sets a heading with a line
  beside it instead of a frame (capture, Source Control), Rustide uses the frame, so that all pages look alike
  (decision). Controls and texts are the window's, so no feature draws its own (AGENTS.md rule 58; decision).
- **OPTIONS-041** (stages 1 and 2) — **The kinds of controls.** The captures show the first six:

  | Kind | Stage | Look and behavior |
  |---|---|---|
  | Check box | 1 | box at the left, label at its right (capture). A click on the box or the label switches it, and so does Space while it has the focus (inferred). It never opens a window (public documentation) |
  | Dependent setting | 1 | indented below the one it depends on, and disabled, label included, while that one does not allow it; its value still shows (capture) |
  | Check box as a heading | 1 | a check box in the top line of a frame, in the heading's place; the settings in the frame depend on it (capture: "Track changes" with its tracking mode; that they are disabled while it is off is inferred) |
  | Text | 1 | one or more lines of information that cannot be changed (capture) |
  | Choice from a list | 2 | label at the left, a drop-down box at the right, or label above and the box below it (capture); wide enough for its longest entry (public documentation), also where the captured one is as wide as the page (decision) |
  | Number | 2 | label at the left, a narrow box at the right (capture); the digits right-aligned (capture on one page; on another they are left-aligned, and Rustide has one kind, decision) |
  | Text box | 2 | label at the left or above, a box for one line; for a folder or file with a "Browse..." button that opens the operating system's picker (public documentation) |
  | Button | 1 | changes settings of its page or opens a question; what it changes waits for OK like any other change (decision) |
  | Link | 1 | opens something to read, such as a part of the manual (public documentation) |
  | Description | 1 | one to three sentences under a label, dimmer than the label (THEMEDARK-243; decision) |

  Another kind, such as a list of colors or of shortcuts, is added to the window when a page needs it, for all pages
  (decision).
- **OPTIONS-042** (stage 1) — **Restart.** A setting that only works after a restart says so after its label, "(requires
  restart)" (capture). When OK changed such a setting, the status bar says "Some changes take effect after Rustide is
  restarted." Rustide does not restart by itself (decision).
- **OPTIONS-043** (stage 1) — **What a setting shows** when the window opens is its value in force. If a setting the
  user has not touched in this window changes meanwhile, such as by an agent, the window shows the new value. A setting
  the user has touched keeps the user's choice (decision).

### OK, Cancel and when changes count

- **OPTIONS-050** (stage 1) — **OK** keeps the changes of all pages and closes the window (public documentation). They
  all take effect together, at once, and are then written to the settings file in the background (ADR 0004). Only
  settings whose value the user changed are written, so that OK without changes changes nothing (decision; the MCP pages
  add one case, MCPOPTIONS-034).
- **OPTIONS-051** (stage 1) — **Cancel**, Esc and the title bar's close button close the window and drop the changes of
  all pages (public documentation for Cancel), without asking (inferred). What was changed elsewhere while the window
  was open is not taken back.
- **OPTIONS-052** (stage 1) — Nothing on a page takes effect before OK, with one exception, OPTIONS-053. There is no
  Apply button (capture).
- **OPTIONS-053** (stage 2) — **Shown at once.** A setting can be declared as one that has to be seen to be chosen, the
  color theme above all. Choosing a value then changes all of Rustide at once, the options window included, but only as
  a preview: nothing is written until OK. Cancel, Esc and the close button bring back the value from before the window
  was opened, however many were tried. After a crash the old value is back as well, because nothing was written. Opening
  the drop-down list or moving through its entries changes nothing, only choosing one does (decision; in the product's
  documentation the theme is chosen and then confirmed with OK). A setting that decides what agents may do can never be
  declared so (MCPOPTIONS-051).
- **OPTIONS-054** (stage 2) — **Wrong input.** A number outside its limits, or a text a setting cannot accept, is kept
  in its box. When the box loses the focus, it gets the warning border and a line under it says what is expected, for
  example "Enter a whole number from 1 to 24." (decision). OK with a wrong input anywhere saves nothing and keeps the
  window open: it goes to the first page with one, in the tree's order, focuses the box and shows the line. Cancel works
  as always.
- **OPTIONS-055** (stage 1) — When the settings file cannot be written, the choices still hold until Rustide exits (ADR
  0004), and the status bar says "The settings could not be saved. They are lost when Rustide closes." (decision).

### Search

- **OPTIONS-060** (stages 1 and 2) — **The search box** reads "Search Options (Ctrl+E)" while it is empty and does not
  have the focus, and has a magnifier at its right end (capture). With the focus the text is gone and the box has
  another border (capture; SESEARCH-007). Ctrl+E focuses it and selects its text (capture for the key, the rest
  inferred). It does so only in this window; the chords that begin with Ctrl+E in the main window are not affected. In
  stage 1 the box is shown with its placeholder in the red and takes no input (NOTDONE-004).
- **OPTIONS-061** (stage 2) — **What it finds.** Typing narrows the tree to the pages that match and the sections they
  are in, all expanded (public documentation for searching both the tree and the pages; that the tree is narrowed is
  inferred). A page matches when every typed word is found, regardless of case, in its name, the names above it, the
  labels, descriptions and choices of its settings, or the search words the feature gave it. Red pages are found by
  their name (decision).
- **OPTIONS-062** (stage 2) — If the selected page no longer matches, the first that does is selected. On the page the
  matching letters are marked (THEMEDARK-246) and the first match is scrolled into view (decision). With no match the
  tree shows "No settings found." and the page area stays as it was.
- **OPTIONS-063** (stage 2) — Enter in the search box moves the focus to the first match on the page and does not press
  OK. Esc with text in the box empties it and brings the whole tree back; Esc in the empty box closes the window
  (decision). A cross takes the magnifier's place while there is text; clicking it empties the box (inferred from
  SESEARCH-009). The box starts empty each time the window opens.

### Keyboard

- **OPTIONS-065** (stage 1) — When the window opens, the tree has the focus. Tab goes from the search box to the tree,
  the page's controls from top to bottom, OK and Cancel, then around again; Shift+Tab goes back (inferred).
- **OPTIONS-066** (stage 1) — In the tree, Up and Down select, Right expands, Left collapses or goes to the section,
  Home and End go to the first and last row (public documentation for the arrows; the rest inferred). Enter presses OK,
  as everywhere in the window except in the search box, in an open list and on another focused button or link
  (decision).
- **OPTIONS-067** (stage 1) — The focused control has a visible outline (THEMEDARK-245; decision).
- **OPTIONS-068** (stage 2) — **Letters.** Labels can have an underlined letter (capture: on the pages of Projects and
  Solutions and of Source Control, not on those of Environment and Text Editor). Alt with the letter moves the focus to
  the control and switches a check box (inferred, as BUILDBASE-012). The underlines show while Alt is held (decision).

### What a feature hands over

The contract for pages, an extension point (AGENTS.md rules 57 to 60). All of it is a decision.

- **OPTIONS-070** (stage 1) — **A feature registers** sections, groups of pages, pages and settings; the window holds no
  list of any feature's pages. Adding, removing or filling in a page needs no change to the window.
  - A **section, group or page** has a stable id, a name, the id of what it is in, its place among its neighbors, and
    further search words.
  - A **setting on a page** names a registered setting (ADR 0004) and gives the label, the description if any, the kind
    of control, what is allowed (the choices with their names, or the limits of a number), the setting it depends on,
    whether it requires a restart, whether it is shown at once (OPTIONS-053), and who may change it (OPTIONS-081).
    Default and stored name come from the setting itself.
  - **Text** is fixed or follows something that changes, such as the number of connected agents.
  - A **button** or **link** names a command.
- **OPTIONS-071** (stage 1) — **Announced entries.** A section, group or page can be registered with its name and place
  only. That is how the entries of OPTIONS-030 get into the tree. When a feature later registers its page under the same
  id, it fills the entry in, which keeps its place. Two pages with contents under one id are an error at start-up, which
  a test finds.
- **OPTIONS-072** (stage 1) — **Order.** Entries stand in the order of their places. A section that names no place, such
  as one of an extension, is sorted in by name after Debugging, and a language after All Languages (capture,
  OPTIONS-030).
- **OPTIONS-073** (stage 1) — **Removing a feature** removes its settings from the window. An entry that OPTIONS-030
  announces stays and is red again.
- **OPTIONS-074** (stage 2) — Choices that take time to find, such as the installed fonts, may arrive later: the control
  shows the present value and, in its list, "Loading...", and the window never waits (AGENTS.md rule 24).
- **OPTIONS-075** (stage 2) — **The test of this contract is the color theme**, whose page gets its own spec. It must be
  possible to register, without any change to the window: the page General in Environment with the group "Visual
  Experience" and the choice "Color Theme:" (capture), whose entries are the installed themes, including ones that
  extensions add later, and which is shown at once (OPTIONS-053). Choosing another theme redraws all of Rustide, this
  window and its open page included, without losing other changes made in it, the focus or the scroll position. OK keeps
  the theme, Cancel brings back the one from before.

### Settings that exist today

- **OPTIONS-078** (stage 1) — **Projects and Solutions > General** has the check box "Search within external items", the
  setting of SESEARCH-017, outside any group. It is the one setting that works already; changing it here and in the
  search box's list is the same. The captured page does not have it, only other check boxes about Solution Explorer, in
  a list without a heading; it is the page where a user looks for it (decision). When the page gets its spec, it goes to
  the end of that list.
- **OPTIONS-079** (stage 3) — **Other choices that Rustide remembers** get a place when the page named here is
  specified. Until then they are not in the window (decision). The setting itself is built together with its feature and
  kept in the settings file, also while its page is missing (operator, 2026-12-18; AGENTS.md rule 57):

  | Choice | Spec | Page |
  |---|---|---|
  | Completion mode or suggestion mode | COMPLETION-080 | Text Editor > C#, the page for the completion list (decision) |
  | Tabs in several rows | DOCWELL-034 | Environment > Tabs and Windows (decision) |
  | Force push allowed | GITREMOTE-043 | Source Control > Git Global Settings (public documentation) |
  | Commit All includes new files; ask before staging or committing unsaved files; check the server for new commits | the Git specs | Source Control > Git Global Settings (decision) |
  | Show the Output window when a build starts; show the Error List when a build fails. Both are on by default | BUILD-050, BUILD-051 | Projects and Solutions > General (capture) |
  | Light or dark tooltips | GITBASE-064 | Environment > General (decision) |

  Choices made with a button of their own window, such as the severities of the Error List (ERRORLIST-012) and word wrap
  in Output (OUTPUT-033), are not repeated here.

### Agents and automation

- **OPTIONS-080** (stage 1) — **The window belongs to the user.** None of its commands can be run by an agent, whatever
  its permissions: not opening it, not changing, searching or selecting in it, not OK and not Cancel. If an agent could
  open it, keys the user is typing at that moment could switch something on; if it could press OK, it could confirm what
  the user is still thinking about. An agent that tries gets the result "This did not run. Only the user can use the
  Options window.", and nothing else happens (decision; ADR 0006, point 7).
- **OPTIONS-081** (stage 2) — **Agents change single settings without the window**, with `options.change-setting`, which
  takes a setting's name and its new value, checks it as the window does, takes effect at once and returns the old
  value. It works only for settings declared as harmless for agents. A setting is **for the user only** when it decides
  what agents may do, or switches off a question, a limit or another protection, such as allowing force push. A setting
  whose feature says nothing about this is for the user only (decision, open question 3).
- **OPTIONS-082** (stage 1) — **Other commands do not reach into the window.** A command that acts on the control with
  the focus, such as Paste or Delete (MENUBAR-030), does for an agent what it would do if the window were not open, and
  never changes a control of the window (decision).
- **OPTIONS-083** (stage 1) — **What agents can read** (AGENTS.md rule 61):
  - `options.window`: null while it is closed; otherwise the selected page, the tree with each entry's name, whether it
    is expanded and `isImplemented` (NOTDONE-006), and the page's settings with label, value shown, whether it was
    changed and not yet confirmed, whether it is enabled, and any message about wrong input;
  - `options.settings`, also while the window is closed: each registered setting with its name, page, label,
    description, value in force, default, what is allowed, whether it requires a restart, and whether an agent may
    change it.
- **OPTIONS-084** (stage 1) — **What each command needs** when an agent runs it (ADR 0006):

  | Commands | For an agent |
  |---|---|
  | `tools.options`, and every command of a feature that opens this window, such as `git.show-settings` | not possible, user only |
  | `options.select-page`, `options.expand-section`, `options.collapse-section`, `options.search` | not possible, user only |
  | `options.set-value`: changes a control in the window | not possible, user only |
  | `options.accept` (OK), `options.cancel` | not possible, user only |
  | `options.change-setting` for a setting declared as harmless | harmless |
  | `options.change-setting` for any other setting | not possible, user only |
  | reading `options.window` and `options.settings` | harmless |

- **OPTIONS-085** (stage 1) — The window works headless as well: the commands above do the same without a screen
  (AGENTS.md rule 22). What is refused is everything that comes in through the way open to agents, so tests run these
  commands as a person's actions (ADR 0006, point 5; decision).

## Measurements

From the captures, in image pixels at what is likely 100% display scaling. Colors were not taken (OPTIONS-010).

| Item | Value | How measured |
|---|---|---|
| Captured window, without its border | 1069 × 537 and 1057 × 731 px, of which the title bar is 30 px | pixel row and column |
| Search box | 242 × 21 px, 7 px from the left edge, 8 px below the title bar | pixel row and column |
| Tree | 242 px wide in all captures; 5 px below the search box; 413, 481 and 607 px tall | pixel row and column |
| Space below the tree | 21 px to the top of the buttons | pixel column |
| Tree row | 18 px; names of sections 26 px, names of pages and groups in them 45 px from the tree's left edge; each level 19 px | row pitch, glyph extents |
| Selected row | 18 px tall; starts 2 px inside the tree's left edge and ends at the scroll bar, or without one at the right edge | pixel row and column |
| Scroll bar of the tree | 17 px wide, inside the border; not there when all rows fit | pixel row |
| Page area | 18 to 20 px right of the tree, 15 px from the window's right edge | frame lines |
| Scroll bar of a page | 17 px wide, 14 px from the window's right edge | pixel row and column |
| Group frame | 1 px line; the heading stands in its top line, 8 px from the left; a frame inside another is 6 px further in on both sides | pixel row and column |
| Check box | 13 × 13 px, label 6 px after it; rows 18, 19 and 21 px apart on three pages; dependent ones 10 and 20 px further in on two pages | pixel column and row |
| Drop-down box | 21 to 23 px tall; 92 to 210 px wide for different contents, and 636 px on the page with the label above | pixel row and column |
| Number box | 30 × 21 px, 25 px apart; 56 px wide on another page | pixel row and column |
| Buttons | 86 × 24 px, 9 px apart, 12 px from the right and 15 px from the bottom edge | pixel row and column |

Rustide uses 12 px of space to all edges of the window, as the public layout guidelines say for dialogs, and one set of
sizes for all pages: check box rows 19 px apart, dependent settings 20 px further in, drop-down boxes 21 px tall, and
the measured sizes otherwise (decision).

## Edge cases

- **A remembered page that no longer exists**, because its feature was removed: the first page is shown.
- **The settings file has not been read yet** when the window opens right after the start: it shows the defaults, and
  takes over the values when they arrive, except where the user was faster (OPTIONS-043). The MCP pages wait instead
  (MCPOPTIONS-045).
- **Another Rustide is running**: it keeps its values until it is started again (ADR 0004). For permissions see
  MCPOPTIONS-044.
- **A screen smaller than the smallest size**: the window takes the size of the screen, and the page scrolls.

## Out of scope

- The contents of all pages except the two of [mcp-page.md](mcp-page.md) and OPTIONS-078.
- Putting a page back to its defaults, importing, exporting and synchronizing settings. Whatever comes of it must not
  let an agent or a file from elsewhere change the MCP section (MCPOPTIONS-050).
- Opening a page from the Search box in the menu strip (public documentation), until Rustide has that search.

## Open questions

1. *Partly answered (capture, 2026-12-18):* Text Editor, Projects and Solutions, and Source Control are in OPTIONS-030.
   Still missing, in this order: the group C# in Text Editor with Code Style and Formatting expanded; All Languages, and
   one other language; Git Repository Settings; Debugging; NuGet Package Manager; Test; the groups Service Dependencies
   and Web Package Management; and the remaining sections. Default until then: the tree lists the pages that the public
   documentation names.
2. Five sections have product names in their names. May Rustide call them "Linux Debugging", "Cloud Sign-In", "Code
   Hosting", "Coding Suggestions" and "Database Server Tools"? Default: yes, and they are listed like all others. The
   names then go into `docs/feature-names.md`.
3. May AI agents change ordinary settings, such as those of the editor, by themselves? *Answered (operator,
   2026-12-18):* yes, since they can be set back, but never settings that protect the user, and never the MCP section.
4. Please open the options, go to another page, close them with OK, and open them again: which page is shown? And after
   a restart? Default: the last page, until Rustide is closed.
5. Please type a word into the search box of the options, such as "tab", and capture the window. Default: the tree shows
   only the pages that match.
6. Four entries inside the captured sections have product names in their names. May Rustide call them "Cloud Functions"
   (Projects and Solutions), "Reference Hints", "Database Server Tools" and "SQL" (Text Editor)? Default: yes. The names
   then go into `docs/feature-names.md`.
