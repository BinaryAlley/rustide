# New project

Observed in: Visual Studio 2022 (17.14), Windows 10, Dark theme, 100% display scale, main window 1920 × 1040 px, with the
operator's settings and solutions of our own
Observer: agent session, 2026-12-25
Sources: https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-new and
https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-new-list (which kinds of projects the .NET SDK offers);
https://learn.microsoft.com/en-us/visualstudio/ide/create-new-project (page dated 2026-10-08)

## Summary

A programmer begins a solution, or lets one grow, by choosing a kind of project, naming it and saying where it goes. One dialog
does both: it creates a project with a new solution, or adds a project to the open one. It leads through up to three
pages: the kind, the name and place, and the options of that kind. Adding a project that exists already is a file picker.

Each requirement names its stage and its source: **observed**, **public documentation**, **inferred** or **decision** (a choice
of this project). Labels in quotes are the observed ones. The examples use a solution `Water` with the projects
`River.Gate` (console program) and `River.Core` (library).

## Stages

| Stage | What the user can do after it |
|---|---|
| 1 | create a console program or a library, or any other kind the SDK offers, in a new solution or in the open one; add an existing project |
| 2 | see the kinds used last, and get earlier searches offered |

## Requirements

### Opening

- **NEWPROJ-001** (stage 1) — **A new solution.** File > New > Project..., the toolbar button and Ctrl+Shift+N (FILECMD-010) open the
  dialog with the heading "Create a new project", also while a solution is open (observed).
- **NEWPROJ-002** (stage 1) — **Into the open solution.** File > Add > New Project... and Add > New Project... in the menu of the solution
  and of a solution folder open the same dialog with the heading "Add a new project" (observed for the solution). Opened from a
  solution folder, the project is placed in that folder of the solution, while its files go where NEWPROJ-023 says (inferred).
- **NEWPROJ-003** (stage 1) — **The dialog** is one window over the main window, which cannot be used meanwhile. It has a cross and a button
  for maximizing, and no title text. Its pages follow each other in the same window with "Back" and "Next"; the last page has
  "Create" in the place of "Next" (observed). Esc closes it on every page without creating anything (observed on the last page).
- **NEWPROJ-116** (stage 1) — **Who hears the keys** (decision, 2026-12-26). No key is ever without an effect because what had the focus is no longer there. Only what is drawn takes part in the order of
  Tab: the list of the kinds, for example, does not while a sentence stands in its place. When the control with the focus goes away, the focus goes to the first control of the page. An open list closes when
  another page is shown, when the focus leaves it, for example with Alt+S, and when the box that it belongs to goes away.

### First page: the kind of project

- **NEWPROJ-010** (stage 1) — **Parts** (observed). At the left, under the heading, the kinds used last (NEWPROJ-018). At the right, from top to
  bottom: a search box "Search for templates (Alt+S)" with a magnifier and, beside it, the link "Clear all"; three filters in a
  row; the list; and at the lower right "Next".
- **NEWPROJ-011** (stage 1) — **Which kinds are offered**: those of the .NET SDK that Rustide uses for the solution, as `dotnet new list` names them,
  with those the user has installed there; only kinds of projects, not of single files or solutions (decision). Rustide keeps
  no list of its own. For the usual kinds it has an icon and one sentence of its own; any other kind shows its name, the
  author's description when it has one, and a general icon (decision). A kind that says itself that it cannot be used here, for example
  on this operating system, is left out, as `dotnet new list` does. Names and descriptions are in English, as all of Rustide is,
  whatever the language of the system (decision, 2026-12-26).
- **NEWPROJ-057** (stage 1) — **Which SDK** (decision, 2026-12-26): for the open solution the one that its folder chooses, by a
  `global.json` there or above; for a new one the one that the remembered location chooses (NEWPROJ-030). The project is always
  created with the SDK that the folder it goes to chooses. If the user picks a location where that is another one, and it does not
  offer the kind or a chosen option, "Create" fails as NEWPROJ-045 says and names the SDK and the `global.json`.
- **NEWPROJ-114** (stage 1) — **No SDK that a folder brings along** (decision, 2026-12-26). A `global.json` can name places where SDKs are to be looked for
  (`paths` in its `sdk`), and the programs that lie there would run in the language host. Listing kinds and creating a project never use such an SDK: when
  the `global.json` that counts for the chosen folder names any place but the one of the installed .NET (`$host$`), both are refused with a sentence
  that names the file, for people and agents alike, and nothing of the SDK is run or looked for. `version`, `rollForward` and the installed SDKs work as before.
  Loading, building and testing a solution is not refused: all of these run what the solution brings along anyway, and need permissions for it.
  A file that Rustide cannot read as a whole is refused in the same way, because the .NET runtime reads some of these: one with text after its end, for example, or with a
  comment that does not end. Only a file without any JSON object in it, which names nothing for the runtime either, counts as one that chooses nothing.
- **NEWPROJ-115** (stage 1) — **The folder in which Rustide was started counts for nothing** (decision, 2026-12-26). The language host, in each of its modes, has the folder of its
  own program as its current folder, whoever starts it and wherever, so that no file beside which Rustide happens to be started chooses an SDK or anything else for it.
  - **Nor do the folders above the language host**, such as a folder for downloads in which Rustide was unpacked. The language host comes with a `global.json` of its own beside its
    program that chooses nothing, and the search for places of SDKs ends at it. When that file is missing and another one above the host counts in its place, the host looks for no
    SDK at all, in any of its modes: listing and creating are refused as in NEWPROJ-114, and loading, building and testing say that there is such a file and what to do.
  - **A program that Rustide starts by its name**, such as `dotnet`, is looked for only in the absolute folders of the `PATH`. A relative one, such as `.`, would mean the folder in
    which Rustide was started. When no other folder has the program, it is missing, with the same message as always.
  - **When the system does not say where Rustide's own program is**, the language host and the debugger, which lie beside it, are not looked for in the current folder. They are not
    started, and the message says why.
- **NEWPROJ-058** (stage 1) — **One row for each kind and language**, also when several versions of .NET offer it: each version of the SDK
  brings its own edition of the kind, and the framework chosen on the third page decides which edition is used (decision, 2026-12-26).
- **NEWPROJ-117** (stage 1) — **Two kinds with the same short name and language** (decision, 2026-12-26), such as one of the SDK and one that the user has installed under the name `console`, are both offered.
  The dialog tells them apart by their `group` (NEWPROJ-082), in any letter case like the other names: what is clicked is what is selected, created, and listed among the kinds used last. For the commands and states of an agent nothing changes.
- **NEWPROJ-118** (stage 1) — **"Visual Basic"** (decision, 2026-12-26) is what the labels and the filter of the languages say for the language that the .NET SDK calls `VB`. The search finds it by both.
  The mark in the picture (NEWPROJ-070), the commands and their values keep the short form.
- **NEWPROJ-059** (stage 2) — The kinds that come with optional parts of the SDK (workloads, such as those for phones) are offered too. Until
  then they are missing (decision, 2026-12-26).
- **NEWPROJ-012** (stage 1) — **A row** (observed) has an icon at the left, the name, below it the description, which wraps to a second line when
  it is long, and below that a line of small labels: the language, the platforms and the types of project. The name is not
  bold. A kind that exists in several languages has one row for each, with the language in the icon and as the first label.
  All rows of a list have the same height (decision, 2026-12-26): that for two lines of description when one of the shown kinds needs them, or else that for one.
- **NEWPROJ-070** (stage 1) — **Pictures and sentences of the usual kinds** (decision, 2026-12-26). A kind is known by the short name that it has for
  `dotnet new`; its row shows the picture and, in the place of the author's description, the sentence of the table below. The language is
  a mark that is laid over the lower right corner of the picture: "C#" on green, "F#" on blue, "VB" on violet. Another language has
  no mark; its label says which it is. A kind that is not in the table has the picture "other".

  | Kind (short name) | Picture | Sentence |
  |---|---|---|
  | Console App (`console`) | console | A program that runs in a terminal and talks to its user in text. |
  | Class Library (`classlib`) | class-library | Code without a program of its own, for other projects to share. |
  | Razor Class Library (`razorclasslib`) | control-library | Pages and components that several web sites can share. |
  | MSTest Test Project (`mstest`) | test | Automatic tests for your code, written with MSTest. |
  | NUnit Test Project (`nunit`) | test | Automatic tests for your code, written with NUnit. |
  | xUnit Test Project (`xunit`) | test | Automatic tests for your code, written with xUnit. |
  | MSTest Playwright Test Project (`mstest-playwright`) | test | Tests that use a web site in a real browser, written with MSTest and Playwright. |
  | NUnit Playwright Test Project (`nunit-playwright`) | test | Tests that use a web site in a real browser, written with NUnit and Playwright. |
  | ASP.NET Core Empty (`web`) | web-site | A web server that answers with one line of text, to build on from nothing. |
  | ASP.NET Core Web App, Razor Pages (`webapp`, `razor`) | web-site | A web site in which each page has its own file and the code that belongs to it. |
  | ASP.NET Core Web App, Model-View-Controller (`mvc`) | web-site | A web site that keeps its data, its pages and the handling of requests apart. |
  | Blazor Web App (`blazor`) | web-site | A web site with interactive pages, on the server or in the browser, without writing JavaScript. |
  | Blazor WebAssembly Standalone App (`blazorwasm`) | web-site | A web site whose code runs wholly in the browser, so any server for files can host it. |
  | ASP.NET Core Web API (`webapi`) | web-api | A server that other programs ask for data over HTTP. |
  | ASP.NET Core Web API, native AOT (`webapiaot`) | web-api | A server for data over HTTP that is compiled to machine code, to start fast and stay small. |
  | ASP.NET Core gRPC Service (`grpc`) | web-api | A server whose functions other programs call over gRPC, with messages in a compact form. |
  | Worker Service (`worker`) | service | A program without a window that keeps working in the background. |
  | MCP Server App (`mcpserver`) | service | A server that gives AI agents tools to work with. |
  | Windows Forms App (`winforms`) | desktop | A desktop program for Windows whose windows are put together from ready controls. |
  | WPF Application (`wpf`) | desktop | A desktop program for Windows whose windows are described in XAML. |
  | Windows Forms Class Library (`winformslib`) | class-library | Code for Windows Forms programs to share, such as whole windows. |
  | WPF Class Library (`wpflib`) | class-library | Code for WPF programs to share, such as whole windows. |
  | Windows Forms Control Library (`winformscontrollib`) | control-library | Controls of your own for the windows of Windows Forms programs. |
  | WPF Custom Control Library (`wpfcustomcontrollib`) | control-library | New controls for WPF programs whose look can be exchanged. |
  | WPF User Control Library (`wpfusercontrollib`) | control-library | Controls for WPF programs, put together from those that exist. |

  - **Platforms** (decision, 2026-12-26). `dotnet new` does not say on which platforms a kind runs, so the labels and the filter of the platforms
    (NEWPROJ-012, NEWPROJ-015) come from this table: Windows for the kinds whose sentence speaks of Windows Forms or WPF; Linux, macOS and Windows for
    all others in it. A kind that is not in the table has no label for a platform and is found only under "All platforms", so that Rustide claims
    nothing that it does not know.
  - A picture is 28 px (see Measurements) and is there for every display scale, so that it is never enlarged or reduced.
  - There is a picture "empty-solution" too, for the row of an empty solution. No row uses it as long as NEWPROJ-011 offers only projects.
  - Parts for Blazor that are not a program of their own (`blazorwebworker`, `blazorwasm-servicedefaults`) have the picture "class-library"
    and the author's description: they are rare.
- **NEWPROJ-013** (stage 1) — **No mark for "new" kinds.** The product marks every kind not used yet with a "New" badge at the right; it goes away
  once the kind was used (observed). Rustide leaves the badge out: it stands at nearly every row and says nothing (decision).
- **NEWPROJ-014** (stage 1) — **Search.** Typing filters the list while the user types, and marks each found part of the text in names,
  descriptions and labels (observed). All words must be found, at any place, in any case (inferred: "class lib" finds rows
  with "Class Library"). The first row found is selected. A cross in the box clears it. Alt+S goes to the box (observed).
- **NEWPROJ-015** (stage 1) — **Filters** (observed): "All languages", "All platforms" and "All project types", each a drop-down list whose first row is
  that text and whose other rows are the values that occur, by name. Filters and search apply together. "Clear all" empties
  the search and sets all three back; afterwards the search box has the focus and the first row is selected.
- **NEWPROJ-016** (stage 1) — **Nothing found**: the list is empty but for one short sentence that says so, with a thin line below it (observed).
  "Next" is disabled then (decision; in the product it still looked enabled). The product adds a link for installing more parts of
  itself, here and at the end of every list; Rustide has none.
- **NEWPROJ-017** (stage 1) — **Choosing.** A click or the arrow keys select a row; Down also moves from "Next" into the list, onto the selected row. A
  double click goes on to the next page (observed). Enter does the same (inferred). The selected row has a lighter fill, and
  a dotted outline as well while the list has the focus; the row under the pointer has the same fill as a selected one with
  the focus (observed).
- **NEWPROJ-018** (stage 2) — **Kinds used last.** The list at the left holds the kinds that projects were created with, one row for each. Choosing one
  there is the same as in the main list. (Its content was not looked at, since it is the operator's. Order, number and menu:
  open question 1; until that is answered NEWPROJ-112 holds.) While the box is typed in, earlier searches that begin the same are offered in a list below it (observed).
- **NEWPROJ-112** (stage 2) — **Kinds used last in detail** (decision, 2026-12-26). A kind counts as used once a person has created a project of it, in a new solution or in the
  open one, with the dialog or without. The list has at most ten, the one used last on top, each once with its name and its language. A kind that the .NET SDK does not offer
  now is left out, and is there again when it is offered again. Choosing one selects it in the main list; when the search or the filters hide it there, they are set back
  first, as "Clear all" does. A double click goes on to the second page as well. While there is nothing to list, a sentence says what will stand there. A row
  can neither be pinned nor removed.
- **NEWPROJ-019** (stage 1) — **What the page remembers**: the three filters, for the next time the dialog is opened, in the same session and later;
  not the search text (observed; it was not tried whether canceling keeps a changed filter: it does, decision).
- **NEWPROJ-103** (stage 1) — **While the SDK is asked** (decision, 2026-12-26). Asking for the kinds takes seconds the first time. Until the answer is there, a sentence
  in the place of the list says so. The kinds that the same folder had the last time in this session are shown at once instead, also when other folders were asked in between, and can be used, while a short line beside
  the buttons says that the SDK is being asked; when its answer comes, the selected kind stays selected if it is still there. The dialog's listing is one of
  its own: `new-project.list-kinds` neither ends it nor reads it, and closing the dialog ends it.
- **NEWPROJ-104** (stage 1) — **The first place** (decision, 2026-12-26). Until a location is remembered (NEWPROJ-030) it is the folder for sources in the user's folder, `source/repos`,
  which need not exist; without a user's folder the box is empty.
- **NEWPROJ-105** (stage 1) — **Keys of the first page** (decision, 2026-12-26). The search box has the focus when the dialog opens, so that one can type at once; Up, Down, Page Up and
  Page Down move the selection of the list from there. Tab goes from the search box to "Clear all", the filters, the list, the kinds used last while there are any, and "Next". Space or Down opens the list of a
  filter. Enter goes on from everywhere but "Clear all", which it presses.

### Second page: name and place

- **NEWPROJ-020** (stage 1) — **Parts** (observed). The heading is "Configure your new project"; below it the name of the kind in larger text with its labels.
  Then, one below the other, each with its label above: "Project name"; "Location" with a drop-down arrow and a button "..."
  (tooltip "Browse") for choosing a folder; "Solution"; "Solution name"; the check box "Place solution and project in the same
  directory"; and a line that says in which folder the project will be created.
- **NEWPROJ-021** (stage 1) — **The project name** has the focus and is selected, so typing replaces it. It is at first the short name of the kind with
  the lowest number whose folder does not exist yet: `ConsoleApp1`, `ClassLibrary1` (observed for 1; the counting is inferred). The short
  name is the one that the kind itself suggests, without a number at its end; a kind that suggests none gets `Project1` (decision).
- **NEWPROJ-022** (stage 1) — **The solution name follows the project name** with every key, until the user types into it. From then on it stays as
  typed when the project name changes. Checking and unchecking the box for the same directory makes it follow again (observed).
- **NEWPROJ-023** (stage 1) — **The folders** (observed):

  | Case | Project folder | Solution file |
  |---|---|---|
  | new solution | `<location>\<solution name>\<project name>\` | `<location>\<solution name>\` |
  | new solution, same directory | `<location>\<project name>\` | the same folder |
  | added to the open solution | `<location>\<project name>\` | stays where it is |

  The line below shows this folder and follows every key. While a name or the location is wrong the line is not shown.
- **NEWPROJ-024** (stage 1) — **"Solution"** is a list with "Create new solution" and "Add to solution"; it is there only when the dialog was opened for a new
  solution while one is open. With "Add to solution" the location becomes the folder of the open solution, the solution name shows
  that solution's name and is disabled, and the check box is not shown; choosing "Create new solution" again brings them back
  (observed). Without an open solution the list is left out (inferred).
- **NEWPROJ-025** (stage 1) — **Adding to the open solution** shows only the project name, the location, which is the folder of the solution, and the
  line with the folder (observed).
- **NEWPROJ-026** (stage 1) — **With the box for the same directory checked**, the solution name is disabled and shows the project name (observed).
- **NEWPROJ-027** (stage 1) — **What is checked, with every key** (observed). A wrong box gets a red border and below it, moving the rest down, a
  round red mark with a short sentence in red; "Next" is disabled, and Enter does nothing. An error in a project name that the
  solution name follows shows at both.

  | Box | Wrong |
  |---|---|
  | project name, solution name | empty (a gray hint stands in the box); a character that a file name cannot have, such as `?` or `/`; a name the system keeps, such as `CON` |
  | location | empty; not a full path; on a drive that does not exist |

  Spaces, a leading digit, `#` and `&` are allowed, and so is a location that does not exist yet: it is made.
- **NEWPROJ-028** (stage 1) — **Stricter than the product** (decision). The product also accepts a name that ends with a period, and a location with
  `?` in it. Both cannot be created, so Rustide marks them as wrong. Rustide's sentence says which rule is broken.
- **NEWPROJ-029** (stage 1) — **The folder is there already.** When the folder of the project exists and is not empty, a yellow triangle with a short
  sentence stands below the line with the folder; an empty one is not mentioned. In the product "Next" stays enabled, and
  only "Create" on the last page fails, with a message box, after which the dialog is still open (observed). In Rustide
  the same sentence stands there and "Next" is disabled, so nobody fills in a page in vain (decision).
- **NEWPROJ-030** (stage 1) — **What the page remembers** once a project was created: the location and the box for the same directory, for the next new
  solution (observed). A location that was typed for a project added to a solution does not count (observed). The drop-down
  list of the location holds the locations used before (inferred; not opened, since it is the operator's).
- **NEWPROJ-113** (stage 1) — **Where it is kept** (decision, 2026-12-26). The last ten locations, the box for the same directory and the kinds used last (NEWPROJ-112) are kept in a file of their
  own, `new-project.json`, in the folder of the settings, so that they are there after Rustide was started again. That folder is closed to AI agents, and what is in the file is no setting:
  it is on no page of the options and in no state but the dialog's, where only a person reads it (NEWPROJ-102). A location counts as the same in every spelling that the file system takes for the same, so that it stands in the list once. Several instances of Rustide can use the file at once, and none loses what another
  wrote. A file that makes no sense is kept under another name and a new one is begun; one of a newer Rustide stays as it is. Rustide waits up to two seconds for
  the file when it exits. When the dialog was opened before the file was read, the remembered location and the box for the same directory are taken over as soon as they are there, each unless the user has changed it
  already. A creation that could not be written is kept, and written together with the next one.
- **NEWPROJ-106** (stage 1) — **When the disk is asked** (decision, 2026-12-26). What only the disk knows (NEWPROJ-021, NEWPROJ-029, and whether the drive or the share of the
  location is there) is looked at in the background after every change, with the checks that creating makes itself (NEWPROJ-094). One look goes on at a time, and an answer to what is no
  longer in the boxes is dropped. Until the answer to what is in them is there, "Next" is disabled. A missing drive or share is said at the location, everything else below the line with the folder: also a
  solution file that is there already, a file in the place of a folder, and an open solution file that cannot be written. The number of a suggested name leaves out the names that projects of the open solution have, too, when
  the project goes there. As long as the name is a suggestion, its number is sought again whenever the location, the choice between a new solution and the open one, or the open solution changes; a name that the user has typed is never changed. A project name that the open solution has already is wrong like any other (Edge cases).
- **NEWPROJ-107** (stage 1) — **Keys of the second page** (decision, 2026-12-26). Tab goes through the boxes from top to bottom, "...", the check box, "Back" and the button that goes on; what is disabled or not shown is left out. Space or Down opens the list
  of "Solution", and Down in the box of the location opens the list of the locations used before; without any the box has no arrow. Space presses the check box, "..." and the buttons. Enter goes on, unless "..." or
  "Back" has the focus, which it presses. Going back puts the focus into the list of the kinds, on the selected one. When the window has no room for all boxes, the page scrolls to the one that Tab goes to.
- **NEWPROJ-108** (stage 1) — **While a page is open** (decision, 2026-12-26). When the kind that was chosen is no longer among the kinds that the SDK tells (NEWPROJ-103), the dialog goes back to the first page. When the open
  solution closes or another one takes its place while "Add to solution" is chosen, the choice goes back to "Create new solution"; a dialog that was opened for the open solution closes.

### Third page: options of the kind

- **NEWPROJ-035** (stage 1) — **Parts** (observed). The heading is "Additional information", then the kind and its labels as on the second page, then the options,
  one below the other. The first is "Framework", a drop-down list. A round blue "i" beside an option has a tooltip that says
  what it does; a name that is too long for the window is cut, so that the "i" stays inside. A kind without any option skips the page, and the second page has "Create" (inferred).
- **NEWPROJ-036** (stage 1) — **Frameworks**: the versions that the kind offers in all its editions (NEWPROJ-058), oldest first, .NET Standard in front.
  An SDK brings the edition of its own version only, so an older .NET is there when an SDK of that version is installed too. A
  console program offered the two .NET versions, a library also two versions of .NET Standard
  in front of them (observed). The product puts a remark behind a version that is no longer supported; Rustide leaves it out, because
  the kinds do not say it, and the build warns of such a version by itself (decision, 2026-12-26). At first the framework chosen last is selected, else the newest (the first is inferred, the second
  observed: the newest one was selected).
- **NEWPROJ-037** (stage 1) — **Other options** are those that the kind itself declares to `dotnet new`: a choice is a list, a yes or no is a check box
  (decision). For a console program the product showed (observed): container support with the container's system and way of
  building, both disabled while it is off; "Do not use top-level statements"; and "Enable native AOT publish". Rustide leaves the
  options for containers out (decision). The value chosen last for an option is used the next time (inferred).
  Further (decisions, 2026-12-26): an option has the name that the kind gives it for display, else its name for `dotnet new`. One that depends on
  another is disabled while it has no effect. An option for a text or a number is not shown, because these are ports, addresses and
  the like with a value that works; only when the kind demands one, it is there as a box that has to be filled in. The option not to
  restore the packages is never shown.
- **NEWPROJ-038** (stage 1) — **Back** keeps everything that was typed and chosen, on every page, also the search (observed for the search, the names and
  the location). Choosing another kind keeps the names only when the user has typed them (decision).
- **NEWPROJ-109** (stage 1) — **Options in detail** (decision, 2026-12-26). The options are those of the edition that the chosen framework decides (NEWPROJ-058); what was chosen for an option stays when another
  framework offers it too. An option is one for containers when its name or its name for display contains "container" or "docker"; it is there only when the kind demands it, and counts with the value that it has by itself. Only what
  differs from the value that an option has by itself is told to the SDK, and what the kind demands; an option without an effect is not told. While a demanded value is missing, "Create" is disabled and a sentence below the box says so.
  Once a project was created by a person, its framework is the first choice for every kind that offers it, and its options for the same kind and language, as long as Rustide runs.
- **NEWPROJ-110** (stage 1) — **Keys of the third page** (decision, 2026-12-26). The first option has the focus. Tab goes through the options from top to bottom, "Back" and "Create"; what is disabled is left out. Space or Down opens a list, Space presses a check box
  and the buttons. Enter creates, unless "Back" has the focus, which it presses. Going back puts the focus into the box of the project name. When the window has no room for all options, the page scrolls to the one that Tab goes to.

### Creating

- **NEWPROJ-040** (stage 1) — **"Create"** is disabled while the work goes on; then the dialog closes (observed). The main window is not blocked by it (rule 24): the
  status bar says what is done (decision).
- **NEWPROJ-041** (stage 1) — **Unsaved changes come first.** When a new solution replaces an open one that has unsaved changes, the question that is
  asked when a solution is closed (RECENTSLN-012) comes over the dialog, with "Save", "Don't Save" and "Cancel" (observed). Cancel goes back to the dialog, and
  nothing is created (inferred).
- **NEWPROJ-042** (stage 1) — **On the disk afterwards** (observed): the project file and the files of its kind (`Program.cs` for a console program, `Class1.cs`
  for a library), and for a new solution the solution file, with Debug and Release for Any CPU and the project in both. The packages
  are restored at once. Rustide has the SDK create the files, so their content is the SDK's (decision). The namespace is the
  project name (observed), with what an identifier cannot hold replaced as the SDK does it.
- **NEWPROJ-043** (stage 1) — **In the window afterwards** (observed): a new solution replaces the open one, whose documents close. The project is expanded in
  the tree and selected, and its main code file is open with the caret at its start. The first project of a new solution is
  the startup project; adding another does not change that,
  opens its code file as well and leaves the open documents open.
- **NEWPROJ-044** (stage 1) — **The solution file of an open solution** is written at once, as FILEOP-162 says for every change of it (decision, 2026-12-26;
  the product writes it only with Save All: right after adding, the project was on the disk and not yet in the solution file,
  observed). Everything else in it stays byte for byte (FILEOP-090), and in the older format the project gets an entry for each
  configuration and platform of the solution. If the file has unsaved edits or cannot be written, FILEOP-094 and FILEOP-095 hold,
  before anything is created.
- **NEWPROJ-045** (stage 1) — **When it fails** — the SDK says no, a folder cannot be written — a message in our own words with what the SDK said comes over
  the dialog, which stays as it was, so the user can change something and try again (observed for a folder that exists). What was
  created so far is taken away again, but never a file that was there before (decision). That holds too when the program that creates
  the files ends in the middle: Rustide knows before the first file is written which ones it will be. A folder is removed only
  when this creation made it and nothing else is in it (decision, 2026-12-26).
- **NEWPROJ-111** (stage 1) — **The dialog while a project is created** (decision, 2026-12-26). Everything in it is disabled but its cross, and a line beside the buttons says what goes on. Esc and the cross cancel the creation (NEWPROJ-096) and close the
  dialog; when it is too late to cancel, the project is created all the same. When the creation was cancelled in the question about unsaved changes, the dialog is as before, without a message. When it failed, also at once, a window over the dialog has the message
  and the button "OK", which Enter, Space and Esc press too. Then the disk is asked again. When the place turns out to be wrong while the third page is shown, or the open solution that the project was to go to is gone, the dialog goes back to the second
  page, which says why.
- **NEWPROJ-046** (stage 1) — **No SDK**: the first page says that the .NET SDK is needed to create projects and was not found, in the place of the list (decision).

### Add > Existing Project

- **NEWPROJ-050** (stage 1) — File > Add > Existing Project... and the same row in the menus of NEWPROJ-002 open the system's picker with the title "Add Existing
  Project" and a filter for project files (observed). The chosen project is loaded, selected and expanded; no document opens and the
  startup project stays. Its folder is not copied: it may lie outside the solution's folder, and the solution file then has a
  relative path to it (observed). The solution file is written as NEWPROJ-044 says.
- **NEWPROJ-051** (stage 1) — A project that is in the solution already is refused with a message that names it; the picker stays open for another choice
  (observed).
- **NEWPROJ-063** (stage 1) — **The picker** (decision, 2026-12-26) has "Add" on its button. The program's toolkit gives a picker neither a title nor a
  filter, so every file can be chosen there, and Rustide says no afterwards. Projects are files with the endings `.csproj`, `.vbproj`, `.fsproj`,
  `.vcxproj`, `.esproj`, `.sqlproj` and `.shproj`, in any letter case. The solution gets the first four as projects that a build of the solution
  builds; the others are only in it, as the .NET SDK adds them (tried with 11.0.101).
- **NEWPROJ-064** (stage 1) — **What is refused** (decision, 2026-12-26): a file that is none of those, one that is not there, a project that is in the
  solution already, however its path is written, and one with the name of another project of the solution. The status bar says which and why, and for a
  person the picker opens again. Nothing was written then, and nobody was asked anything.
- **NEWPROJ-065** (stage 1) — **Where it goes** (decision, 2026-12-26). File > Add and the menu of the solution add to the solution itself, the menu of a solution
  folder to that folder. A solution folder that is gone by then is a reason to refuse.
- **NEWPROJ-066** (stage 1) — **When it can be done** (decision, 2026-12-26): while a solution is open, and neither a build runs, nor a program is being debugged,
  nor another project is being added. Otherwise the rows are disabled. No build starts while a project is being added. If the solution is closed meanwhile,
  nothing more is written.
- **NEWPROJ-067** (stage 1) — **Afterwards** (decision, 2026-12-26). The tree shows the project as loading at once, and as one that could not be loaded when that
  fails: it is in the solution all the same. Its configurations are in the Configuration Manager; what else is unsaved there stays so. The status
  bar says that the project was added, and goes on saying it while its packages are restored (NEWPROJ-062), which the moving bar beside it shows (RESTORE-010).

### Agents

- **NEWPROJ-055** (stage 1) — **Commands** (AGENTS.md rules 22, 61 and 63; decision): `file.new-project` and `file.add-new-project` open the dialog without parameters, and
  create without it when they are given the kind, the name, the location and the options. They check the same rules and give the reason
  when one is broken. `file.add-existing-project` takes a path. The kinds with their options are a state that can be read.
- **NEWPROJ-068** (stage 1) — **Adding an existing project by command** (decision, 2026-12-26). `file.add-existing-project` takes `path`, which counts from the
  solution's folder when it is not absolute, and `folder`, the names of the solution folders from the top with `/` between them. Without
  `path` the picker opens, which only a person can answer, so an agent gets an error. The command returns the number of the
  addition. The state `new-project.additions` has the last ones with their numbers: the project, whether it is running, succeeded, was cancelled or
  failed, and what the status bar says about it. An agent needs Open Solutions, because loading a project runs what is in its file (ADR 0006), and both
  the project and the solution file have to be in its folders: by their names, and by where the names lead on the disk (NEWPROJ-056).
- **NEWPROJ-056** (stage 1) — **Limits for agents** (rule 63; decision). A new solution closes the open one and so needs Open Solutions, as opening one does
  (RECENTSLN-007). A project is added only inside the folder of the solution or a folder that was passed on the command line. A kind of
  project that would run a program of its own after it was created is created without running it, for people and agents alike, and the
  result says so.
- **NEWPROJ-069** (stage 1) — **What an agent adds counts as written by it** (decision, 2026-12-26), as a reference does (REFS-053): the solution file counts
  from the moment the writing begins (MCPOPTIONS-061), whoever began the addition, once an agent has answered its question with Save and Continue. Open Solutions,
  and MCP itself, are looked at again right before the file is written (MCPOPTIONS-041). When one was switched off by then, nothing is written and the addition has
  failed with the text of MCPOPTIONS-043. Is it switched off only after that, the project is in the solution and in the tree, but it is shown as loading and is
  read only when a person goes on (MCPOPTIONS-065). Until it was read, every file that an agent writes counts for it.
- **NEWPROJ-071** (stage 1) — **Names, spellings and links for an agent** (decision, 2026-12-26). A path counts where it leads, whatever its `..` are and, where the
  system makes no difference, its letter case: one that begins in the agent's folders and ends outside is outside, and one that comes back into them is inside. For
  a path whose name lies outside, the command is refused with the sentence of MCPOPTIONS-059 and nothing else, whether a project, another file, a folder or nothing
  is there, whether the solution has it already, and whatever `folder` says (MCPOPTIONS-062). Where only a link leads out, the addition fails with the same
  sentence, for each of these cases too. The solution file is looked at in the same way: when it is itself a link that leads out, an agent adds nothing. Where the
  names lead is looked at again after a question was answered, and right before the solution file is written.
- **NEWPROJ-072** (stage 1) — **Whose addition it is** (decision, 2026-12-26). The question of FILEOP-094 does not say which project is to be added, so its answer
  approves none. It says when an AI agent has begun the addition (QUESTION-065). What an agent has begun therefore stays the agent's when a person answers: its
  folders and permissions count, and the solution file counts as written by it, because the agent has decided what is added (MCPOPTIONS-061). What a person has begun becomes the agent's when an agent answers "Save and
  Continue". That answer needs Open Solutions, because the project is loaded after it (QUESTION-062); refused, it saves nothing and leaves the question open.
  Cancel needs nothing. When Open Solutions or MCP is off by the time a person answers for an agent's addition, not even the unsaved edits are saved.
- **NEWPROJ-073** (stage 1) — **What a person adds and an agent reads** (decision, 2026-12-26), as REFS-056 has it for references. When the project of an addition lies
  outside the agent's folders, whoever began it and however it ended, `new-project.additions` has "a project outside the folders AI agents may use" in the place of
  the project. Its message and the status bar say "The project could not be added." when it failed, and "A project outside the folders AI agents may use was added
  to the solution." when it was added. While it goes on they say "A project outside the folders AI agents may use is being added to the solution...", and "The
  project was not added." when it was cancelled. The number and the result can be read. The folders are those that the agent has when it reads, so what was added to a
  solution that is closed by then is outside. No permission opens it, and a person reads all of it. The tree is no exception to this but another matter: it shows
  what is in the solution file, which an agent may read, so a project that was added is in it for agents too, and nothing of one that was refused.
- **NEWPROJ-074** (stage 1) — **What is evaluated, and what ends the waiting** (decision, 2026-12-26). While an added project waits for a person (NEWPROJ-069), the
  status bar says the sentence of MCPOPTIONS-065; the addition has succeeded all the same. What an agent adds with Open Solutions is read at once, but does not
  decide for the person: once the permission is off, everything that evaluates is refused or waits again. A person who adds a project has the solution loaded, which
  ends the waiting as with references (REFS-053), also for what an agent has added or written before.
- **NEWPROJ-075** (stage 1) — **When the solution goes meanwhile** (decision, 2026-12-26). NEWPROJ-066 holds for every way in which it goes: closed, another one opened, or
  the same one opened again. The solution file is as it was or has the whole addition; the addition has ended; the solution that is open then takes nothing of it
  in, nothing is read because of it, and projects can be added to it and builds started.
- **NEWPROJ-060** (stage 1) — **What a kind may do after its files are there** (decision, 2026-12-26). Of the steps that a kind can ask for, Rustide does three in its
  own way: restoring the packages, adding all its projects to the solution, and opening a file. Any other step is not done. When
  one was left out, the status bar says so, and the result for an agent holds the text with which the kind describes it. So nothing outside the project's
  folder is changed, such as a `global.json` further up.
- **NEWPROJ-061** (stage 1) — **Only in its folder** (decision, 2026-12-26). A kind that would write a file outside the folder of NEWPROJ-023, or over a file that exists,
  is refused before anything is written, for people and agents alike. So is a kind that has a folder where the new solution file goes. For agents the place that the location leads to on the disk
  counts, as for a solution (RECENTSLN-012).
- **NEWPROJ-062** (stage 1) — **Restoring the packages** (decision, 2026-12-26). A new solution is restored as after opening it (RESTORE-041). After adding a project to the open
  solution the packages are restored with the one call of RESTORE-045: for a person at once, for an agent only when it has Run Programs (BUILDBASE-054), and
  not when the solution has gone meanwhile (NEWPROJ-075). When nothing may be restored, the project is there without them and the addition has succeeded all the
  same. `new-project.additions` then says why as `restoreRefusal`. After an addition of a person the status bar says it too, and that the next build can fail without them; after one of an agent it does not.
  For a project outside the agent's folders (NEWPROJ-073) the agent reads "The packages were not restored." in the place of the reason.
  All of this holds for a project that is created in the open solution as well: the call comes after the solution has taken the projects in, `new-project.creations`
  has `restoreRefusal`, and the place that counts for the agent is the one of NEWPROJ-099. Of a creation that a
  person began, also one inside its folders, an agent reads "The packages were not restored." in the place of the reason, which can name any open document. For a new solution there is no second call besides the one after opening, and
  `restoreRefusal` is left out. No message says any more that the next build restores the packages.
- **NEWPROJ-101** (stage 1) — **A new solution that cannot be loaded** (decision, 2026-12-26). The creation has succeeded, because everything is on the disk; its message says so and
  then why the solution was not loaded, so that the reason is not covered by the success. An agent reads the reason only as NEWPROJ-099 lets it.

- **NEWPROJ-102** (stage 1) — **The dialog for agents** (decision, 2026-12-26; AGENTS.md rules 22, 61 and 63). Everything in the dialog is done by commands that begin with
  `new-project.`, and all of them are for people only: what an agent types into it would tell it what is on the disk outside its folders, and the list can hold kinds that the user installed. An
  agent has `new-project.list-kinds`, `file.new-project` and `file.add-new-project`, which do everything the dialog can. The first page has
  `search` (`text`), `set-filter` (`filter`: `language`, `platform` or `projectType`; `value`, left out for all), `clear-filters`, `select-kind` (`kind`, `language`, and `group` for one of several that share both, NEWPROJ-117), `select-used-kind` (the same, for the kinds used last) and `next`,
  which goes on to the second page. That one has `set-project-name`, `set-location` and `set-solution-name` (each with `text`), `choose-location` (the dialog of the system for a folder), `set-solution` (`solution`: `new` or
  `open`), `set-same-directory` (`value`: `true` or `false`), `back`, `choose-options` ("Next", on to the third page) and `create` ("Create", for a kind without any option). The third page has `set-framework` (`framework`), `set-option` (`name`, `value`), `back` and `create`. `close-message` closes the message about a failure (NEWPROJ-111). A command of a page that is not shown fails. `close-dialog` works on every page. The state `new-project.dialog` is `null` while the dialog is closed. It is a long state (LONGSTATE-001) whose list is `kinds`, those that
  the list shows, with `kindCount` and `firstKind`; the others are `page` (`kind`, `place` or `options`), `heading`, `purpose` (`new` or `add`), `solutionFolder`, `isListing`, `listMessage` (what stands in the place of the
  list), `search`, `filters`, `filterValues`, `usedKinds` (the kinds used last, each `kind` and `language`), `selectedKind` (these two and `kinds` have `group` as well for a kind that shares its short name and language with another one), `canGoOn`, `isCreating` and `failure` (the message about a failure, or `null`). `place` is there on the second page and `null` on the others. It has
  `projectName`, `location`, `locations` (those used before, the last one first), `solution` (`new` or `open`), `canChooseSolution`, `solutionName`, `canChangeSolutionName`, `isSameDirectory` (these three are `null` where they are not shown), `folder` (what the line
  says, or `null` while something is wrong), `isLooking` (whether the disk is being asked), and the sentences `projectNameProblem`, `locationProblem`, `solutionNameProblem` and `folderProblem`, each `null` while nothing is wrong. `options` is there on the third page and `null` on the others. It has `framework`, `frameworks` (each `value` and `name`) and `options`, a list with
  `name`, `displayName`, `description`, `type` (`choice`, `yesNo`, `text` or `number`), `choices` (each `value` and `displayName`), `value`, `canChange` (whether it has an effect) and `problem`. An agent reads `page`,
  `heading`, `purpose`, `isListing` and `isCreating`, and `canGoOn` only on the first page, since on the others it would say something about the disk; the rest is empty or `null` for it.

### Without the dialog

The dialog and agents use the same commands and states. Everything here is a decision of this project (2026-12-26).

- **NEWPROJ-089** (stage 1) — **The two commands that create.** `file.new-project` creates a project with a new solution, `file.add-new-project` one in the open solution.
  Each returns the number of the creation at once and goes on in the background (NEWPROJ-093). All parameters are text:

  | Parameter | For | Meaning |
  |---|---|---|
  | `kind` | both | a short name of the kind, such as `console`; letter case makes no difference |
  | `language` | both | such as `C#`, in any letter case; left out: C# when the kind has it, else the language of its first row |
  | `framework` | both | such as `net11.0`; left out: the newest edition with its own default |
  | `name` | both | the project name (NEWPROJ-027, NEWPROJ-028) |
  | `location` | both | the folder of NEWPROJ-023. For a new solution it is a full path and must be given. For the open solution one that is not absolute counts from the solution's folder, and that folder is meant when it is left out |
  | `options` | both | one `name=value` in each line; what follows the first `=` is the value. Empty lines count for nothing |
  | `solutionName` | `file.new-project` | left out or with `sameDirectory`: the project name (NEWPROJ-022, NEWPROJ-026) |
  | `sameDirectory` | `file.new-project` | `true` or `false`; left out: `false` |
  | `folder` | `file.add-new-project` | the solution folder, as in NEWPROJ-068 |

  Without any parameter they open the dialog, for a person only; an agent gets an error that names `kind`. With some of them, `kind` and `name` must be there. The command
  never fills in what a person chose last: the dialog does that and hands it over. What an agent creates is not remembered for the dialog (NEWPROJ-030).
- **NEWPROJ-090** (stage 1) — **What is refused at once**, before a host is started and before anybody is asked, with the sentence of the rule that is broken and without a
  number: a missing parameter; a wrong name or location (NEWPROJ-027, NEWPROJ-028); a line in `options` without `=` or with an empty name, and an option named twice; a
  `sameDirectory` that is neither value; a solution folder that is not there; a project of that name in the open solution; no open solution for
  `file.add-new-project`; and any time at which NEWPROJ-066 lets no project be added, for both commands. A creation that goes on counts as one that is being added there, so there is one at a time, and no
  build and no debugging starts meanwhile. What only the disk knows (NEWPROJ-029, links, a solution file that is there) is looked at in the background, and the
  creation fails then.
- **NEWPROJ-091** (stage 1) — **Listing the kinds.** `new-project.list-kinds` starts a listing and returns its number. `folder` is the folder that chooses the SDK
  (NEWPROJ-057), a full path or one that counts from the solution's folder; left out it is the folder of the open solution, and without one the command fails. With `kind`, and
  `language` if wanted, only that kind is listed, with its options. A new listing cancels the one before of the same reader (NEWPROJ-097).
- **NEWPROJ-092** (stage 1) — **`new-project.kinds`** is a long state (LONGSTATE-001) whose list is `kinds`, with `kindCount` and `firstKind`. Its other fields are `number`, `folder`, `result`
  (`none` before the first listing, `running`, `succeeded`, `cancelled` or `failed`), `message`, `sdkVersion` (text or `null`) and `leftOutKindCount`. A kind has `kind` (its main short name),
  `shortNames`, `language`, `name`, `description`, `labels`, `suggestedName` and `frameworks`, those of NEWPROJ-036 as `value` and `name`. A kind that was asked for by name
  has `editions` too, as in NEWPROJ-082. The `group` is not told: it is the host's.
- **NEWPROJ-093** (stage 1) — **`new-project.creations`** is a long state whose list is `creations`, the last 20, oldest first, with `creationCount` and `firstCreation`. A creation has `number`, `kind`, `language`,
  `name`, `projectFolder`, `solution` (the path of the solution file, or `null` until it is known), `result` (`running`, `succeeded`, `cancelled` or `failed`), `message`
  (what the status bar says), `leftOutSteps` (NEWPROJ-060, objects of `description` and `instructions`), and `keptFiles`, the first 100 files that were not taken away after a
  failure (NEWPROJ-095), with their number in `keptFileCount`.
- **NEWPROJ-094** (stage 1) — **The order.** (1) What NEWPROJ-090 checks. (2) What is on the disk: the project's folder must not be there or be empty, nobody's file may
  stand where a folder has to go, and the solution's folder must hold no `.slnx` or `.sln` with the solution's name; the file of the open solution must be one that can be written. (3) A host lists the kinds for the project's folder, which gives the kind that
  `kind` and `language` mean; when there is none, the creation fails and names what is missing. (4) What is unsaved is asked about: for a new solution as RECENTSLN-009 says,
  for the open one as FILEOP-094 says. Cancel ends the creation as cancelled. (5) A second host creates the project. (6) The projects are written into the solution file. (7) The new
  solution is opened, or the open one takes the projects in (NEWPROJ-043). Until (7) the open solution and its documents stay as they are, also after "Don't Save", so
  a creation that fails costs nobody anything. What was changed after the answer is asked about again before (7); Cancel leaves the new solution on the disk and unopened, and the message says so.
  So it is when the new solution file cannot be read any more at (7), because another program has damaged it: that is noticed before anything is asked or closes (RECENTSLN-010).
  The status bar says how the creation ended once more when the projects of the new solution were read, because opening a solution says things of its own.
  The paths in the request are absolute, without `.`, `..` or a prefix such as `\\?\`. The host checks the framework and the options; its reason becomes a sentence of ours.
- **NEWPROJ-095** (stage 1) — **What is taken away** after a creation that did not get as far as a written solution file. Only what the first right plan names, and of that never
  - what was there before: right before the request is sent Rustide notes what is in the project's folder and the solution's folder, and which of the folders above
    exist. A plan that names something of it breaks the creation off;
  - a file that was changed after the host had ended or had said `created`: its length, its time of change and its content count. Until then what stands at a planned place is the
    creation's;
  - a file that a document with unsaved changes shows;
  - anything that is not a plain file, or that lies behind a link: links are not followed. When a folder on the way to the project's folder leads elsewhere than
    before, nothing at all is taken away;
  - a folder that was there before or in which something else is.

  It begins only when the host has ended, so that nothing is written behind it: a host that does not end by itself in two seconds after its response, after its input was
  closed or after a cancellation is ended by force. What stays is in `keptFiles`, and the message says how many files stayed. Once the solution
  file has the projects, nothing is taken away any more: the creation has succeeded, and the message says what was not done after it.
  When the host cannot be ended, nothing is taken away either, and every planned file that is there is in `keptFiles`.

  **When Rustide exits** (decision, 2026-12-26) while a project is created, the creation is cancelled as NEWPROJ-096 says, and Rustide waits until the host has ended and what it left is
  taken away, ten seconds at most as for files that are being written (EXITING-010, EXITING-011). Once the writing of the solution file has begun, nothing is cancelled, and Rustide waits for
  the end of the creation in the same way.
- **NEWPROJ-096** (stage 1) — **Cancelling.** `new-project.cancel` cancels the creation that goes on, and with `listing` as `true` the own listing instead; without one it fails. A question of the creation
  closes. The host gets NEWPROJ-086 and two seconds. Then NEWPROJ-095 holds, and the result is `cancelled`, also when the host says `created` after all. A host that says `cancelled` although nobody cancelled has broken off, and the creation has failed. Once the writing of the solution
  file has begun it is too late, and the command says so. When the open solution is closed or replaced meanwhile, `file.add-new-project` is
  cancelled in the same way (NEWPROJ-075).
- **NEWPROJ-097** (stage 1) — **Kinds for agents.** Listing needs no permission: no code of a kind and no program runs for it, and `folder` has to be in the agent's folders, by name and
  on the disk (NEWPROJ-071). The kinds that the user has installed are the user's own files, whose place no agent was given. So agents neither get
  them listed nor can they create with them: for an agent `userSettingsFolder` is `null` in both requests, and such a kind is one that does not exist. No
  permission opens them, because none is about this. Agents have a listing of their own: an agent reads the last one that an agent has begun and nothing of
  a person's, and people read the last one of a person. A `folder` outside of the reading agent's folders is told as "a folder outside the folders AI agents may use".
- **NEWPROJ-098** (stage 1) — **Creating for agents.** Both commands need Open Solutions: one closes a solution, and both have projects read. `new-project.cancel` needs nothing, as
  cancelling a build does not, since everything is then as it was. `location` is checked as NEWPROJ-071 says, with the same sentence whatever is there: by name when the
  command runs; by where it leads before the hosts are started, right before the request to create, before the solution file is written and before anything is opened. When the place no longer is in the
  agent's folders, nothing more is written and nothing is taken away there. Open Solutions and MCP are looked at at the same moments and whenever they
  change (MCPOPTIONS-041): before the solution file is written the creation stops, is cleaned up as NEWPROJ-095 says and has failed with the text of MCPOPTIONS-043; after that the project stays, a new
  solution is not opened, and a project in the open one waits (NEWPROJ-069). What an agent has begun stays the agent's when a person answers, and a person's becomes the
  agent's with an answer that goes on (NEWPROJ-072). The files of the project and the solution file count as written by the agent then (MCPOPTIONS-061).
- **NEWPROJ-099** (stage 1) — **What an agent reads of a creation.** When the project's folder lies outside of its folders, whoever began it, `kind`, `language`, `projectFolder` and `solution` are `null`,
  `leftOutSteps` and `keptFiles` are empty, `keptFileCount` is 0, and `name` is "a project outside the folders AI agents may use". The message and the status bar say "A project outside the folders AI agents
  may use is being created...", "A project outside the folders AI agents may use was created.", "The project could not be created." or "The project was not
  created.". Of a person's creation inside its folders an agent gets `kind` as `null` and no `leftOutSteps`, because the kind can be one of the user's (NEWPROJ-097).
  The folder of the new solution and the file of the open one count here as the project's folder does. When something could not be done after a person's
  creation had succeeded, an agent reads only that, because the reason can name any document that is open.
- **NEWPROJ-100** (stage 1) — **What the host says and an agent reads.** The `message` of `failed` can name any place of the computer. A person reads it after a sentence of ours; an agent reads in its
  place "The .NET SDK could not do this. Only the user can read what it said, because it can name places outside the folders AI agents may use.". A
  `globalJsonPath` and the `path` of a refusal are told to an agent only when they are in its folders; the version of the SDK, and the one asked for, always are. This holds
  for the states and for the status bar.

## The language host protocol

Listing the kinds of projects and creating a project is version 21 of the language host protocol (AGENTS.md rule 26). All of it is a decision of
Rustide's (2026-12-26). A message is one line of JSON, `{"type": ..., "body": ...}`, as before; field names are written as on the wire. A
field that may be `null` is always present. The case `sdkBroughtAlong` came with version 26. A message or an object with a field that is not listed here is rejected by both sides, and so is a
value that an enumeration does not list. Paths are absolute. An `outcome`, a `reason` and a `type` of an option are objects whose field `kind` names
the case; the other fields of the case stand beside it.

- **NEWPROJ-080** (stage 1) — **A host of its own for one request.** A host started as `Rustide.Host.dll projects` lists kinds or creates a
  project: after its `hostReadyNotification` it takes exactly one `listProjectKindsRequest` or one `createProjectRequest`, answers it, and
  ends with exit code 0 when its input is closed. It answers a second request, a request of another kind and a line that is no message in no
  way but a line on standard error. If its input is closed before it has answered, it stops first. A host started in another way does not
  answer the two requests.
- **NEWPROJ-081** (stage 1) — **`listProjectKindsRequest`** (to the host) asks which kinds of projects there are:

  | Field | Value | Meaning |
  |---|---|---|
  | `requestId` | number | identifies the request |
  | `folder` | text | the folder that chooses the .NET SDK (NEWPROJ-057); it need not exist, those above it count then |
  | `cacheFolder` | text | a folder of Rustide's, made when it is missing, for what is remembered about the kinds; it may be deleted at any time |
  | `userSettingsFolder` | text or `null` | the folder in which `dotnet new` keeps which kinds the user installed; it is only read, and one that is missing or holds none is no error; `null` leaves the user's kinds out |

  Nothing is written outside `cacheFolder`, and no program and no code of a kind runs.
- **NEWPROJ-082** (stage 1) — **`listProjectKindsResponse`** (from the host) ends it: `requestId` and `outcome`, one of

  | `kind` | Other fields | Meaning |
  |---|---|---|
  | `listed` | `sdkVersion`, text; `kinds`, list of objects; `leftOutKindCount`, number | the kinds of this SDK, and how many had to be left out, because they are past a limit (NEWPROJ-088) or cannot be read |
  | `noSdk` | `requestedVersion` and `globalJsonPath`, each text or `null` | there is no SDK for the folder; the version that a `global.json` asks for, and that file; both `null` when none asks for one |
  | `sdkBroughtAlong` | `globalJsonPath`, text | that `global.json` counts for the folder and names places of SDKs (NEWPROJ-114) |
  | `cancelled` | | the frontend cancelled the request |
  | `failed` | `message`, text | why, in the words of the SDK |

  The host gives no sentence for a missing SDK or one that is brought along, so that the frontend can leave the file out for an agent that may not know of it. Each object of `kinds`:

  | Field | Value | Meaning |
  |---|---|---|
  | `group` | text | with `language` names the kind, in every version of the SDK; the frontend does not take it apart |
  | `language` | text or `null` | such as `C#`; `null` when the kind says none |
  | `shortNames` | list of texts | the names for `dotnet new`, such as `console` (NEWPROJ-070), the main one first; at least one |
  | `name` | text | such as `Console App`, in English |
  | `description` | text or `null` | the author's description, in English |
  | `labels` | list of texts | the types that the kind gives itself, such as `Common` and `Console`, in its order; the language is not among them |
  | `suggestedName` | text or `null` | the project name that the kind suggests, as it says it, such as `ConsoleApp1` (NEWPROJ-021) |
  | `editions` | list of objects | the editions of the kind (NEWPROJ-058), the newest first; at least one |

  Each object of `editions` has `frameworks`, a list of `{"value": ..., "name": ...}` such as `net11.0` and `.NET 11.0` in the kind's order, which is empty when the kind
  lets nobody choose, and `options`, a list of objects in the kind's order:

  | Field | Value | Meaning |
  |---|---|---|
  | `name` | text | names the option in a request |
  | `displayName` | text | what the dialog shows (NEWPROJ-037), without the mark for an access key; never empty |
  | `description` | text or `null` | what the option does |
  | `type` | object | `{"kind": "choice", "choices": [...]}` with the values as objects of `value`, `displayName` and `description` (text or `null`), or `yesNo`, `text` or `number` without other fields |
  | `defaultValue` | text or `null` | its value when the request does not name it; `true` or `false` for `yesNo` |
  | `isRequired` | `true` or `false` | the kind demands a value in the request, also when there is a default |
  | `usableWith` | object or `null` | `null`: always. Otherwise `optionNames`, a list of other options (`Framework` for the framework), and `valueCombinations`, a list of lists with one value for each of them: the option has an effect exactly while their values are one of the combinations. An option that can never have one has empty `valueCombinations` (decision, 2026-12-26); `optionNames` has at least one entry even then |

  The option called `Framework`, when it is a choice, is `frameworks` and not among the options. Left out are the option not to restore and those that the kind hides
  from the user of `dotnet new`. An option that can hold several values at once is offered as one that holds one. When the condition of an option
  cannot be told in combinations within the limits, `usableWith` is `null`. A condition that is nested more than 100 levels deep counts as one that cannot be read, because
  reading it could end the host: its kind is left out and counted, and the others stay (decision, 2026-12-26). A level is an open parenthesis or one of several negations in a row. So it is with a condition
  that is longer than a value may be (NEWPROJ-088), whatever is in it.
- **NEWPROJ-083** (stage 1) — **`createProjectRequest`** (to the host) asks to create one project:

  | Field | Value | Meaning |
  |---|---|---|
  | `requestId` | number | identifies the request |
  | `cacheFolder`, `userSettingsFolder` | as in NEWPROJ-081 | |
  | `group`, `language` | as in NEWPROJ-082 | the kind |
  | `framework` | text or `null` | the `value` of the framework; the newest edition that offers it is used. `null`: the newest edition, with its own default |
  | `projectName` | text | the project's name |
  | `projectFolder` | text | the folder of NEWPROJ-023, which need not exist. It chooses the SDK (NEWPROJ-057) |
  | `options` | list of `{"name": ..., "value": ...}` | the chosen options, each at most once |
  | `solution` | object or `null` | `{"name": ..., "folder": ...}` of a new solution, or `null` when there is none to make |

  The solution file is an empty solution as the SDK makes it. The frontend adds the projects to it (NEWPROJ-044) before it opens it, so that there is one way of
  writing solution files.
- **NEWPROJ-084** (stage 1) — **`projectCreationPlannedNotification`** (from the host) comes before the first file or folder is made: `requestId`; `files`, every file
  that will be written, the solution file too; and `folders`, every folder that will be made, an outer one before what is in it. None
  of them exists yet. It is sent once for a project that is created, and never when the request is refused. By it the frontend takes away what
  a creation left that did not come to its end (NEWPROJ-045).
- **NEWPROJ-085** (stage 1) — **`createProjectResponse`** (from the host) ends it; nothing is written after it: `requestId` and `outcome`, one of

  | `kind` | Other fields | Meaning |
  |---|---|---|
  | `created` | `projectPaths`, list of texts; `solutionPath`, text or `null`; `fileToOpen`, text or `null`; `leftOutSteps`, list of objects | all files are there: the project files in the kind's order, at least one; the solution file; the file that the kind wants opened; and the steps that were not done (NEWPROJ-060), each with `description` and `instructions` (text or `null`), both as the kind says them |
  | `refused` | `reason`, object | nothing was planned, and nothing was written outside `cacheFolder` |
  | `cancelled` | | the frontend cancelled the request before everything was done; files can be there |
  | `failed` | `message`, text | why, in the words of the SDK; files can be there |

  The cases of `reason`:

  | `kind` | Other fields | Meaning |
  |---|---|---|
  | `noSdk`, `sdkBroughtAlong` | as in NEWPROJ-082 | |
  | `notOffered` | `missing`: `kind`, `framework` or `option`; `name`, text; `sdkVersion`, text; `globalJsonPath`, text or `null` | the chosen SDK does not offer it (NEWPROJ-057), or the kind has no such option. The engine itself would ignore an unknown option |
  | `invalidOptionValue` | `name` | the option cannot have this value |
  | `missingOption` | `name` | the kind demands this option |
  | `invalidName` | `name` | the name of the project or of the solution is wrong by NEWPROJ-027 or NEWPROJ-028 |
  | `invalidFolder` | `path` | the folder of the project or of the solution is not a full path, or a file stands there |
  | `outsideFolder` | `path` | the kind would write there, which is outside the project's folder, or inside it but behind a link (NEWPROJ-061) |
  | `alreadyExists` | `path` | something is there already: a file, a folder where a file has to go, or a link, also one that leads nowhere; or the kind itself has something where the solution file goes (NEWPROJ-061) |
  | `tooManyFiles` | | the kind makes more files, or more in them, than NEWPROJ-088 allows |
  | `noProject` | | the kind makes no project file |

  Whether the location itself leads elsewhere through a link is not the host's matter: the frontend checks it for an agent (NEWPROJ-061). The host
  refuses what lies behind a link **inside** the project's folder for everybody.
- **NEWPROJ-086** (stage 1) — **Cancelling.** The `cancelRequestNotification` that exists cancels either request. The host answers with `cancelled` and writes nothing afterwards;
  a cancellation that comes before the plan leaves nothing behind. One that comes after the response, or for another request, is ignored.
- **NEWPROJ-087** (stage 1) — **What the frontend does with what it cannot trust.** Every message about another request than the one it sent is left out, and so is
  everything after the response. The creation counts as broken off, and what the first plan names is taken away, when the host
  ends without a response; when a line is no message of this version; when a second plan comes; when `created` comes without a plan or names a project file,
  a solution file or a file to open that was not planned; when `solutionPath` is `null` although a solution was asked for, is there although none was, or is not the
  planned solution file; and when `refused` comes after a plan. **A plan that names a wrong place breaks the
  creation off too, and nothing that it names is taken away.** Right are only files inside the project's folder and one solution file, directly in
  the solution's folder and with the solution's name; and as folders the project's, those inside it, the solution's, and those above these two. A path that is not absolute or has a part `.` or `..` is
  wrong. So a host that lies can never make Rustide delete a file elsewhere.
- **NEWPROJ-088** (stage 1) — **Limits**, in characters (Unicode code points) and in entries:

  | What | At most |
  |---|---|
  | kinds in a list | 1,000 |
  | editions of a kind; its short names; its labels | 32 of each |
  | frameworks of an edition; its options; `optionNames` in `usableWith` | 100 of each |
  | choices of an option; combinations in `usableWith` | 256 of each |
  | a name: group, language, short name, name, label, suggested name, names and values of frameworks, options and choices, version, project and solution name | 256 characters |
  | a description, of a kind, an option, a choice or a step, and the instructions of a step | 2,048 characters |
  | the value of an option in a request, its default, the condition of an option, and a `message` | 4,096 characters |
  | a path | 32,767 characters |
  | options in a request; steps left out | 100 of each |
  | project files in a response | 1,000 |
  | files and folders of a plan together | 10,000 |
  | the contents of the files of a kind together | 256 MB (268,435,456 bytes) |

  The host cuts a description, a `message` and the text of a step that is longer, and ends it with "…" within the limit. It never cuts anything that names something: a kind that is
  past another limit is left out and counted in `leftOutKindCount`, and of too many kinds, project files or steps the first ones stay. A project past the limit of a plan is refused.
  Both sides reject a message that is past a limit as no message, and so they do with one in which a list that has at least one entry is empty, a text
  that is never empty is empty, an option is chosen twice, or a combination does not have one value for each of its options.

## Measurements

All at 100% display scale from captures; the dialog was 1464 × 818 px, 1 px border included, centered in the main window.

| Item | Value | How measured |
|---|---|---|
| Dialog | fill #1F1F1F, border 1 px #7160E8 | pixel columns |
| Heading | 24 px from the left edge, its line about 47 px below the upper edge | capture 23-19-47 |
| Boxes of pages 2 and 3 | 552 × 24 px, 24 px from the left; one box every 61 px; label about 29 px above the middle of its box | same |
| A box | fill #383838, border #424242; with the focus fill #1F1F1F, border #999999 | same |
| Wrong box | border #FF99A4, text of the sentence the same red family; everything below moves 26 px down | capture 23-18-10 |
| Buttons | 90 × 28 px, 6 px apart, 24 px from the lower and the right edge | capture 23-19-47 |
| Main button | #403582; a plain button under the pointer #4D4D4D | same |
| Left column / list | the list begins 541 px from the left edge and is 899 px wide, fill #242424 | capture 23-17-26 |
| Search box | 357 px wide; filters below it, each about 166 px wide, 187 px from one to the next | capture 23-16-31 |
| Row | 79 px high with one line of description, 94 with two; icon 28 px, text 52 px from the row's left | capture 23-17-23 |
| Selected row | #2E2E2E without the focus; #3D3D3D with the focus or under the pointer | same |
| Labels in a row | fill #3D3D3D on a plain and a selected row, about 17 px high, rounded, 10 px apart, 7 px padding | same |
| Time | 4 s after "Create" the code file was open, its colors complete within 10 s, on a busy computer | captures one after another |

Captures, in `plan/inspiration/observer-2026-12-25/`, with the operator's lists painted over: 2026-12-25-23-16-31.png (first page),
2026-12-25-23-16-40.png, 2026-12-25-23-16-43.png and 2026-12-25-23-16-46.png (filters), 2026-12-25-23-17-01.png (search), 2026-12-25-23-17-06.png
(nothing found), 2026-12-25-23-17-23.png, 2026-12-25-23-17-25.png and 2026-12-25-23-17-26.png (rows, focus and pointer), 2026-12-25-23-19-47.png (second page),
2026-12-25-23-18-08.png and 2026-12-25-23-18-10.png (errors), 2026-12-25-23-18-50.png (folder not empty), 2026-12-25-23-18-58.png (location), 2026-12-25-23-19-21.png (add
to the open solution), 2026-12-25-23-19-31.png and 2026-12-25-23-19-41.png (third page), 2026-12-25-23-21-29.png and 2026-12-25-23-21-37.png (adding a library),
2026-12-25-23-22-36.png (the folder exists), 2026-12-25-23-24-51.png (unsaved changes), 2026-12-25-23-23-23.png (after adding an existing project).

## Edge cases

- **A project of the same name in the solution** at another location: refused like a folder that exists (decision; not tried).
- **The location lies inside a Git repository**: nothing special; the new files are untracked.
- **The solution was changed by another program while the dialog is open**: the project is added to what is loaded then (decision).
- **The program is being debugged**: New Project is disabled (observed: dimmed in the toolbar), as during a build (BUILD-031).

## Out of scope

- The window that opens when the program starts without a solution, and cloning a repository.
- Creating a repository together with the solution.
- Export of a project as a template, and managing templates.
- Web sites without a project file, and shared projects.

## Open questions

1. The kinds used last, at the left of the first page: how many, in which order, can one be pinned or removed, and what stands
   there before any was used? Not looked at, since the list is the operator's. Until it is seen, NEWPROJ-112 holds.
2. Answered (2026-12-25): a new solution has the format that the SDK in use creates. The product writes the older one (`.sln`). The SDKs
   10.0.100 and 11.0.101 both create `.slnx` (tried with 11.0.101, read in the package of 10.0.100).
