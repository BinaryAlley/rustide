# Project properties

Observed in: Visual Studio 2022 (17.14), Windows 10, Dark theme, 100% display scale, with a program and a library of our
own, both SDK-style for .NET 9
Observer: agent session, 2026-12-25
Sources: https://learn.microsoft.com/en-us/dotnet/core/project-sdk/msbuild-props and the pages it links to (the MSBuild
properties that a row writes)

## Summary

A project's properties are a page in the document area on which the settings of the project file are changed without
editing the file: what is built, for which .NET, with which names, how strict the compiler is, and what the package
says. This spec covers the frame of the page, how a value shows, how it is saved, and the rows an ordinary program or
library needs. It does not cover every row of the product.

Each requirement names its stage and its source: **observed**, **public documentation**, **inferred** or **decision** (a
choice of this project). Labels in quotes are the observed ones. The examples use the program `River.Gate` and the
library `River.Core`.

## Requirements

### Opening and frame

- **PROJPROP-001** (stage 1) — **Opening.** Alt+Enter on a project in the Solution Explorer opens its page (observed),
  as do Properties in its menu and "River.Gate Properties" at the end of the Project menu (labels observed). The page is
  a tab like a document's, with the project's name without an extension. Opening it again activates the tab. Each
  project has a page of its own, and several can be open (observed).
- **PROJPROP-051** (stage 1) — **A container project has no page** (SETREE-046; decision, 2026-12-30). The rows of the page are
  about .NET projects, and none of them would do anything there. The row of the Project menu and that of its own menu are
  dimmed for it, and where the command is run all the same, it says that the project file can be edited instead.
- **PROJPROP-002** (stage 1) — **Parts** (observed). Over the whole width a search box; below it at the left the
  navigation, at the right the settings. Only the settings scroll. There are no buttons for OK or Apply.
- **PROJPROP-003** (stage 1) — **One long page** (observed). All categories stand below each other on the right, in the
  order of the navigation: a category's name as a large heading with a line below it, then its sections, each with its
  name at the left and its rows at the right, and a line between two sections.
- **PROJPROP-004** (stage 1) — **Navigation** (observed). It lists the categories; one is open and shows its sections,
  the others are closed. A click on a category opens it, closes the one before, and scrolls to its first section; a
  click on a section scrolls to it (inferred). While the settings are scrolled, the navigation follows: the section at
  the top is bold, and another category opens by itself (the second half inferred). The row that was clicked has a
  background until the scroll leaves its section.
- **PROJPROP-005** (stage 1) — **The end of the page** has so much empty space that the short last categories can also
  scroll to the top (observed for "Debug", with "Resources" and empty space below it).

### Searching

- **PROJPROP-010** (stage 1) — **Search** (observed). Typing keeps only the rows whose name or description holds the
  text, with their headings, and marks each occurrence. The navigation keeps only the categories and sections with such
  rows, each with its number, such as "Build (1)". No Enter is needed. "documentation" finds "Documentation file" under
  Build, Output.
- **PROJPROP-011** (stage 1) — When nothing is found, one sentence in the middle says so, and the navigation is empty
  (observed). The magnifier becomes a cross that empties the box; the page is then at its beginning again (observed).
  Esc does the same (decision).
- **PROJPROP-012** (stage 1) — A found row works as always, and a row that appears through a change joins the results at
  once (observed).

### A row

- **PROJPROP-020** (stage 1) — **Parts** (observed): the name in bold, for some a small question mark that opens the
  documentation, a description, and the control: a drop-down list, a text box, a larger text box for several lines, a
  check box with the description as its label, or a text box with "Browse...". Rustide's descriptions are its own words
  (AGENTS.md rule 15).
- **PROJPROP-021** (stage 1) — **What the project file sets itself** has a colored bar at the left of the row
  (observed): for a new program these are output type, framework, operating system, implicit usings and nullable. All
  others show the value that MSBuild has for them, without a bar.
- **PROJPROP-022** (stage 1) — **A value made of other properties** shows as it is written, `$(MSBuildProjectName)`, and
  below it, behind a gray bar, what it comes to: `River.Gate` (observed). When the text and the result are the same, the
  second line is empty; Rustide leaves it out (decision).
- **PROJPROP-023** (stage 1) — **Under the pointer** the row has a lighter background and a gear at its left (observed).
  With the keyboard, the row that has the focus shows them too (observed).
- **PROJPROP-024** (stage 1) — **The gear's menu** (observed):

  | Row | Meaning |
  |---|---|
  | "Use the same value across all configurations" | one value; checked when that is so |
  | "Vary value by Configuration" | one control for each configuration, "Debug" and "Release", below the description |
  | "Vary value by Platform" | the same for platforms; disabled when the project has only one (the reason is inferred) |
  | "Reset property to default value" | takes the entry out of the project file; disabled when there is none |

  Where a value cannot vary, as the assembly name, the first three are disabled. Rustide opens the menu with a right
  click on the row too (decision).
- **PROJPROP-025** (stage 1) — **Rows depend on others** (observed): a library has no "Startup object"; "XML
  documentation file path" appears when "Documentation file" is checked.

### Changing and saving

- **PROJPROP-030** (stage 1) — **When a change counts** (observed): a check box and a list at once; a text box when it
  loses the focus, also when that happens by closing the page. Enter does the same, and Esc brings back the value before
  (both inferred).
- **PROJPROP-031** (stage 1) — **When the file is written.** The product changes the project in memory at once and
  writes the file with Ctrl+S on the page or with Save All (observed); the tab has no mark for this, undo is not
  possible, and closing the page neither asks nor loses the change: the next Save All writes it (observed). Rustide is
  clearer (decision): it writes the project file at once with every change, as for all its other changes of project
  files (FILEOP-090), and Ctrl+Z on the page takes the last change back.
- **PROJPROP-032** (stage 1) — **What is written** (observed). A new entry goes to the end of the first `PropertyGroup`
  without a condition, with the indentation of its neighbors; an existing one is changed where it stands; nothing else
  changes (FILEOP-090). Check boxes write `True` or `False` in the product; Rustide writes `true` and `false`, as
  project files usually have it (decision).
- **PROJPROP-033** (stage 1) — **Values by configuration** (observed) go into a `PropertyGroup` with the condition
  `'$(Configuration)|$(Platform)'=='Debug|AnyCPU'`, one for each configuration, made when it is missing, behind the
  first group. Only the configurations whose value was changed are written. Going back to one value keeps that of the
  first configuration; the product writes it into the group of every configuration (observed), Rustide takes those
  entries out and writes one without a condition (decision). A group that becomes empty is removed (decision).
- **PROJPROP-034** (stage 1) — **Reset** removes the entry; the row shows the value that then holds, without a bar
  (observed).
- **PROJPROP-035** (stage 1) — **A change of the file from outside**, or in the editor once it is saved there, shows on
  the open page within a moment, without a question (observed for another program). A text that is being typed is not
  touched; when it is accepted, it is written into the new file (decision).
- **PROJPROP-036** (stage 1) — **A file that cannot be written** keeps its content: the row shows the value before, and
  a message says why (decision). Entries whose conditions are of another kind than PROJPROP-033, or that come from an
  imported file such as `Directory.Build.props`, are shown with the value they come to and with the place they come
  from; changing the row writes an entry into the project's own file (decision).
- **PROJPROP-037** (stage 1) — After a change the project is loaded anew by the language host, so that the editor
  follows it: nullable warnings come or go, and symbols turn code on or off (inferred).

### Categories and rows

- **PROJPROP-040** (stage 1) — **Categories** in the product (observed): Application (General, Win32 Resources,
  Dependencies), Global Usings, Build (General, Errors and warnings, Output, Events, Publish, Strong naming, Advanced),
  Package (General, License, Symbols), Code Analysis, Debug, Resources. Debug and Resources hold only a link to another
  place. Rustide has those of the table, and a category without any row does not show (decision).
- **PROJPROP-041** (stage 1) — **Rows** of Application and Build. Labels and controls are observed; the property of a
  row is observed where marked with *, otherwise from public documentation.

  | Section | Row | Control | Property |
  |---|---|---|---|
  | Application, General | "Output type" | list: Class Library, Console Application, Windows Application | `OutputType`* |
  | | "Target framework" | list of the .NET versions, by name (".NET 9.0") | `TargetFramework`* |
  | | "Target OS" | list, first "(None)" | the ending of `TargetFramework` |
  | | "Startup object" (programs only) | list, first "(Not set)" | `StartupObject` |
  | | "Assembly name" | text | `AssemblyName`* |
  | | "Default namespace" | text | `RootNamespace` |
  | Application, Win32 Resources | "Icon" | text and "Browse..." | `ApplicationIcon` |
  | Global Usings | "Implicit global usings" | check box | `ImplicitUsings`* |
  | Build, General | "Conditional compilation symbols", by configuration | text, "Add", the list of those added, and the result (`TRACE;DEBUG`) | `DefineConstants` |
  | | "Platform target" | list, "Any CPU" | `PlatformTarget` |
  | | "Nullable" | list, "Enable" | `Nullable`* |
  | | "Unsafe code" | check box | `AllowUnsafeBlocks` |
  | | "Optimize code", by configuration | check boxes | `Optimize` |
  | | "Debug symbols" | list | `DebugType` |
  | Build, Errors and warnings | "Warning level" | list | `WarningLevel` |
  | | "Suppress specific warnings" | text (`1701;1702`) | `NoWarn` |
  | | "Treat warnings as errors" | check box | `TreatWarningsAsErrors`* |
  | | "Treat specific warnings as errors" | text and result | `WarningsAsErrors` |
  | Build, Output | "Base output path" | text, "Browse...", result `bin\` | `BaseOutputPath` |
  | | "Documentation file" | check box | `GenerateDocumentationFile`* |
  | | "XML documentation file path" | text and "Browse..." | `DocumentationFile` |
  | Build, Events | "Pre-build event", "Post-build event" | several lines | a target in the project file |
  | | "When to run the post-build event" | list, "When the build succeeds" | `RunPostBuildEvent` |

- **PROJPROP-042** (stage 2) — **Rows of Package** (observed; properties from public documentation): "Generate NuGet
  package on build" (`GeneratePackageOnBuild`), "Package ID" (`PackageId`), "Title", "Package Version" (`Version`; it
  shows `$(VersionPrefix)` and `1.0.0`), "Authors", "Company", "Product", "Description" and "Copyright" (each of its own
  name), "Project URL" (`PackageProjectUrl`), "Icon" (`PackageIcon`), "README" (`PackageReadmeFile`), "Repository URL"
  (`RepositoryUrl`), "Repository type" (`RepositoryType`), "Tags" (`PackageTags`), "Release notes"
  (`PackageReleaseNotes`), "Pack as a .NET tool" (`PackAsTool`), "Package Output Path" (`PackageOutputPath`); in the
  section License "Package License", a list that begins with "None"; in the section Symbols "Produce a symbol package"
  (`IncludeSymbols`). After "Package Output Path" come "Assembly neutral language" (`NeutralLanguage`), "Assembly
  version" (`AssemblyVersion`) and "File version" (`FileVersion`). Rustide calls the row of the icon "Package icon",
  because the commands name a row by its label and "Icon" is that of the program (decision).
  - **Files.** The icon (`.png`, `.jpg` or `.jpeg`, at most 1 MB), the README (`.md`) and the license file (`.txt`,
    `.md` or no ending) are files in the folder of the project (limits from public documentation). A value that names a
    file outside it, also through a link, none at all, or one of another kind is refused with a reason, and nothing is
    written. An expression such as `$(Pictures)icon.png` is left to MSBuild.
  - **Into the package.** The property alone does not put the file into the package, and packing would fail. So the same
    change writes `<None Include="images\icon.png" Pack="true" PackagePath="images\" />` when no entry does that yet, and
    takes the entry out again with the value, unless it says more than that or another row names the file (decision).
  - **License.** The list has "None", a license by its identifier, and a file of the project. Each of the last two shows
    its row below at once: "License expression" (`PackageLicenseExpression`) or "License file" (`PackageLicenseFile`).
    The project file changes only once the license is named there; then the other way is taken out, because a package can
    have only one. "None" takes out both, and `PackageLicenseUrl` too, which NuGet has given up and the row tells of
    (decision; the opened list was not captured). An emptied row of a file or of the license removes the entry.
- **PROJPROP-043** (stage 2) — **The table of global usings** (observed): below the check box a line with "Using",
  "Alias", "Static" and "Add Using"; a check box "Show imported usings"; and a table of all usings. Those the SDK brings
  are dimmed and cannot be deleted.
  - The own ones come first, in the order of the file, then those that the evaluation of the first configuration has from
    other files. Of these a file of the solution is named, .NET is not (decision).
  - "Add Using" or Enter writes `<Using Include="..." Alias="..." Static="true" />` behind the last one of the file, or
    into a new `ItemGroup` at its end. The boxes and the check box of an own one change that entry alone, "Delete" takes
    it out, with a group that becomes empty. Nothing else of the file changes, and Ctrl+Z takes each back (decision).
  - Refused with a reason: a name that is none, one that is there already, and a static using with an alias, which C# does
    not know (decision).
  - An own entry with a condition, an expression or several names is dimmed too and is changed in the file (decision).
  - At most 500 lines are drawn; the state has all (decision).
- **PROJPROP-044** (stage 1) — **An unknown value**, such as a framework the list does not have, is shown as it is
  written and is kept until the user chooses another (decision). A value that is empty in the project shows as an empty
  control, as "Warning level" does (observed).

### Agents

- **PROJPROP-050** (stage 1) — **Commands and state** (AGENTS.md rules 22, 61 and 63; decision). A command opens the
  page of a project; others set a property, by name and optionally configuration, and reset it. The state gives for each
  row its name, written value, result, whether the project file sets it, and by configuration where it varies. Build
  events are commands that a build runs, so setting them as an agent needs the permission that running programs needs.
  The commands are `project-properties.open`, `.set`, `.reset`, `.vary`, `.unify`, `.search`, `.show-section`, `.browse`,
  `.show-documentation`, `.open-project-file`, `.add-using`, `.change-using`, `.delete-using` and
  `.show-imported-usings`, beside `solution-explorer.properties`; the state is
  `project-properties.pages`. A property is named by its identifier in the state, its label or the MSBuild property. A
  permission is looked at when a command runs and once more before the file is written, also for a step back that brings
  the commands of an event back. An agent acts on and reads only projects in its folders. Opening the documentation
  needs the permission to run programs, as all web pages do.

## Measurements

At 100% display scale, Dark theme. Captures 23-41-34, 23-42-04 and 23-42-25.

| Item | Value |
|---|---|
| Search box | 36 px high, 9 px from the edges of the page; background `#3D3D3D`, border `#424242` |
| Navigation | rows of categories 28 px apart, of sections 21 px, indented by 8 px; row clicked last `#666666`, 21 px high |
| Settings | begin 184 px from the left edge of the page; rows 128 px further to the right |
| Headings and lines | lines 1 px, `#DADADA` |
| Controls | 300 px wide, text box 23 px, list 21 px high; background `#383838`, border `#424242` |
| Descriptions | at most about 500 px wide, then they wrap |
| Bar for a value of the project file | 2 px wide, `#7160E8`, as high as the row's content |
| Bar for the result of an expression | 3 px wide, 23 px high, `#DADADA` |
| Row under the pointer | background `#262626`, over the whole width of the settings |

Captures, in `plan/inspiration/observer-2026-12-25/`: 2026-12-25-23-41-34.png (the page), 2026-12-25-23-41-46.png,
2026-12-25-23-41-48.png, 2026-12-25-23-41-52.png and 2026-12-25-23-42-02.png (Build), 2026-12-25-23-42-04.png,
2026-12-25-23-42-06.png, 2026-12-25-23-42-08.png and 2026-12-25-23-42-11.png (Package), 2026-12-25-23-42-25.png (gear),
2026-12-25-23-42-31.png (changed), 2026-12-25-23-42-55.png and 2026-12-25-23-43-19.png (search), 2026-12-25-23-43-23.png
(global usings), 2026-12-25-23-43-53.png, 2026-12-25-23-43-57.png and 2026-12-25-23-43-59.png (by configuration),
2026-12-25-23-44-26.png (changed outside), 2026-12-25-23-44-42.png (output types), 2026-12-25-23-45-12.png (a library).

## Edge cases

- **The project is unloaded or removed** while its page is open: the page closes (decision).
- **The project file is broken**: the page says so and offers to open the file (decision).
- **The file has unsaved changes in an editor**: a change on the page is refused, and a message says that the file must
  be saved first (decision).
- **Several frameworks** (`TargetFrameworks`): the list is disabled and shows them as they are written, with a link to
  the file (decision).

## Details decided while building

- **PROJPROP-024**: "Vary value by ..." changes only the page until a value is given; then the file says it.
- **PROJPROP-031**: a step back puts the whole text before the change back, and is refused when something else has
  changed the file since.
- **PROJPROP-032**: choosing an empty entry of a list, or taking the last symbol out, removes the entry. An emptied text
  box writes an empty entry, because that is another thing than the default; "Reset" removes it.
- **PROJPROP-036**: the place a value comes from is named only for files of the solution, not for those of .NET itself.
- **PROJPROP-041**: "Target OS" is refused for .NET Core 3.1 and older, which know no systems. The two rows of a chosen
  system show for Windows only. A version of .NET later than the installed SDK can be chosen, with a note at the row.
  After a change of the framework the packages are restored as after every change of packages.
- **A project that does not load** keeps its page, since its file can still be changed.
- **Before and after a build**: a target that does more than run commands is shown and changed only in the file.

## Out of scope

- Win32 resources other than the icon, strong naming, publishing, code analysis, resources and the rows under Advanced.
- Editing the launch settings of a project (what a start takes from them is in
  [../debugger/running-and-stepping.md](../debugger/running-and-stepping.md), DEBUGRUN-180 to DEBUGRUN-186); property pages of projects that are not SDK-style.
- Installing further .NET versions, which the product offers as a link.

## Open questions

For a session that may use the product:

1. The lists of "Target OS", "Platform target", "Nullable" and "Debug symbols" were not opened. Default: the values that
   the public documentation of each property names.
   **Observed 2026-12-28:** (a console program for .NET 9; captures in `plan/inspiration/observer-2026-12-28/`, named by
   their time) In the order of the lists:

   | Row | Entries |
   |---|---|
   | "Target OS" (01-09-55) | "(None)", "Android", "iOS", "MacCatalyst", "macOS", "tvOS", "Windows" |
   | "Platform target" (01-10-17) | "Any CPU", "x86", "x64", "ARM32", "ARM64" |
   | "Nullable" (01-10-22) | "Disable", "Enable", "Warnings", "Annotations" |
   | "Debug symbols" (01-10-28) | none; a file for the current platform; a portable file (chosen); portable and embedded in the program |
   | "Warning level" (01-10-58) | 0 to 8 and 9999, each with a few words; empty while the project sets none |
   | "When to run the post-build event" (01-10-40) | "Always", "When the build succeeds", "When the output is updated" |
   | "Target framework" (01-10-46) | .NET 10.0 down to 5.0, then .NET Core 3.1 and older; Rustide begins with .NET 11.0 (decision) |

   The chosen entry is marked when a list opens, and Esc closes it. Choosing "Windows" as the system wrote
   `net9.0-windows` into `TargetFramework` and brought two more rows below at once: "Target OS version", a list (7.0,
   8.0 and the versions of 10.0), and "Supported OS version" (01-11-09, 01-11-14).
2. What the product does when the project file is open in an editor with unsaved changes.
   **Observed 2026-12-28:** Nothing is refused, and no question comes. The page keeps showing the values of the saved
   file: "Nullable" changed to `disable` in the editor and not saved still showed "Enable" on the page (01-11-50). A row
   changed on the page then goes into the **unsaved text in the editor** at once, beside what was typed there
   (01-12-09); the file on disk stays as it was. Ctrl+S on the page writes the file with both changes and takes the mark
   off the editor's tab. Not tried: the same property changed in both places.
3. Where does the page of a console program for .NET 9 differ from the requirements?
   **Observed 2026-12-28:** Everything looked at matches, except for rows that the spec does not name:
   - PROJPROP-041, Build, General: "Generate assembly info", a check box, on, between "Nullable" and "Unsafe code".
     Build, Output: "Reference assembly", a check box, on, above "Documentation file". Application, General: the two
     rows of question 1 for a chosen system.
   - PROJPROP-042: after "Package Output Path" come "Assembly neutral language" (a list, "(None)"), "Assembly version"
     and "File version" (texts, empty, with the result `1.0.0.0`); the section Symbols has the check box "Produce a
     symbol package". "Icon" and "README" have "Browse...", "Description" and "Release notes" are larger boxes.
   - PROJPROP-040: Code Analysis has two sections, "All analyzers" and ".NET analyzers", and Global Usings one,
     "General".
   - PROJPROP-031 and the edge case "The file has unsaved changes in an editor": the product does not refuse (question
     2).
   - PROJPROP-043: the wheel over the table of usings does not scroll the page, not even at the table's end.

   A change of the project file by another program showed on the open page at once, as PROJPROP-035 says (01-11-26).
