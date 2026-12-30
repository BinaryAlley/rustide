# Code Coverage

Observed in: Visual Studio 2022 (version not recorded), Windows, with an open-source extension that adds this feature;
only its options page, its tab and two of its menu rows were captured
Observer: agent session, 2026-12-18
Sources: operator-provided captures (not kept in the repository): three of the options page, others that show the
window's tab and the rows in the Tools menu. The extension is Fine Code Coverage,
https://github.com/FortuneN/FineCodeCoverage, under the Apache License 2.0, which AGENTS.md rule 31 allows; its readme
file, its list of changes, its option definitions and the four pictures in its readme file were read on 2026-12-18 for
behavior only, and nothing was copied. For the collectors, all read on 2026-12-18:
https://github.com/coverlet-coverage/coverlet, https://github.com/SteveGilham/altcover,
https://github.com/OpenCover/opencover, https://github.com/microsoft/codecoverage,
https://github.com/danielpalme/ReportGenerator and
https://learn.microsoft.com/en-us/dotnet/core/testing/unit-testing-code-coverage

## Summary

Code coverage says which lines of the code ran while the tests ran, and which did not. After a test run, a user sees a
colored mark beside every line of the code under test, and in a tool window the numbers for each assembly and class. It
is used to find code no test reaches, before changing that code or after writing tests for it. The operator made it a
built-in feature (2026-12-18).

Requirements are marked **capture**, **public documentation** (here the extension's readme file, its pictures and its
option definitions), **operator**, **inferred** or **decision**. Examples use the solution `Shop` with the projects
`Shop.Core` and `Shop.Tests`.

## Stages

Each stage is useful alone, after the ones before it.

| Stage | Name | What the user can do after it |
|---|---|---|
| 1 | Marks | run tests and see in the editor which lines ran; switch the marks off and clear them |
| 2 | Numbers | see coverage by assembly and class in the tool window, sort, filter and open a class; open the results file |
| 3 | What counts | choose what is included and excluded, for all projects or one; decide when results are taken |
| 4 | While editing | see which code was changed or added since the run and which was left out; color whole lines |
| 5 | Risk hotspots | see methods that are complex and badly tested |
| R | Razor | marks in `.razor` files; needs the language services for Razor |

All stages need a Test Explorer that can run tests ("What the Test Explorer has to deliver"). It has no spec yet.

## Words

- **Coverable line**: a line with code that can run and that is included. Comments, blank lines, and declarations
  without code are not coverable.
- **Covered**: it ran, and every way through it was taken. **Partially covered**: it ran, but of the ways through it,
  such as the two of a condition, not all were taken. **Uncovered**: it did not run (public documentation).
- **Branch**: one of the ways a condition can go.

## Requirements

### When coverage is taken

- **COVERAGE-001** (stage 1) — **It follows test runs.** Whenever the user runs tests, all or some, coverage is taken
  for that run, with no separate command (public documentation). It is never taken by opening, building, saving or
  typing, and never continuously (public documentation: not live).
- **COVERAGE-002** (stage 1) — **In the same run.** The tests are not run a second time, and what is measured is exactly
  what the chosen tests reached (public documentation, for the collector that the captured options select). Test
  projects run one after another or at the same time, as without coverage (decision).
- **COVERAGE-003** (stage 1) — **The test run comes first.** Tests have the same results with coverage as without, apart
  from time. When coverage cannot be taken, the tests run all the same, and the window, the output of COVERAGE-092 and
  the state say why there is no coverage (AGENTS.md rule 30; decision).
- **COVERAGE-004** (stage 1) — **Off.** With `code-coverage.enabled` off, tests run without any measuring, and results
  that exist stay until they are cleared (capture: on; public documentation; that results stay is a decision).
- **COVERAGE-005** (stage 1) — **The results of the last run count.** They replace those of the run before completely,
  also when the last run had only one test (public documentation). Several test projects of one run give one result: a
  line is covered if any of them covers it (public documentation: one report for all).
- **COVERAGE-006** (stage 1) — **During the run** the old marks and numbers stay, and the window's toolbar shows that a
  run is going on. The new ones appear together once the run has ended (decision). A run that is cancelled, or whose
  process ends unexpectedly, changes nothing, and the window says that it gave no coverage (decision).
- **COVERAGE-007** (stage 3) — **Failed tests.** With `code-coverage.collect-when-tests-fail` off, a run with a failed
  test gives no coverage, and the window says so (capture: on; public documentation; the message is a decision).
- **COVERAGE-008** (stage 3) — **Small runs.** Coverage is taken only for runs with more tests than the number in
  `code-coverage.run-above-test-count` (capture: 0; public documentation). For smaller ones nothing is measured.
- **COVERAGE-009** (stage 1) — **After a restart** and after closing the solution there are no marks and numbers until
  the next run (decision, operator asked, open question 4).

### Protection

- **COVERAGE-010** (stage 1) — **Nothing the user owns is changed.** No project file, no settings file for tests and no
  source file is written, and no package is added to a project (decision; the extension writes into project files,
  public documentation).
- **COVERAGE-011** (stage 1) — **The build output is left as it was.** A collector that changes assemblies in order to
  measure puts the originals back before Rustide says that the run has ended. If that did not happen, because the
  computer or Rustide stopped, the next start, build or test run restores them first or builds them again. No later
  build, package or publish may contain a changed assembly (decision). A build that is started while they are being put
  back is not refused: it waits, can be cancelled meanwhile, and goes on by itself (decision, 2026-12-30). What is put back,
  after a run or at the next start, follows the stricter rule of COVERAGE-015: a file that is not known to be the changed one of its
  original stays as it is, and the output names it.
- **COVERAGE-012** (stage 1) — **Marks belong to the sources that were tested**, that is, those that the tested
  assemblies were built from. Marks are never put on lines they do not belong to: a file whose text is another one now,
  in an editor or on disk, is treated as COVERAGE-040 and COVERAGE-041 say (AGENTS.md rule 25; public documentation for
  a file changed outside the editor).
- **COVERAGE-013** (stage 1) — **Outside the frontend.** Collecting, reading and combining results happen in processes
  of their own or in the background. A collector that crashes, hangs or writes nonsense leaves Rustide and the test run
  as they are, and is reported as COVERAGE-003 says. When Rustide exits, no process of a collector stays behind
  (AGENTS.md rules 24 and 26; decision).
- **COVERAGE-014** (stage 1) — **Nothing leaves the computer**, and nothing is loaded from the internet during a run
  (decision).
- **COVERAGE-015** (stage 1) — **What a collector writes is not trusted** (decision, 2026-12-30). A results file that is
  damaged, or larger than 512 MB, gives nothing, and the output says so; the results of the other test projects count
  all the same. Files outside the folder of the solution are left out, except those of its projects that lie elsewhere.
  A line number that a file cannot have is left out.
  - **A source file behind a link** that leads out of the folder counts for a person, by its path in the folder. For an
    agent the place decides to which the link leads (COVERAGE-120; decision, 2026-12-30).
  - **A list of what to put back** into the build output replaces an assembly only when all of this holds: the file there
    is an assembly with the mark of the collector in it; what was kept is a whole assembly without that mark; both have
    the same assembly name; and neither the file nor a folder on the way to it below the folder of the output is a link.
    Otherwise the file stays as it is, and the output names it: a changed file that is known is better than a wrong one
    that is not (decision, 2026-12-30). The folder of the output is the innermost one that has all files of the list in it.
    When that folder is itself a link, nothing in it is put back either, and a collector gets nothing from it. The same
    holds for what is put back right after a run.
  - An assembly that is gone by the end of a run is not put back, since somebody has cleaned or built meanwhile. The output
    names it, and it does not stand in the way of the next run (decision, 2026-12-30).
  - An assembly that was only partly written, because the program ended meanwhile, is put back when it begins like an
    assembly, or is empty, and cannot be read as one. A file that never was an assembly is left alone (decision,
    2026-12-30).
  - Symbols are put back only together with their assembly, before it, so that an interruption leaves both to be done
    again (decision, 2026-12-30).
  - A list larger than 16 MiB is not used, and neither is one that is damaged or names a place with `..` in it. The output
    says so, and the list stays (decision, 2026-12-30).
  - While a file is known to be changed still, no coverage is measured, since its changed form would be kept as the
    original. The tests run without it (decision, 2026-12-30).

### Marks in the editor

- **COVERAGE-020** (stage 1) — **In the indicator margin** (EDITOR-003), every coverable line has a vertical bar as tall
  as the line, about 4 px wide, in the middle of the margin (public documentation: pictures; place and width measured
  there). Its color says covered, partially covered or uncovered. The bars of consecutive lines touch. Other
  signs of that margin, such as breakpoints, are drawn over the bar and stay clickable (decision). A wrapped line has
  the bar on all its rows (decision).
- **COVERAGE-021** (stage 1) — **In the vertical scroll bar** (EDITOR-036), each coverable line has a small mark in the
  same color, at the place in the bar that matches the line, right of the change marks of EDITOR-038 (public
  documentation: pictures). Where several lines fall on one pixel, uncovered wins over partially covered, and that over
  covered (decision).
- **COVERAGE-022** (stage 1) — **Tooltip.** Resting the pointer on a bar says in our own words what it means, with the
  numbers where there are any: how often the line ran and how many of its branches were taken, for example "Partially
  covered: 1 of 2 branches" (decision).
- **COVERAGE-023** (stage 1) — **In which files**: in every open document whose file has results, in all editors that
  show it, test code included (public documentation; COVERAGE-063). A document opened later gets its marks within 100 ms
  after its text is there, and the text never waits for them (decision).
- **COVERAGE-024** (stage 1) — **Which marks.** `code-coverage.show-in-editor` switches off all marks. Below it, the
  margin and the scroll bar each have a switch, and each of them has one for every kind of line (capture; public
  documentation). At first covered, partially covered and uncovered lines are shown in both (capture).
- **COVERAGE-025** (stage 1) — **Toggle Coverage Marks** switches `code-coverage.show-in-editor`, at once and for all
  documents, and forgets no results (capture: a menu row; public documentation). It has no shortcut at first and can be
  given one (public documentation).
- **COVERAGE-026** (stage 1) — **Clear Coverage Results** removes all marks and numbers until the next run (capture: a
  menu row; public documentation: meant for results that are out of date). It is disabled while there are none
  (decision).
- **COVERAGE-027** (stage 4) — **Colored lines.** With `code-coverage.highlight-lines` on, the code of a line, from the
  start of the text area to the line's last character, also has a fill in the color of its kind (capture: off; public
  documentation: pictures). The fill is dark enough that code keeps its colors and stays readable; selected text and the
  found text of a search are drawn over it (decision; in the pictures the fill is bright and the text changes its
  color). Again each kind of line has its own switch.

### Changed, new and left-out code

- **COVERAGE-040** (stage 1) — **After an edit** the marks move with their lines. A line whose own text was changed
  loses its mark; when the change is undone, it has it again (public documentation for the loss; the return is a
  decision). The numbers of the window stay those of the run (decision).
- **COVERAGE-041** (stage 1) — **A file that was changed outside an editor** since the run has no marks, and neither has
  one that was edited while the run was going on (public documentation). The class in the window then says that its file
  has changed (decision). A document that is closed and opened again with the same text has the marks it had (public
  documentation). "Changed since the run" goes by the time of the file: one that was written after the build of the run
  went on with the files it had saved, or, without a build, after the run began, is another one than was tested
  (decision, 2026-12-30).
- **COVERAGE-042** (stage 4) — **Changed code.** In languages with language services, C# first, changing anything inside
  a method or another member takes the marks from all its lines, since the run no longer says anything about it, and
  gives the line where the member starts a mark "Changed" (public documentation: readme file and pictures). Until stage
  4, and with `code-coverage.follow-edits` at "Text only", COVERAGE-040 holds alone (capture: the language services are
  used; public documentation: the other choice is for slow computers).
- **COVERAGE-043** (stage 4) — **New code.** Lines with code added after the run have a mark "New" (public
  documentation).
- **COVERAGE-044** (stage 4) — **Left-out code.** Code that could run but is excluded (COVERAGE-062) has one mark "Not
  included" on the first line of the member, attributes included (public documentation: pictures).
- **COVERAGE-045** (stage 4) — These three kinds are off at first, everywhere (capture).
- **COVERAGE-046** (stage R) — **Razor files.** With `code-coverage.razor-code-only` on, only those lines of a `.razor`
  file have marks that hold code written there (capture: off; public documentation).

### The window

- **COVERAGE-050** (stage 2) — A tool window titled "Code Coverage". From top to bottom: the title bar, a toolbar, a row
  with the views to choose from, and the chosen view: "Coverage", "Summary", from stage 5 "Risk Hotspots", and "Log"
  (public documentation: pictures; observed 2026-12-30). "Log" shows the lines of the output of COVERAGE-092 and keeps
  none of its own; its tab has no sign for new lines (decision, 2026-12-30). The window docks like every tool window
  (BUILDBASE-001). Before the first run the first three views say in our own words that running tests fills them, and have
  a link to the Test Explorer (decision). When the last run gave no coverage, a line below the views says why, also while
  the numbers of an earlier run are shown (COVERAGE-003).
- **COVERAGE-051** (stage 2) — **Its place.** It is a tab of the bottom group in the default layout, between "Error
  List" and "Output" (capture: the order of the auto-hidden tabs; BUILDBASE-002). View > Other Windows > Code Coverage
  shows it (MENUBAR-050). It never comes forward by itself (decision).
- **COVERAGE-052** (stage 2) — **Toolbar**, left to right; a run that is going on is shown at its right end (public
  documentation for items 1 and 2, capture for what 3 and 4 do; that 3 and 4 stand here is a decision).
  `code-coverage.show-toolbar` hides it (capture: on):

  | # | Button | Command | Stage |
  |---|---|---|---|
  | 1 | Open Results File | `code-coverage.open-results-file` | 2 |
  | 2 | Open Risk Hotspots File | `code-coverage.open-risk-hotspots-file` | 5 |
  | 3 | Toggle Coverage Marks | `code-coverage.toggle-marks` | 1 |
  | 4 | Clear Coverage Results | `code-coverage.clear` | 1 |

  Until stage 2, the commands of 3 and 4 are reached by the menu (COVERAGE-055).
- **COVERAGE-053** (stage 2) — **View "Coverage"**: a table with one row for each group and, under it, one for each
  class (public documentation: pictures). The columns, left to right:

  | Column | Content |
  |---|---|
  | Name | the group, with a glyph that folds it, or the class |
  | Covered, Uncovered, Coverable, Total | numbers of lines; a partially covered line counts as covered; Total counts all lines of the class's files |
  | Line coverage | covered lines as a share of the coverable ones, with one decimal, and a bar, green for the share and red for the rest |
  | Covered, Total | numbers of branches |
  | Branch coverage | the same share and bar for branches |

  Clicking a heading sorts by the column, inside each group; clicking it again turns the order around (public
  documentation; as ERRORLIST-016): first upwards, then downwards, then upwards again; there is no third state without
  an order. It sorts the groups and the classes in each group. At first the table is sorted by name, upwards (observed
  2026-12-30). The headings stay in view while the rows scroll (decision). Where nothing is coverable, the share is empty
  and not 0% and the bar is gray (decision; observed). Shares are cut to one decimal and not rounded, so 100% means every
  line (observed; decision, 2026-12-30); a decimal that is zero is left out, as in "75%" (observed). The rows of groups are
  bold (observed). Rows are 27 px high and bars 150 × 13 px (observed). The columns can be moved
  and made wider or narrower like those of the other lists (LISTCOL-010), which `code-coverage.columns` keeps. A row of a
  class whose file has changed since the run says so behind its name (COVERAGE-041).
- **COVERAGE-054** (stage 2) — **Above the table** (public documentation: pictures): "Collapse All" and "Expand All"; a
  choice of grouping; and a filter box. Typing in the box narrows the classes to those whose name with its namespace
  contains the text, ignoring case; groups without any are gone, and the others show the numbers of what is left
  (decision, 2026-12-30; in the extension they keep those of the whole group). A cross in the box empties it (observed).
  The grouping is a drop-down list (decision, 2026-12-30; a slider in the extension) with the steps "No grouping", which
  has one group "All"; "By assembly", the first value; and "By namespace, level 1", 2 and so on, as many as the longest
  namespace has parts (observed). With namespaces the assembly stays the outer group, and inside it stands a group for
  each namespace, cut to so many parts; classes outside of every namespace stand in a group "(no namespace)".
  Before anybody has folded anything, the groups of assemblies are folded when there is more than one, and all others are
  unfolded (decision, 2026-12-30); for an agent, the assemblies that it may know of are counted (COVERAGE-120). What is folded stays so by its name, also after the next run, until the solution is
  closed (decision). The total of lines of a group counts a file once, however many of its classes are in it (decision).
- **COVERAGE-055** (stage 1) — **Menu rows.** The Test menu has "Toggle Coverage Marks", with a check mark while they
  are on, and "Clear Coverage Results" (decision, operator asked, open question 5; MENUBAR-050). The
  extension has both in the Tools menu (capture).
- **COVERAGE-056** (stage 2) — **Opening.** A double-click or Enter on a class opens its file at the class, with the
  focus in the editor (public documentation: a link; as ERRORLIST-026; in the extension one click opens the file and does
  not go to the class). That is a jump (NAVHIST-020). A class in several files opens the one with the most uncovered lines
  (decision). The place is the name of the class where it is declared, looked for in the text before its first line with
  results; when it is not found there, it is that line (decision, 2026-12-30: the results do not name the place). Enter or
  a double-click on a group folds or unfolds it.
- **COVERAGE-057** (stage 2) — **View "Summary"**: the numbers of assemblies, classes, files, covered, uncovered,
  coverable and total lines, line coverage as share and numbers, covered and total branches, and branch coverage (public
  documentation: pictures), a share as "22.1% (63 of 284)" (observed); also when the run ended and how many tests it had
  (decision).
- **COVERAGE-058** (stage 2) — **What the table leaves out** (capture; public documentation). Groups and classes without
  any coverable line are hidden at first; those with nothing covered, and those fully covered, are shown at first. Each
  has a setting. The Summary counts all of them. While something is hidden, the window says how many classes
  (AGENTS.md rule 30; decision). Classes that the filter leaves out are not counted as hidden. A group is there when one
  of its classes is.
- **COVERAGE-059** (stage 2) — **Names of classes.** With `code-coverage.types-with-namespace` off, only the class's own
  name is shown (capture: on). When on, `code-coverage.namespace-display` chooses between (public documentation; seen:
  the first): always in full; never; not while grouped by namespace; without the part that the group already shows. Two
  classes with the same short name in a group show enough of the namespace to tell them apart (decision).

### What is included

- **COVERAGE-060** (stage 1) — **Without any settings**, all assemblies that were built from sources of the solution
  count, and the test projects with them (public documentation for the test projects; capture: on). Packages, the .NET
  libraries and test frameworks never count unless they are included by name (decision; the extension may count them).
  Code marked with the .NET attribute `ExcludeFromCodeCoverage` never counts (public documentation), wherever the
  attribute may stand (tried with the collector, 2026-12-30): on a method, also an asynchronous one or an iterator, with
  the lambda expressions and local functions in it; on a property or one of its accessors; on a constructor; on a class,
  a structure or a record, with the classes inside it; on one part of a partial class, for all its parts; and on a whole
  assembly. A class derived from such a class counts, unless it has the attribute itself. What is left out this way is
  nowhere: it has no marks, no row in the window, and is in no number; an assembly or a class without anything else is
  not listed. A test project that is left out as a whole is no failure: when the collector took part in its tests
  without a complaint and the run gave results, the output says only that the project has no code that counts (decision,
  2026-12-30).
  Test projects that Test Explorer cannot run yet, because they only run the newer way (TESTEXP-011), have no coverage;
  the output of a run names them (decision, 2026-12-30; AGENTS.md rule 30).
- **COVERAGE-061** (stage 1) — **Excluded at first**: code with the attribute `GeneratedCode`, and files in a folder
  `Migrations` (public documentation; the captured lists were not opened). They are the first entries of
  `code-coverage.exclude`. Until stage 3 brings that setting, they always hold (decision, 2026-12-30).
- **COVERAGE-062** (stage 3) — **Two lists, "Include" and "Exclude"** (decision; the
  extension has separate lists for its collectors). An entry has a kind and a pattern, in which `*` stands for any
  characters and `?` for one; for files, `**` stands for any folders:

  | Kind | Is compared with | For example |
  |---|---|---|
  | Assembly | its name without extension | `Shop.Core*` |
  | Type | the full name with its namespace | `Shop.Core.Import.*` |
  | Member | the full name with the types of its parameters | `Shop.Core.Customer.Load(*)` |
  | Attribute | the attribute's name, with or without namespace, on an assembly, type or member | `GeneratedCode` |
  | File | the path from the solution's folder | `**/Migrations/*` |
  | Company | the company named in the assembly | `Shop Ltd*` |
  | Public key | the short public key of a signed assembly | `0a1b*` |

  An empty list "Include" includes everything; with entries, only what one of them fits counts. "Exclude" wins over
  "Include" (public documentation for both).
- **COVERAGE-063** (stage 3) — **The test projects**: `code-coverage.include-test-assembly` (capture: on). Off leaves
  them out, also when "Include" names them (decision).
- **COVERAGE-064** (stage 3) — **Only what is referenced**: with `code-coverage.include-referenced-projects` on, the
  projects that a test project directly refers to are added to its "Include" (capture: off; public documentation).
- **COVERAGE-065** (stage 3) — **For one project or folder.** A file `code-coverage.json` in a project's folder, or in a
  folder above it up to the solution's, can set these lists and the settings of COVERAGE-063 and COVERAGE-064, as well
  as whether coverage is taken at all. Nearer files win over farther ones, and all win over the options; a list says
  whether it replaces or adds to the one above (public documentation for the levels and the choice; name and format are
  ours, decision). Such a file cannot set anything else, above all no programs or folders (decision).
- **COVERAGE-066** (stage 3) — **The project's own test settings.** When a test project has a `.runsettings` file that
  already sets up coverage, what that file includes and excludes holds alone. With `code-coverage.run-settings-only`
  off, the lists above fill in what the file leaves open (capture: on; public documentation).
- **COVERAGE-067** (stage 3) — A wrong entry is refused on the page (OPTIONS-054). In a file it is left out, the window
  names it, and the other entries hold (decision).

### Risk hotspots

- **COVERAGE-070** (stage 5) — **View "Risk Hotspots"** lists the methods that go over a limit, the worst first (public
  documentation): by the measure that is over its limit by the greatest factor. Columns: "Assembly", "Class", "Method"
  and one for each measure; a choice of assembly, of how many are listed (10, 100, the first value, or all), and a filter
  box for the names of classes and methods stand above it (public documentation: pictures; the numbers are a decision). A
  value over its limit is marked (decision). When more go over a limit than are listed, the window says how many there are
  (AGENTS.md rule 30). Double-click or Enter on a method opens its file at its first line with results, as in
  COVERAGE-056.
- **COVERAGE-071** (stage 5) — **Measures and limits** (capture for the limits; public documentation). A method is
  listed when one of them is over its limit:

  | Measure | Setting | Limit |
  |---|---|---|
  | Cyclomatic complexity: the number of independent ways through the method | `code-coverage.cyclomatic-complexity-limit` | 30 |
  | Crap score: high for complex code with few tests; complexity² × (1 − coverage)³ + complexity | `code-coverage.crap-score-limit` | 15 |
  | NPath complexity: the number of all possible ways | `code-coverage.npath-complexity-limit` | 200 |

  Rustide works the measures out itself from the branches that the collector names (decision, 2026-12-30). The branches
  that begin at the same place of the compiled code are the ways out of one decision. The cyclomatic complexity is one
  more than the sum of these ways less one each; the NPath complexity is their product, which is an upper estimate, since
  the collector does not say which decisions exclude each other. Both are of the compiled code, in which the compiler
  adds decisions of its own, such as for asynchronous methods. The coverage of a method is that of its lines. When the
  results do not say where branches begin, there are no measures, and the view says so (AGENTS.md rule 30). The limits
  only choose what is listed; no run or build fails because of them (decision). What the compiler makes of a method is
  listed under the name of the method: an iterator or asynchronous one by its own name, a lambda expression or a local
  function by that of the method around it with a note (decision).
- **COVERAGE-072** (stage 5) — Without any such method the view says so and names the limits (public documentation).

### Results as files

- **COVERAGE-080** (stage 2) — **Open Results File** opens the combined results in an editor, in the Cobertura format,
  an XML format that other tools read (public documentation). **Open Risk Hotspots File** does the same with the methods
  of COVERAGE-070, all of them and whatever the window's filter says, in a small XML format of our own (public
  documentation; stage 5; the format is a decision). Saving one elsewhere is the editor's Save As. The two commands are
  disabled while there are no results. A file is written in the background when it is asked for, and opened then
  (decision, 2026-12-30).
- **COVERAGE-081** (stage 2) — **Where the files are**: in a folder of Rustide's own outside the solution. With a name
  in `code-coverage.results-folder`, they are in a folder of that name in the solution's folder instead, which is
  created when needed (capture: empty; public documentation). The name may not lead out of the solution's folder.
  Rustide replaces and deletes only files it wrote itself (decision). A folder of a run in which there is something else
  stays with that, without the files of Rustide, and folders among those of the runs that are not of a run are never
  touched (decision, 2026-12-30). The setting waits until the options window has
  boxes for text (2026-12-30); until then the first sentence holds alone, and its row is not implemented.
- **COVERAGE-082** (stage 2) — Files of earlier runs are deleted with the next run, so they never pile up (decision);
  also when the results are cleared or the solution is closed. What stays when Rustide ends is deleted at the next start.

### Colors and messages

- **COVERAGE-090** (stage 1) — **Colors** are theme tokens (AGENTS.md rule 23; for Dark THEMEDARK-260 to
  THEMEDARK-262; decision, operator asked, open question 6), with a value for each of the six kinds
  of lines, the same for margin, scroll bar and the bars in the table, and a darker one for the fill of COVERAGE-027.
  They can be changed on Environment > Fonts and Colors, once that page exists (public documentation; OPTENV-007).
- **COVERAGE-091** (stage 1) — **The status bar** is left to the test run. Only when a run gave no coverage although it
  is on, a text says so (decision).
- **COVERAGE-092** (stage 1) — **An output "Code Coverage"** (OUTPUT-010) holds what the collectors say and what Rustide
  did with it, for finding out why something is missing (public documentation). The view "Log" of the window shows the
  same lines (COVERAGE-050).

### Speed

- **COVERAGE-100** (stage 1) — The UI thread only draws the marks of visible lines and the visible rows of the table.
  Reading, combining, sorting, filtering and moving marks along with edits never hold up typing or scrolling (AGENTS.md
  rules 24 and 46; decision).
- **COVERAGE-101** (stage 1) — Targets for `perf/budgets.toml` (decision; none was measured):

  | What | Target |
  |---|---|
  | Typing and scrolling in a file of 100,000 lines, all with marks, in all three places | as without marks |
  | From the end of a run to marks and numbers, for a solution of 1,000 projects and 5,000,000 coverable lines | 5 s |
  | Sorting, grouping or filtering 100,000 classes | shown within 200 ms |
  | Memory for the results of that solution | at most 100 MB |

- **COVERAGE-102** (stage 1) — Files without an open document have no marks prepared; their results are kept in a small
  form (decision).

### Settings

- **COVERAGE-110** (each setting comes with the stage of its requirement) — The pages are in
  [../options/pages/code-coverage.md](../options/pages/code-coverage.md). Seen values are the defaults (operator,
  2026-12-18). "Agent: yes" means that an agent may change the setting (OPTIONS-081):

  | Setting | Default and value seen | Agent | Requirement |
  |---|---|---|---|
  | `code-coverage.enabled` | on | yes | COVERAGE-004 |
  | `code-coverage.collect-when-tests-fail` | on | yes | COVERAGE-007 |
  | `code-coverage.run-above-test-count` | 0 | yes | COVERAGE-008 |
  | `code-coverage.show-in-editor` | on | yes | COVERAGE-024 |
  | `code-coverage.follow-edits` | with the language services | yes | COVERAGE-042 |
  | `code-coverage.razor-code-only` | off | yes | COVERAGE-046 |
  | `code-coverage.show-in-margin` | on | yes | COVERAGE-024 |
  | `code-coverage.margin-covered`, `code-coverage.margin-partially-covered`, `code-coverage.margin-uncovered` | on, on, on | yes | COVERAGE-024 |
  | `code-coverage.margin-changed`, `code-coverage.margin-new`, `code-coverage.margin-not-included` | off, off, off | yes | COVERAGE-045 |
  | `code-coverage.show-in-scroll-bar` | on | yes | COVERAGE-024 |
  | `code-coverage.scroll-bar-covered`, `code-coverage.scroll-bar-partially-covered`, `code-coverage.scroll-bar-uncovered` | on, on, on | yes | COVERAGE-024 |
  | `code-coverage.scroll-bar-changed`, `code-coverage.scroll-bar-new`, `code-coverage.scroll-bar-not-included` | off, off, off | yes | COVERAGE-045 |
  | `code-coverage.highlight-lines` | off | yes | COVERAGE-027 |
  | `code-coverage.highlight-covered`, `code-coverage.highlight-partially-covered`, `code-coverage.highlight-uncovered` | on, on, on | yes | COVERAGE-027 |
  | `code-coverage.highlight-changed`, `code-coverage.highlight-new`, `code-coverage.highlight-not-included` | off, off, off | yes | COVERAGE-045 |
  | `code-coverage.include` | empty | yes | COVERAGE-062 |
  | `code-coverage.exclude` | the two entries of COVERAGE-061; seen: two lists, not opened | yes | COVERAGE-062 |
  | `code-coverage.include-test-assembly` | on | yes | COVERAGE-063 |
  | `code-coverage.include-referenced-projects` | off | yes | COVERAGE-064 |
  | `code-coverage.run-settings-only` | on | yes | COVERAGE-066 |
  | `code-coverage.hide-not-coverable` | on | yes | COVERAGE-058 |
  | `code-coverage.hide-uncovered` | off | yes | COVERAGE-058 |
  | `code-coverage.hide-fully-covered` | off | yes | COVERAGE-058 |
  | `code-coverage.types-with-namespace` | on | yes | COVERAGE-059 |
  | `code-coverage.namespace-display` | always in full | yes | COVERAGE-059 |
  | `code-coverage.show-toolbar` | on | yes | COVERAGE-052 |
  | `code-coverage.columns` | the order and widths of COVERAGE-053 | yes | COVERAGE-053 |
  | `code-coverage.cyclomatic-complexity-limit` | 30 | yes | COVERAGE-071 |
  | `code-coverage.crap-score-limit` | 15 | yes | COVERAGE-071 |
  | `code-coverage.npath-complexity-limit` | 200 | yes | COVERAGE-071 |
  | `code-coverage.results-folder` | empty | yes | COVERAGE-081 |
  | `code-coverage.collector-folder` | empty | **user only**: it decides which program runs | COVERAGE-111 |

  The options of the captured page that get no setting, each with the reason, are in the pages' spec.
- **COVERAGE-111** (stage 3) — **An own collector.** `code-coverage.collector-folder` names a folder with another
  version of the collector than the one Rustide brings (capture: empty; public documentation). A folder without a usable
  one is refused as wrong input. Only the user can set it, on the page or in the settings file; a solution cannot
  (COVERAGE-065).

### Automation

- **COVERAGE-120** (stage 1) — **State `code-coverage.results`**, a long state (LONGSTATE-001) whose list is the classes
  with the numbers of COVERAGE-053, their assembly, namespace and files, and whether a file changed since. Other fields:
  whether coverage is on, whether a run is going on, when the last one was, how many tests it had, why it gave no
  coverage, the summary, and what the window shows: view, grouping, filter, order and how many classes are hidden.
  A class with a file whose text is closed to an agent is neither listed nor in any number that the agent gets
  (decision, 2026-12-30), and neither are its methods in the other states of this spec. A file is closed too when its path
  leads through a link to a place that is closed to the agent. What is folded at first, the levels of namespaces and the
  assemblies to choose from are worked out for an agent from the classes that it may see, and a command that names
  anything else answers it as for something that is not there (decision, 2026-12-30).
- **COVERAGE-121** (stage 1) — **State `code-coverage.file`**, a long state with a file's `path`, that of the active
  document or the one chosen with `code-coverage.choose-file` (decision, 2026-12-30: a state is read without
  arguments): its coverable lines as
  the document has them now, each with its number, kind, how often it ran, and its branches taken and in total. It works
  for files that are not open (AGENTS.md rule 61). An agent gets the path only of a file that is open to it. For a closed
  one it gets the same as for a file without results, in every field, and no path (decision, 2026-12-30). From stage 5, `code-coverage.risk-hotspots`, a long state too, lists
  the methods of COVERAGE-070. The state `code-coverage.window` has what the window shows: its toolbar, its views and
  which is chosen, the controls above the table, and the rows on the screen.
- **COVERAGE-122** (stage 1) — **Commands**: besides those of COVERAGE-052, `code-coverage.choose-file` with
  an optional `path` for the state of COVERAGE-121 (stage 1), and `code-coverage.set-view`,
  `code-coverage.group-by`, `code-coverage.filter`, `code-coverage.sort`, `code-coverage.collapse-all`,
  `code-coverage.expand-all`, `code-coverage.open-class` and `code-coverage.open-method`, each with the stage of its
  part, and `view.code-coverage` (AGENTS.md rule 22). For what the mouse and the keys do there are also
  `code-coverage.select-row`, `code-coverage.toggle-group`, `code-coverage.move-column` and
  `code-coverage.set-column-width`, and for the hotspots `code-coverage.select-hotspot`,
  `code-coverage.choose-hotspots-assembly`, `code-coverage.set-hotspots-count` and `code-coverage.filter-hotspots`. A row
  is named by its assembly and its class or namespace, as the states write them.
- **COVERAGE-123** (stage 1) — **Permissions for agents** (ADR 0006; decision). Taking coverage has no command of its
  own: it is part of running tests, and that needs **Run Programs**.

  | Commands | For an agent |
  |---|---|
  | running tests, in the Test Explorer's spec | Run Programs |
  | `code-coverage.clear`: the results cannot be brought back without running the tests | Discard Unsaved Work |
  | all others of this spec, and reading the states | harmless; files outside the allowed folders are not opened (BUILDBASE-053), so an agent does not open the files of COVERAGE-080, which lie outside the solution, and reads the states instead. The folder of those files is closed to agents, so that an agent does not read them either when a person has opened them (decision, 2026-12-30) |

## What the Test Explorer has to deliver

Needs only; how the Test Explorer looks and works is for its own spec. The number in brackets is the first stage that
needs it.

1. (1) Say that a run starts, before any test process does, with the test projects, their target frameworks and the
   number of tests, and wait shortly for other features that want to take part.
2. (1) Let a feature add something to the run, such as a collector and its settings, without changing files of the
   project, for both ways .NET runs tests: the older test host (VSTest) and the newer Microsoft.Testing.Platform.
3. (1) Say how the run ended: completed, cancelled or broken off, with the number of failed tests, after all its
   processes have ended, and hand over the files that the collectors left.
4. (1) Say which build was tested, so that results can be matched with the sources (COVERAGE-012), and start no further
   build or run before the feature has put the build output back (COVERAGE-011).
5. (1) Give each run a number, and cancel the feature's work with the run.
6. (2) A command that shows its window, for the link of COVERAGE-050.
7. (3) Say which `.runsettings` file a project uses.

It does not need to know anything about coverage (AGENTS.md rule 60).

## Collectors

How coverage is collected is the implementer's choice, recorded in an architecture decision record if it is hard to
reverse: it is Coverlet, as ADR 0010 says (2026-12-30). What the public documentation offers for .NET, as of 2026-12-18; a tool that Rustide brings along must have a
license of AGENTS.md rule 31:

| Tool | License | Windows | Linux | macOS | Notes |
|---|---|---|---|---|---|
| [Coverlet](https://github.com/coverlet-coverage/coverlet) | MIT | yes | yes | yes | .NET 8 and later, on Windows also .NET Framework 4.7.2 and later; only SDK-style projects. Takes part in a test run, for both ways of running tests, through different packages. Writes Cobertura and other formats |
| [AltCover](https://github.com/SteveGilham/altcover) | MIT | yes | yes | yes | .NET, .NET Framework and Mono; changes the assemblies before the run |
| [OpenCover](https://github.com/OpenCover/opencover) | a text of its own with the terms of the MIT license; what it uses has other licenses | yes | no | no | archived, no change since 2021; mainly .NET Framework |
| [Microsoft's collectors](https://github.com/microsoft/codecoverage): `dotnet-coverage` and packages for both ways of running tests | closed source; one package is marked MIT, the others have terms of their own | yes | yes | yes | **not open source**; named because the captured options select it. Not to be brought along without the operator's approval |
| [ReportGenerator](https://github.com/danielpalme/ReportGenerator) | Apache-2.0 | yes | yes | yes | not a collector: combines results and works out the measures of COVERAGE-071. Optional; some of its functions are only for sponsors |

Recommended start: Coverlet. It is open source, works on all three systems and gives results in the same run
(COVERAGE-002). Whether it can join a run without a package in the project (COVERAGE-010) has to be tried first: the
extension does so for the older test host; for the newer platform the documentation only describes adding a package.

## Icons

Rustide draws its own (AGENTS.md rule 16). All are 16 px.

| Glyph | Seen, for metaphor and color only | Rustide's drawing |
|---|---|---|
| Open Results File | light gray lines of different lengths | our own page with a bar, partly green and partly red |
| Open Risk Hotspots File | a red flame outline | our own warning triangle over a branching line |
| Toggle Coverage Marks | no icon | three lines of code with a green, an orange and a red bar before them |
| Clear Coverage Results | an icon in the Tools menu, not described further | the same lines without bars and a small red cross, as in Clear All of Output |
| Code Coverage (View menu, tab) | not seen | our own shield outline with a half-filled bar |

## Measurements

From the published pictures, taken at an unknown scale in the Dark theme. The values of Rustide's Dark theme are in
[../theme/dark.md](../theme/dark.md), THEMEDARK-260 to THEMEDARK-262.

| Item | Value in the pictures | In Rustide | How measured |
|---|---|---|---|
| Covered | #108718 | the same | pixel of the margin bar |
| Partially covered | #FFA500 | the same | pixel of the margin bar |
| Uncovered | #FF0000 | the red of other signs | pixel of the margin bar |
| Changed | #A52A2A | a lighter brown, easier to tell from uncovered | pixel of the margin bar |
| New | #FFFF00 | violet, easier to tell from partially covered and from the change marks (THEMEDARK-059, THEMEDARK-291) | pixel of the margin bar |
| Not included | #FFB6C1 | gray | pixel of the scroll bar mark |
| Fill of lines | about the same colors, a little transparent | Rustide's colors at 25% | pixels of the fill; the 25% is a decision |
| Margin bar | 4 px wide, in the middle of a margin about 25 px wide | 4 px wide, the same place in the 17 px margin | pixel run |
| Scroll bar mark | 7 px wide, about as high | 5 × 3 px | pixel run; the size is a decision |
| Row of the table | 27 px high (observed 2026-12-30) | the same | pixel run |
| Bar of a share | 150 × 13 px (observed 2026-12-30) | the same; narrower when its column is | pixel run |

Not everyone can tell red from green: the tooltip, the window and the state always give the kind in words.

## Edge cases

- **No test project in the solution**: the window keeps its first text (COVERAGE-050).
- **A test project for several target frameworks**: their results are combined as in COVERAGE-005.
- **A line with code of several members**: it is covered if all of it ran, uncovered if none of it did, and otherwise
  partially covered.
- **A project that is not SDK-style**, as old ones for the .NET Framework: gives no coverage, and the window names it
  (decision, operator asked, open question 3).
- **Tests that start other programs**: what runs in those does not count, unless the collector can do it (decision).
- **A linked file that belongs to two projects**: its lines have the better of both results in the editor, and each
  project has its own numbers.
- **A file that was deleted or renamed since the run**: renaming in Rustide takes the results along; otherwise the class
  stays in the list, which says that its file is missing.
- **Optimized builds**: lines that the compiler merged may look uncovered; the window says when the assemblies were
  built with optimization.

## Out of scope

- Opening results files that were made elsewhere (decision, operator asked, open question 1).
- Coverage while typing, without a run.
- Comparing two runs, a history, and showing which test covers a line.
- Letting a run or a build fail below a limit.
- A report as a web page. The Cobertura file can be given to tools that make one.
- Languages other than those of .NET. States, marks and the window do not name .NET, so a later language can bring its
  own collector.
- Coverage of a program that is run or debugged without tests.
- A command for tests of a framework that the product's test window did not show, which the extension starts itself. In
  Rustide the Test Explorer should run all tests.

## Open questions

Answered on 2026-12-19: the operator agrees with all defaults. To question 2 they had no change to report, so the
default holds there too, and no capture is needed.

1. Should Rustide also open a results file made elsewhere, such as by a build server or a command in the terminal? The
   extension has no such thing, but the marks and the window could then be built before the Test Explorer. Default: not
   planned.
2. The captured page has eight pairs of lists for what is included and excluded, and two single ones, most of them for
   one collector only. Is one pair with kinds enough? Default: yes (COVERAGE-062). If you changed the two lists that
   were not opened, please capture them.
3. Do you need coverage for old projects that are not SDK-style? It would take a second collector, on Windows only.
   Default: no.
4. Should the results of the last run come back when a solution is opened again? Default: no (COVERAGE-009).
5. In which menu should the two rows be? Default: the Test menu. The extension uses Tools, where extensions usually put
   their rows (COVERAGE-055).
6. Are the colors good (Measurements)? Default: yes; green, orange and red nearly as in the pictures, the three others
   ours.
7. How do the window and the marks of the extension behave (COVERAGE-050 to COVERAGE-059, COVERAGE-070 to COVERAGE-072)?
   **Observed 2026-12-30** (the extension as the operator has it set up, in a window of 1920 × 1040 px at 100% display
   scale, dark theme, editor zoom 99%; a sample of our own with two libraries and an xunit project; captures in
   `plan/inspiration/observer-2026-12-30-afternoon/`):
   - **Before anything was shown:** the window was opened for the first time after three runs, and it was empty: no
     table, zeros in the Summary, a blank log (2026-12-30-14-35-43.png, 2026-12-30-14-35-50.png). The marks in the
     editor were there all the same. It filled with the next run.
   - **Toolbar:** three buttons without text: the results file, the file of risk hotspots, and one that collects from
     tests of another framework. Each has a tooltip of two words. The first two are dimmed while a run goes on. The
     first opens the combined results as an XML document in the Cobertura format in a tab (2026-12-30-14-39-12.png). No
     button toggles or clears the marks.
   - **Views:** tabs "Coverage", "Summary", "Risk Hotspots" and "Coverage Log" (the last is in no requirement). The tab
     of the log has a " *" behind its name while there are new lines nobody has looked at. The scroll place is shared by
     all views, so a view can come up scrolled down.
   - **Table** (2026-12-30-14-36-35.png): "Name", "Covered", "Uncovered", "Coverable", "Total", the share with the bar
     "Line coverage", then "Covered", "Total" and the share with the bar "Branch coverage". Each heading has a small
     arrow, colored for the column that sorts. Rows are 27 px high, bars 150 × 13 px, green from the left and red for
     the rest. Shares are cut to one decimal and not rounded: 7 of 8 is 87.5%, 26 of 30 is 86.6%. Where there are no
     branches the share is empty and the bar gray. The test project is in the table like the others. The row under the
     pointer turns white.
   - **Sorting:** a first click on a heading sorts upwards, a second one downwards; it sorts the groups and the classes
     in each group (2026-12-30-14-37-01.png, 2026-12-30-14-37-03.png). At first it is by name, upwards.
   - **Grouping** is a slider with the name of the step above it: "No grouping" (one group "All"), "By assembly" (at
     first), then "By namespace, Level: 1", 2 and 3, as many as the longest namespace has parts. With namespaces the
     assembly stays the outer group and the namespace is a second one inside it, cut to so many parts. Left and Right
     move it by one step (2026-12-30-14-36-39.png to 2026-12-30-14-36-44.png).
   - **Folding:** a minus or a plus before the group's name; "Collapse all" and "Expand all" are links. At first the
     first group was unfolded and the second folded.
   - **Filter** narrows while one types, ignoring case, to classes whose name contains the text. Groups without any are
     gone; the numbers of the others stay those of the whole group (2026-12-30-14-37-06.png). A cross at the end of the
     box empties it.
   - **Headings** scroll away with the rows.
   - **One click on a class** opens its file in the editor. A file that is not open yet shows with the caret in line 1,
     an open one with the caret where it was; neither goes to the class. The coverage window stays out
     (2026-12-30-14-39-04.png). A click on a group's name was not tried.
   - **Summary** (2026-12-30-14-37-30.png): two columns with assemblies, classes, files, covered, uncovered, coverable
     and total lines, line coverage as "22.1% (63 of 284)", covered and total branches, branch coverage in the same way.
     It says nothing of the time of the run or the number of tests.
   - **Risk Hotspots** without any: one line that says so, then the three limits 30, 15 and 200 with their names
     (2026-12-30-14-37-51.png). The table with entries was not seen.
   - **Log:** lines with date and time, the newest at the top: the start, the kind of collector, the two reports and how
     long each took, and a link to the full text in the Output window. A button "Clear" stands there while it is empty
     (2026-12-30-14-37-34.png, 2026-12-30-14-35-53.png).
   - **Marks in the margin** at the left edge of the editor, which is 17 px wide (#333333): a bar 3 px wide, 8 px from
     the margin's left edge, for each line, as high as the line less 1 px, so that lines stay apart. Green is covered,
     orange partly covered, red not covered (2026-12-30-14-45-07.png). A line without code has none. The text has no
     fill. The bars have no tooltip.
   - **Marks on the scroll bar:** 5 px wide in the middle of the bar, which is 19 px wide, at least 6 px high; neighbors
     of one color grow together, and other colors begin after 1 px. The same three colors.
   - **An edit:** a changed line keeps its mark, saved or not. A new line has none, so the bar has a gap there, and
     those below move with their lines (2026-12-30-14-32-19.png). There is no color for changed or new lines with these
     settings. The next run marks everything anew.
   - **A run of a single test** replaces everything: what only the other tests had covered turned red
     (2026-12-30-14-31-52.png).
   Differs from COVERAGE-054 (the numbers of the groups under a filter), COVERAGE-053 (headings stay in view),
   COVERAGE-056 (one click, and not at the class) and COVERAGE-052 (the third button). The margin bar is 3 px wide here,
   4 px in the published pictures.
   Seen later, 2026-12-30: a file that was closed, changed on the disk after the run and opened again had no marks any
   more.
