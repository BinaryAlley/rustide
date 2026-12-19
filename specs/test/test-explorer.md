# Test Explorer

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-19, on a small solution of our own with nine xUnit tests
Sources: https://learn.microsoft.com/en-us/visualstudio/test/run-unit-tests-with-test-explorer (page dated
2026-12-11: grouping, columns, search, playlists, sounds); operator-provided captures of the options pages
([../options/pages/test.md](../options/pages/test.md))

## Summary

Test Explorer lists every unit test of the solution, runs the chosen ones and shows which passed, which failed and why.
Users keep it open while they write code: they run all tests after a change, look at the failed ones, go to the code,
and run only those again. The editor shows the last result of each test above its method.

Requirements are marked **observed**, **public documentation**, **inferred** or **decision** (Rustide's own choice).
Examples use the solution `Shop` with the test project `Shop.Tests`.

## Stages

Each stage is useful alone, after the ones before it.

| Stage | Name | What the user can do after it |
|---|---|---|
| 1 | Run | see the tests as a tree, run all or some, cancel, read the results and go to the code |
| 2 | Narrow down | filter by result, search, sort, choose the grouping and the columns |
| 3 | In the editor | see results above test methods and tested methods, find tests while typing |
| 4 | Repeat | repeat the last run, run until a failure, playlists, run settings, sounds |
| D | Debug | debug tests; needs the debugger |

## Words

- **Test**: one case that can be run. A method with several sets of arguments gives one test for each set.
- **Group**: a row that holds tests, such as a project, a namespace, a class, or a method with several cases.
- **State**: passed, failed, skipped or not run.
- **Outdated**: a result of an earlier run whose project has been built again since.

## Requirements

### The window

- **TESTEXP-001** (stage 1) — A tool window titled "Test Explorer", opened with View > Test Explorer, Test > Test
  Explorer and Ctrl+E, T (observed). From top to bottom: the title bar, a toolbar, a status line, and below them two
  parts side by side: the list at the left and the details at the right, with a border between them that can be dragged
  (observed; dragging inferred). In a window narrower than about 700 px the details are below the list (inferred, open
  question 1).
- **TESTEXP-002** (stage 1, or the stage in the table) — **Toolbar**, left to right (observed). The tooltip is the
  name, with the shortcut in parentheses. "|" marks a separator after the row:

  | Button | Icon | Shortcut | Stage |
  |---|---|---|---|
  | Run All Tests In View | two green triangles, the first an outline | Ctrl+R, V | 1 |
  | Run, with a menu (TESTEXP-030) | green triangle | Ctrl+R, T | 1 |
  | Repeat Last Run | a round arrow around a triangle | Ctrl+R, L | 4 |
  | Run Failed Tests \| | a small green triangle and a gray disc with a cross | Ctrl+R, F | 1 |
  | Clear All Filters \| | a filter list with a red mark | Ctrl+D, Ctrl+F | 2 |
  | the counters \| (TESTEXP-040) | flask, green, red, yellow and blue glyph with a number | | 1, filtering 2 |
  | Open Playlist File, with a menu | a list with a flask | | 4 |
  | Group By | lines joined by a bracket | | 2 |
  | Expand All | two arrows pointing down | | 1 |
  | Collapse All | two arrows pointing up | | 1 |
  | Options, with a menu (TESTEXP-070) | gear | | 2 |

  At the right end of the toolbar is the search box, 246 px wide, with the hint "Search (Ctrl+I)" (observed).
- **TESTEXP-003** (stage 1) — **While tests run**, the first button is a red square, "Cancel", and the other run buttons
  are disabled (observed). It appears when the build is done; while the build runs, the run can be cancelled too
  (decision; the product shows the button only afterwards).
- **TESTEXP-004** (stage 1) — **The status line** says what is going on, in our own words (observed, for what is said
  and when):

  | When | Example |
  |---|---|
  | nothing has run yet | "Ready" |
  | the build before a run | "Waiting for the build to finish" |
  | finding tests | "Looking for tests: 8 found" |
  | running | "Running tests: 6 of 8 finished" |
  | finished | "Finished: 8 tests in 4.3 s (5 passed, 2 failed, 1 skipped)" |
  | cancelled | "Cancelled: 2 of 8 tests finished" |
  | the build failed | "No tests were run, because the build failed. See the Error List." |

  In between, the product shows lines the test framework writes; Rustide does not (decision). At the right end stand the
  numbers of warnings and errors of the run, "1 Warning" and "2 Errors", with the glyphs of the Error List; a click
  opens the Output window at the tests' output (observed for the numbers; the target is inferred from the tooltip).
- **TESTEXP-005** (stage 1) — **Progress line**: while building, finding or running, a 2 px line runs along the lower
  edge of the status line. With a known number of tests it grows from the left; before that a piece of it moves from
  left to right (observed; which of the two when is inferred).

### Finding tests

- **TESTEXP-010** (stage 1) — After a solution is opened and after each build, the tests of all test projects are found
  without running them, in the background. The list fills as they are found (observed: there without any build).
- **TESTEXP-011** (stage 1) — **How.** A test project is one that the test platform of .NET can run, whatever the
  framework. Rustide talks to both ways .NET runs tests, as [code-coverage.md](code-coverage.md) lists them (decision).
- **TESTEXP-012** (stage 3) — **From the source.** Test methods of C# are found while the user types, without saving or
  building. A new one appears within a few seconds as not run, a deleted one goes away (observed for a new one). The
  option "Discover tests in real time from C# and Visual Basic .NET source files" (OPTTEST-001) switches it off.
- **TESTEXP-013** (stage 1) — **No tests**: the list says so in one sentence and what to do: add a test project or build
  (decision).
- **TESTEXP-014** (stage 1) — **No solution open**: the list is empty, the run buttons are disabled (inferred).

### The list

- **TESTEXP-020** (stage 1) — **Tree.** By default the tests are grouped by project, namespace and class (observed;
  public documentation). A method with several cases is one more group (observed). Groups and tests are sorted by name
  (observed). A row is 20 px tall: an arrow to fold a group, the state's glyph, and the name, 10 px further in for each
  level (observed). A group's name is followed by its number of tests in parentheses, such as "ScoreTests (6)"
  (observed). A test's name is its method's name; a case adds its arguments (observed).
- **TESTEXP-021** (stage 1) — **Columns**: Test, Duration, Traits and Error Message, with a heading row (observed).
  A name or message too long for its column ends with "..."; a tooltip shows the whole text (observed for names).
- **TESTEXP-022** (stage 1) — **Duration** is written as "< 1 ms", "737 ms" or "4.7 sec", at the right of its column
  (observed). A group shows the sum of its tests (observed). Empty while not run. A test of at least 1 s is shown in the
  color of a warning (observed for 4 s; the limit is inferred).
- **TESTEXP-023** (stage 1) — **Error Message** shows the first line of the message of a failed test, or the reason of a
  skipped one (observed). Groups show none.
- **TESTEXP-024** (stage 1) — **Glyphs of the states** (observed):

  | State | Glyph | Text |
  |---|---|---|
  | passed | green disc with a check mark | near-white |
  | failed | red disc with a cross | near-white |
  | skipped | yellow triangle with an exclamation mark | near-white |
  | not run | blue outlined diamond with an exclamation mark | dark gray |
  | waiting in a run | light gray clock | dark gray |
  | running | a turning ring of dots | dark gray |
  | outdated | the outline of the state's glyph, without its fill | dark gray |

  A group shows the state of its worst test: failed before not run, skipped and passed (observed for failed; the rest
  inferred). While one of its tests waits or runs, it shows the clock or the ring (observed).
- **TESTEXP-025** (stage 1) — **Outdated results.** When a run has built a project again, the results of its tests that
  are not from this run are drawn as outdated, and stay so after the run (observed). Editing alone does not make results
  outdated (observed). They keep their state, and filters treat them like others (inferred).
- **TESTEXP-026** (stage 1) — Selection, keyboard and folding are as in the Solution Explorer tree
  ([../solution-explorer/tree.md](../solution-explorer/tree.md)) (inferred). Several rows can be selected with Ctrl and
  Shift (inferred). Ctrl+Right Arrow and Ctrl+Left Arrow expand and collapse a group with all groups in it (observed as
  menu shortcuts). Rows keep being folded or unfolded through a run (observed).
- **TESTEXP-027** (stage 1) — A double click on a test, Enter or F12 opens its source with the caret on the method's
  line (observed for the double click; F12 public documentation), in the preview tab (observed). On a group it folds or
  unfolds (inferred).

### Running

- **TESTEXP-030** (stage 1, or the stage in the table) — **The Run menu** (observed; separators as "—"):

  | Row | Shortcut | Runs | Stage |
  |---|---|---|---|
  | Run | Ctrl+R, T | the selected tests and the tests of the selected groups | 1 |
  | Run All Tests In View | Ctrl+R, V | all tests that the filters show | 1 |
  | Run Failed Tests | Ctrl+R, F | all shown tests whose state is failed | 1 |
  | Run Not Run Tests | Ctrl+R, N | all shown tests that are not run | 1 |
  | Run Passed Tests | Ctrl+R, P | all shown tests that passed | 1 |
  | Repeat Last Run | Ctrl+R, L | the same tests as last time | 4 |
  | Run Until Failure | Ctrl+R, U | the selected tests again and again until one fails, or as often as the option says | 4 |
  | — | | | |
  | Debug | Ctrl+R, Ctrl+T | as Run, under the debugger | D |
  | Debug All Tests In View | Ctrl+R, Ctrl+V | as Run All Tests In View, under the debugger | D |
  | Debug Last Run | Ctrl+R, D | as Repeat Last Run, under the debugger | D |
  | — | | | |
  | Clear Test Results | Del | makes the selected tests not run | 1 |
  | Clear All Test Results In View | Shift+Del | makes all shown tests not run | 1 |

  The rows of the product's coding assistant are left out (decision).
- **TESTEXP-031** (stage 1) — **Ctrl+R, T in the editor** runs the test at the caret, all tests of the class when the
  caret is in no method, and all of the file outside of a class (public documentation in part; inferred).
- **TESTEXP-032** (stage 1) — **What a run does**, in this order (observed): changed documents are saved and the chosen
  tests' projects are built as [../build/building.md](../build/building.md) says; the tests are found again; they run.
  If the build fails, nothing runs, all results stay as they were, the Error List opens and both the status line and the
  status bar say so (observed).
- **TESTEXP-033** (stage 1) — **Results appear as they arrive**: each test's row, the groups above it, the counters, the
  details and the status line (observed). The window stays usable meanwhile (AGENTS.md rule 24).
- **TESTEXP-034** (stage 1) — **Cancel** stops the test processes at once (observed: within 1.5 s). Tests that finished
  keep their new result; the others get their earlier one back, as outdated (observed). Cancelling while tests are still
  being found leaves all results as they were (observed).
- **TESTEXP-035** (stage 1) — **One run at a time.** While one is going on, the commands that start another are disabled
  (observed). Building by command is disabled too, since it would replace the files the tests run from (decision).
- **TESTEXP-036** (stage 1) — **A test process that ends by itself or hangs** does not harm Rustide: the tests not yet
  finished are shown as failed with a message that says the process ended, and Cancel always works (decision).
- **TESTEXP-037** (stage 1) — The run's whole output goes to the Output window as an output named "Tests" (OUTPUT-010;
  decision).

### Filtering, searching, sorting and grouping

- **TESTEXP-040** (stage 1; clicking stage 2) — **Counters** show the number of all, passed, failed, skipped and not run
  tests (observed). Those for skipped and not run are shown only while there are any; the others always (observed). The
  tooltip says the number and the state, and "Shift+click to toggle" (observed).
- **TESTEXP-041** (stage 2) — A click on a state's counter shows only its tests; Shift and click takes a state out or
  puts it back; a click on the first counter shows all (observed; the last inferred). The counters of the states shown
  have a frame in the accent color (observed). With a filter each counter shows how many of its tests are in view:
  "2/8", "0/5" (observed). Groups hold and count only the shown tests; groups without any are not shown (observed).
- **TESTEXP-042** (stage 2) — **Clear All Filters** is enabled and framed while any filter or search is on, and removes
  them all (observed).
- **TESTEXP-043** (stage 2) — **Search** filters while one types, after a short pause (observed). A test is shown when
  its name contains the text, whatever the case (observed). Esc empties the box (observed). While the box has the focus,
  a list below it offers the last searches and, under "Add a search filter", State, Traits, Error Message, Environment,
  Fully Qualified Name, Project, Target Framework, Namespace and Class (observed). Choosing one puts it into the box, as
  in `State:"Failed"` (public documentation).
- **TESTEXP-044** (stage 2) — **Filters in the text**: several are all required; `-` before one leaves its tests out,
  `=` before a text asks for exactly that text (public documentation).
- **TESTEXP-045** (stage 2) — **Sorting.** A click on a heading sorts the rows within each group: upwards, downwards,
  and with the third click by name again (observed). The heading shows an arrow (observed). Shift and click adds a
  second heading (public documentation).
- **TESTEXP-046** (stage 2) — **A filter on a column.** The heading under the pointer and the sorted one have a filter
  button that opens a list of the column's values with check boxes (observed for the button; the rest public
  documentation).
- **TESTEXP-047** (stage 2) — **Group By** opens a small window (observed). Its first line says the present grouping.
  The first list has ready-made ones: Project, Namespace, Class (the default); Project, Class; Project, Class, State;
  Project, Class, Duration; State; Traits. The second list has the single levels: Project, Namespace, Class, State,
  Duration, Target Framework, Traits, Environment. Each is added or removed by a click and shows its place in the order,
  such as "Class (3)". The groups of Duration are Fast, Medium and Slow (public documentation).
- **TESTEXP-048** (stage 2) — **Choosing columns**: a right click on the headings, and Columns in the menu of Options,
  list all columns with check marks: Project, Namespace, Class, State, Duration, Target Framework, Traits, Error
  Message, Stack Trace, Environment, Fully Qualified Name (observed). Test cannot be hidden. Headings can be dragged to
  another place (public documentation).

### Details

- **TESTEXP-050** (stage 1) — The details show the selected row and follow the selection at once. At the top are the
  buttons Run and Debug for it (observed; Debug is stage D). Text can be selected and copied (inferred).
- **TESTEXP-051** (stage 1) — **For a test** (observed): the heading "Test Detail Summary"; the state's glyph and the
  full name; "Source:" with the file as a link and the line; "Duration:"; then, only those that exist, each foldable:
  "Message:", "Stack Trace:" and "Standard Output:", in the editor's font. Texts of the test framework are shown
  unchanged.
- **TESTEXP-052** (stage 1) — **Stack trace**: entries in files of the solution are red links with the line and open the
  file there; others are plain text (observed; opening inferred). Parts inside the test framework are left out
  (observed).
- **TESTEXP-053** (stage 1) — **For a group** (observed): the heading "Group Summary", its name, "Tests in group:" with
  the number, "Total Duration:", and under "Outcomes" one line with glyph and number for each state that occurs.
- **TESTEXP-054** (stage 2) — The menu row "Wrap Text in Summary Pane" wraps long lines; off by default (observed for
  the row; the default is inferred, since the operator may have chosen it).

### Context menu

- **TESTEXP-060** (stage 1, or as in TESTEXP-030) — The context menu of a row (observed): Run, Debug, Run Until Failure,
  Clear Test Results; Add to Playlist ▸ (stage 4; "New Playlist" and the open ones); for a group Expand (Ctrl+Right
  Arrow) and Collapse (Ctrl+Left Arrow); Open Test Log (Ctrl+L, stage 4); Go To Test (F12). The last two are disabled
  for a group (observed). The product's rows for a work item system and its assistant are left out (decision).

### Options

- **TESTEXP-070** (stage 2, or the stage in the table) — The menu of Options (observed), each row a setting that is kept
  over a restart (ADR 0004):

  | Row | Choices | Default | Stage |
  |---|---|---|---|
  | Configure Run Settings ▸ | Auto Detect runsettings Files (on or off), Select Solution Wide runsettings File | on | 4 |
  | Run Tests After Build | on, off | off | 4 |
  | Processor Architecture for AnyCPU Projects ▸ | Auto, x86, x64, ARM64 | Auto | 4 |
  | Run Tests In Parallel | on, off | off | 4 |
  | Play a Sound When Tests Finish Running (Ctrl+R, S) | on, off | off | 4 |
  | Columns ▸ | TESTEXP-048 | TESTEXP-021 | 2 |
  | Wrap Text in Summary Pane | on, off | off | 2 |
  | Options... | opens Test > General of the options window | | 2 |

  The product also has Configure Remote Test Environments, which Rustide leaves out until it has such a feature
  (decision). Values seen may be the operator's own choices. The settings of the options window are OPTTEST-001; that
  page and this menu change the same settings.
- **TESTEXP-071** (stage 1) — **The Test menu** (observed): Run All Tests (Ctrl+R, A), Repeat Last Run (Ctrl+R, L),
  Debug All Tests (Ctrl+R, Ctrl+A), Debug Last Run (Ctrl+R, D), Clear All Test Results (Ctrl+R, Del); then Configure Run
  Settings ▸, Processor Architecture for AnyCPU Projects ▸ and Play a Sound When Tests Finish Running; then Test
  Explorer; then Options.... Run All Tests runs all tests of the solution, whatever the filters show (inferred from the
  name).

### In the editor

- **TESTEXP-080** (stage 3) — **Above a test method**, in the line of the reference hints, stands the glyph of its state
  before the number of references, with "|" between them (observed). For a method with several cases it is the state of
  the worst (observed).
- **TESTEXP-081** (stage 3) — **Above a method that tests call**, after the number of references, stand a glyph and the
  number of its passing tests, such as "1/2 passing" (observed).
- **TESTEXP-082** (stage 3) — **A click on the glyph** opens a small window above it (observed). For a test: state, full
  name, duration and the message, with the links Run, Debug and Show in Test Explorer. For a tested method: a list of
  its tests with state, name and duration, failed ones first, with the links Run All and Debug All, and Run and Debug
  for the row chosen in it. Esc closes it.

### Playlists

- **TESTEXP-090** (stage 4) — A playlist is a chosen set of tests, opened in a tab of its own and stored as a file with
  the extension `.playlist`, an XML format (public documentation). Add to Playlist > New Playlist makes one from the
  selection. Details are left to the round of stage 4 (open question 3).

### Other features

- **TESTEXP-100** (stage 1) — Test Explorer offers what [code-coverage.md](code-coverage.md) lists under "What the Test
  Explorer has to deliver", through extension points that name no feature (AGENTS.md rules 57 and 60).

### Automation

- **TESTEXP-110** (stage 1) — Every command works headless and through MCP (AGENTS.md rules 22, 61 and 62). Running
  takes a list of full names, a search text or nothing, and reports each result as it arrives. Reading any state,
  selecting, filtering, cancelling and clearing results are harmless.
- **TESTEXP-111** (stage 1) — **Permission**: whatever builds or runs tests needs **Run Programs** (ADR 0006,
  BUILDBASE-054).
- **TESTEXP-112** (stage 1) — **State**: the tests with state, whether outdated, duration, message, file and line, as a
  long state ([../shell/reading-long-state.md](../shell/reading-long-state.md)); the counters; the run going on and how
  far it is; filters, search, grouping, sorting, columns and selection; and the details of any test by its name.

## Measurements

Sizes are screen pixels at 100%, measured on captures. Colors are in [../theme/dark.md](../theme/dark.md) (THEMEDARK-305
to THEMEDARK-307).

| Item | Value | How measured |
|---|---|---|
| Toolbar | buttons 22 px wide, row from y 24 to 48 of the window | capture |
| Counter | 37 px wide, 24 px tall; 48 px with "0/5" | capture |
| Status line | 22 px | capture |
| Heading row | 22 px | capture |
| Row | 20 px, 10 px further in for each level | row pitch |
| Glyph | 14 px | pixel extents |
| Columns in a list 524 px wide | Test 306, Duration 75, Traits 50, Error Message 72 px | capture |
| Progress line | 2 px; the moving piece is about 380 px of 1534 | capture |
| Group By window | 250 × 380 px, rows 24 px | capture |
| Window above a test method | 700 px wide | capture |
| New test method until it is listed | under 6 s | stopwatch, other programs were busy |

## Edge cases

- **Two tests with the same full name** in two target frameworks are two tests, grouped by framework (inferred).
- **100,000 tests**: the list opens and filters without a visible wait; only the rows in view are drawn (AGENTS.md rule
  46; not an observation).
- **A test is renamed** while results are shown: the old one goes, the new one is not run (inferred).
- **The solution is closed during a run**: the run is cancelled first (decision).
- **A case whose arguments contain line breaks or are very long**: one line, cut off with "..." (inferred).

## Out of scope

- Code coverage ([code-coverage.md](code-coverage.md)), profiling, and running tests on other computers.
- Debugging itself.
- Finding tests in languages other than C# while typing.
- Work item systems and coding assistants.

## Open questions

1. How does the window look when it is narrow, as when docked below Solution Explorer? The operator's is wide and
   floats.
2. Does Run in the product run hidden tests of a selected group when a filter is on? Default: no, only those shown.
3. Please try a playlist: make one, change it, save it and open it again.
4. What does the product do with a run while a build started by the user is going on?
