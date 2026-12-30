# Test Explorer

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-19, on a small solution of our own with nine xUnit tests; revised 2026-12-22 from
captures the operator made that day of a solution of the operator's own with 31,641 tests
Sources: https://learn.microsoft.com/en-us/visualstudio/test/run-unit-tests-with-test-explorer (page dated
2026-12-11: grouping, columns, search, playlists, sounds); operator-provided captures of the options pages
([../options/pages/test.md](../options/pages/test.md)); the operator's captures of 2026-12-22, named by their file name
at each requirement they changed (not kept in the repository; no name of the captured solution is used here)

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
| 1 | Run | see the tests as a tree, run all or some, run the same again, cancel, read the results and go to the code |
| 2 | Narrow down | filter by result, search, sort, choose the grouping and the columns |
| 3 | In the editor | see results above test methods and tested methods, find tests while typing |
| 4 | Repeat | run until a failure, playlists, run settings, sounds, results of the last session |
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
  (observed; dragging inferred). The list takes about half of the width, 52% in a window 1,542 px wide, and has its own
  scroll bar at its right (observed, operator's capture of 2026-12-22, 2026-12-22-15-28-36.png). In a window narrower
  than about 700 px the details are below the list (inferred, open question 1). The window is closed until it is
  opened for the first time, and then stands below the documents, with the Output window (decision).
- **TESTEXP-002** (stage 1, or the stage in the table) — **Toolbar**, left to right (observed). The tooltip is the
  name, with the shortcut in parentheses (observed, operator's captures of 2026-12-22, 2026-12-22-15-29-01.png to
  2026-12-22-15-35-30.png; the product's tooltip of Clear All Filters is a sentence, Rustide's is the name like the
  others, decision). "|" marks a separator after the row:

  | Button | Icon | Shortcut | Stage |
  |---|---|---|---|
  | Run All Tests In View | two green triangles, the first an outline | Ctrl+R, V | 1 |
  | Run, with a menu (TESTEXP-030) | green triangle | Ctrl+R, T | 1 |
  | Repeat Last Run | a round arrow around a triangle | Ctrl+R, L | 1 |
  | Run Failed Tests \| | a small green triangle and a gray disc with a cross | Ctrl+R, F | 1 |
  | Clear All Filters \| | a filter list with a red mark | Ctrl+D, Ctrl+F | 2 |
  | the counters \| (TESTEXP-040) | flask, green, red, yellow and blue glyph with a number | | 1, filtering 2 |
  | Open Playlist File, with a menu | a list with a flask | | 4 |
  | Group By | lines joined by a bracket | | 2 |
  | Expand All | two arrows pointing down | | 1 |
  | Collapse All | two arrows pointing up | | 1 |
  | Options, with a menu (TESTEXP-070) | gear | | 2 |

  Repeat Last Run was in stage 4; it moved to stage 1 on 2026-12-22, since it needs nothing but the tests of the last
  run (decision). A button that cannot act now is dimmed: Repeat Last Run before the first run of the session, Clear
  All Filters while no filter is on (observed, operator's capture of 2026-12-22, 2026-12-22-15-28-36.png). The menu of
  Open Playlist File has one row, "Open Playlist File...", with the button's icon; it opens the system's dialog for
  opening a file, titled "Open Playlist File", for the kind "Playlist Files (\*.playlist)" (observed, operator's
  captures of 2026-12-22, 2026-12-22-15-34-40.png and 2026-12-22-15-34-50.png).

  At the right end of the toolbar is the search box, 246 px wide, with the hint "Search (Ctrl+I)", a magnifier and an
  arrow that opens its list (TESTEXP-043) at its right end (observed).

  In a window too narrow for the toolbar, what does not fit is left out and shown in a bar as SETOOL-022 says, with the
  counters as one control and the commands `test.toolbar-overflow` and `test.close-toolbar-overflow` (decision).
- **TESTEXP-003** (stage 1) — **While tests run**, the first button is a red square, "Cancel", and the other run buttons
  are disabled (observed). It appears when the build is done; while the build runs, the run can be cancelled too
  (decision; the product shows the button only afterwards).
- **TESTEXP-004** (stage 1) — **The status line** says what is going on, in our own words (observed, for what is said
  and when):

  | When | Example |
  |---|---|
  | nothing has run yet | "Ready" |
  | the build before a run | "Waiting for the build to finish" |
  | finding tests | "Looking for tests: 8 found"; a test that the host names twice counts once (decision) |
  | running | "Running tests: 6 of 8 finished" |
  | finished | "Finished: 8 tests in 4.3 s (5 passed, 2 failed, 1 skipped)" |
  | cancelled | "Cancelled: 2 of 8 tests finished" |
  | the build did not succeed | "No tests were run, because the build did not succeed." |
  | the host calls the run complete, and tests have no result (TESTEXP-036) | "Incomplete: no result came for 4 of 5 tests (1 passed, 4 failed, 0 skipped)" |
  | some chosen tests are gone or their project is not built (TESTEXP-128) | "Finished: 3 tests in 1.2 s (3 passed, 0 failed, 0 skipped). 2 tests were not run, because they could not be found any more." |
  | none of the chosen tests is left (TESTEXP-128) | "No tests were run, because the chosen tests could not be found any more." |

  In between, the product shows lines the test framework writes; Rustide does not (decision). At the right end stand the
  numbers of warnings and errors of the run, "1 Warning" and "2 Errors", with the glyphs of the Error List; a click
  opens the Output window at the tests' output (observed for the numbers; the target is inferred from the tooltip).
  The glyph of a warning stands before the number of warnings and that of an error before the number of errors. The click
  runs the command `test.show-output`, which chooses the output "Tests" and shows the Output window. While tests were
  neither looked for nor run, there is no such output: the command fails and says so, and no window is shown (decision).
  Both numbers are always there, also "0 Warnings", and also before the first run of the session, when they count what
  finding the tests reported (observed for the numbers, operator's capture of 2026-12-22, 2026-12-22-15-28-36.png:
  "0 Warnings" and "402 Errors" beside "Ready"; what they count then is inferred, open question 7).
- **TESTEXP-005** (stage 1) — **Progress line**: while building, finding or running, a 2 px line runs along the lower
  edge of the status line. With a known number of tests it grows from the left; before that a piece of it moves from
  left to right (observed; which of the two when is inferred).
- **TESTEXP-006** (stage 1) — **The border between the list and the details** in detail (decision):
  - **Where it is.** Side by side it stands between the two and is dragged to the left and right. While the window is
    narrower than 700 px and the details are below the list (TESTEXP-001), it lies between them and is dragged up and
    down. Over it the pointer has the shape for resizing in that direction, as over a splitter between docked panes.
  - **Dragging** makes the border follow the pointer, and each step runs the command `test.move-details-border` with
    `share`, the list's part of the room that the list and the details have together: of their width side by side, of
    their height one below the other. The share is kept between 0.05 and 0.95.
    A value that is no number is refused and changes nothing. Esc ends the drag where the border is (DOCK-059).
  - **One share for both arrangements.** A window that gets narrow or wide keeps its share. It is 0.52 at first, is
    kept while Rustide runs, also while the window is closed, and is not remembered when Rustide starts again.
  - **State**: `test-explorer.window` has `listShare`, the share, and `detailsPlace`, which is `right` or `below`, as
    the window was drawn last, and `right` before it was drawn.

### Finding tests

- **TESTEXP-010** (stage 1) — After a solution is opened and after each build, the tests of all test projects are found
  without running them, in the background. The list fills as they are found (observed: there without any build).
  **The build of a run is one too**, whether it succeeded, failed or was cancelled: the tests of the projects that it
  built are found again, not only those of the chosen tests. The host of a run finds the tests of the projects that it
  runs tests of (TESTEXP-122). When the build built another test project again, or the run ended before its tests were
  found, all tests are found again right after the run. A run that begins meanwhile takes the place of that, and it is
  made up for after that run. The status line then says again how the run ended, and its numbers of warnings and errors
  go on from those of the run (decision).
- **TESTEXP-011** (stage 1) — **How.** A test project is one that the test platform of .NET can run, whatever the
  framework. Rustide talks to both ways .NET runs tests, as [code-coverage.md](code-coverage.md) lists them (decision):
  the older one first, and until the newer one is built its projects are named as not supported ("What the host has to
  deliver", 2; open question 11).
- **TESTEXP-012** (stage 3) — **From the source.** Test methods of C# are found while the user types, without saving or
  building. A new one appears within a few seconds as not run, a deleted one goes away (observed for a new one). The
  option "Discover tests in real time from C# and Visual Basic .NET source files" (OPTTEST-001) switches it off.
- **TESTEXP-013** (stage 1) — **No tests**: the list says so in one sentence and what to do: add a test project or build
  (decision). In a narrow window the sentence breaks into lines (LISTCOL-014).
- **TESTEXP-014** (stage 1) — **No solution open**: the list is empty, the run buttons are disabled (inferred).

### The list

- **TESTEXP-020** (stage 1) — **Tree.** By default the tests are grouped by project, namespace and class (observed;
  public documentation). A method with several cases is one more group (observed). Groups and tests are sorted by name
  (observed). A row is 20 px tall: an arrow to fold a group, the state's glyph, and the name, 10 px further in for each
  level (observed). A group's name is followed by its number of tests in parentheses, such as "ScoreTests (6)"
  (observed). A test's name is its method's name; a case adds its arguments (observed). A group is unfolded until it
  is folded, so that tests are seen as soon as they are found (decision; how the product shows a tree for the first
  time was not captured). A project that is built for several target frameworks is one group for each of them, with
  the framework in its name (decision; "Edge cases").
- **TESTEXP-021** (stage 1) — **Columns**: Test, Duration, Traits and Error Message, with a heading row (observed).
  Traits are written as name, colon and value, with commas between them, such as "Kind: Fast, Area: Shop" (decision,
  open question 12).
  A name or message too long for its column ends with "..."; a tooltip shows the whole text (observed for names).
- **TESTEXP-022** (stage 1) — **Duration** is written as "< 1 ms", "737 ms", "4.7 sec" or "6.3 min", at the right of its
  column (observed; minutes observed, operator's capture of 2026-12-22, 2026-12-22-15-28-36.png, which shows "117 ms",
  "< 1 ms", "4.1 sec", "46.8 sec", "1.1 min" and "6.3 min"). The form goes by the size (inferred from these values):

  | Duration | Form | Example |
  |---|---|---|
  | under 1 ms | "< 1 ms" | "< 1 ms" |
  | under 1 s | whole milliseconds | "737 ms" |
  | under 1 min | seconds with one decimal | "46.8 sec" |
  | 1 min and more | minutes with one decimal, also beyond an hour (open question 8) | "6.3 min" |

  A group shows the sum of its tests (observed). Empty while not run. A test of at least 1 s is shown in the
  color of a warning (observed for 4 s; the limit is inferred), unless its result is outdated: then the duration is dark
  gray like the name (observed, same capture, for "26.3 sec").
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

  A group shows the state of one of its tests, the first that occurs in this order: failed, skipped, passed, not run.
  Failed before the others is observed; passed before not run is observed too (operator's capture of 2026-12-22,
  2026-12-22-15-28-36.png: a group of 7 passed and 6 not run tests shows the glyph of passed), which replaces the
  order "failed before not run, skipped and passed" that was inferred on 2026-12-19; where skipped stands is inferred
  (open question 5). A group is drawn as outdated when all results in it are outdated (observed for a group with only
  outdated results, same capture; for a group with both kinds it is inferred). While one of its tests waits or runs, it
  shows the clock or the ring (observed).
- **TESTEXP-025** (stage 1) — **Outdated results.** When a run has built a project again, the results of its tests that
  are not from this run are drawn as outdated, and stay so after the run (observed). Editing alone does not make results
  outdated (observed). They keep their state, and filters treat them like others (inferred). In detail (decision,
  operator, 2026-12-23):
  - **Built again** is a project that a build started and built with success. A project that the build left as up to
    date (BUILD-011, BUILD-012) or skipped is not built again: the files that its tests run from are those of before.
    A project that the build failed on is not built again either, since a failed build leaves all results as they
    were (TESTEXP-032, observed), and neither is one that was still being built when the build ended.
  - **Every build counts**, the one of a run and one that somebody started by command, and also one that failed or was
    cancelled later on, for the projects that it had built again by then.
  - **Who says so.** The feature that builds names the projects that a build built again when it tells the other
    features that the build has ended (the contract is in the API documentation of `SolutionBuilds`, AGENTS.md rule
    57). A feature that builds and cannot tell which projects it left as they were names every project that the build
    covered.
  - **What becomes outdated** are the results that the tests of these projects have at that moment, for whichever
    target framework. The results that the run brings afterwards are new. A build that names no project makes nothing
    outdated.
- **TESTEXP-026** (stage 1) — Selection, keyboard and folding are as in the Solution Explorer tree
  ([../solution-explorer/tree.md](../solution-explorer/tree.md)) (inferred). Several rows can be selected with Ctrl and
  Shift (inferred). Ctrl+Right Arrow and Ctrl+Left Arrow expand and collapse a group with all groups in it (observed as
  menu shortcuts). Rows keep being folded or unfolded through a run (observed). A selected row has the fill of
  THEMEDARK-307 and near-white text, also when its result is outdated (observed, operator's capture of 2026-12-22,
  2026-12-22-15-28-36.png).
- **TESTEXP-027** (stage 1) — A double click on a test, Enter or F12 opens its source with the caret on the method's
  line (observed for the double click; F12 public documentation), in the preview tab (observed). On a group it folds or
  unfolds (inferred). **Which files are opened** (decision): the path of a source is a word of the test program, so it
  is looked at by its name alone before anything asks the disk or the network about it. Only a path that is written whole
  and can be that of an ordinary file on this computer is used. A test with any other path (on another
  computer, a device, a pipe, a name that Windows keeps for a device, a path that is not whole, a name with a slash in
  it, a path longer than any system takes) counts as a test without a source: nothing is opened, and the status bar says
  so.
  One path more is used (decision, 2026-12-24): when the open solution lies on another computer, one that lies inside
  the solution's folder by its name alone, after `.` and `..` are resolved in the text, so that a person whose solution
  is on a network share reaches their sources. It is never a device, a pipe or a name that is kept for a device, nor in
  any other folder of that computer. For a solution on this computer nothing changes.
- **TESTEXP-028** (stage 4) — **Results of the last session.** When a solution is opened again, its tests show the
  results they had when it was closed, all as outdated (inferred from the operator's capture of 2026-12-22,
  2026-12-22-15-28-36.png: states and durations beside "Ready" and a dimmed Repeat Last Run, so no test had run in that
  session). Where Rustide keeps them is left to the round of stage 4.

### Running

- **TESTEXP-030** (stage 1, or the stage in the table) — **The Run menu** (observed; separators as "—"):

  | Row | Shortcut | Runs | Stage |
  |---|---|---|---|
  | Run | Ctrl+R, T | the selected tests and the tests of the selected groups | 1 |
  | Run All Tests In View | Ctrl+R, V | all tests that the filters show | 1 |
  | Run Failed Tests | Ctrl+R, F | all shown tests whose state is failed | 1 |
  | Run Not Run Tests | Ctrl+R, N | all shown tests that are not run | 1 |
  | Run Passed Tests | Ctrl+R, P | all shown tests that passed | 1 |
  | Repeat Last Run | Ctrl+R, L | the same tests as last time | 1 |
  | Run Until Failure | Ctrl+R, U | the selected tests again and again until one fails, or as often as the option says | 4 |
  | — | | | |
  | Debug | Ctrl+R, Ctrl+T | as Run, under the debugger | D |
  | Debug All Tests In View | Ctrl+R, Ctrl+V | as Run All Tests In View, under the debugger | D |
  | Debug Last Run | Ctrl+R, D | as Repeat Last Run, under the debugger | D |
  | — | | | |
  | Clear Test Results | Del | makes the selected tests not run | 1 |
  | Clear All Test Results In View | Shift+Del | makes all shown tests not run | 1 |

  The rows of the product's coding assistant, which stand after Debug, are left out (decision). Run, Run All Tests In
  View, Run Failed Tests and Debug have the icons of their toolbar buttons and of the editor's Debug Tests row; the
  other rows have none. Repeat Last Run and Debug Last Run are dimmed before the first run of the session (observed,
  operator's captures of 2026-12-22, 2026-12-22-15-28-46.png and 2026-12-22-15-30-21.png).
- **TESTEXP-031** (stage 1) — **Ctrl+R, T in the editor** runs the test at the caret, all tests of the class when the
  caret is in no method, and all of the file outside of a class (public documentation in part; inferred). It is the
  command `editor.run-tests`, the row Run Tests of the editor's context menu (EDCTX-001), which the Test Explorer
  brings, and it starts a run like every other (TESTEXP-032, TESTEXP-035, TESTEXP-110, TESTEXP-111). In detail
  (decision):
  - **Where the caret is** comes from the text of the active document as it is now, saved or not: from the types and
    members that the navigation bar lists for it (DOCWELL-042). They are worked out off the UI thread.
  - **Which tests are there** comes from the tests that were found (TESTEXP-010), by their names and their files; the
    line that a test framework reports for a test is not used, since it says where a method begins and not where it
    ends. A test belongs to a method when its class with its namespace has the full name of the method's type and its
    method has the method's name; every case of the method belongs to it. A test belongs to a class when its class
    is that class or a class inside it. A test belongs to the file when its source is in it. Type parameters are no
    part of a name: the class `Box<T>` of the text is the class that a test framework writes as ``Box`1``, and a
    class inside a class, which a test framework writes after a plus sign, is named with a dot.
  - **The run takes the innermost** of method, class and file around the caret that holds a test. So a caret in a
    method that is no test runs the tests of its class, and a document whose types nobody knows runs the tests of
    its file.
  - When none of the three holds a test, the run ends at once as one without tests (as TESTEXP-110 says of names
    that no test has).
  - A test that was written after the tests were last found is not known yet, so the run does not cover it until
    tests are found in source text (TESTEXP-012, stage 3): it is found after the build of the run, and the next run
    covers it.
  - Without an active document that shows text the command fails and says so. It can run while a solution is open
    and no run is going on, like Run (TESTEXP-035).
- **TESTEXP-032** (stage 1) — **What a run does**, in this order (observed): changed documents are saved and the chosen
  tests' projects are built as [../build/building.md](../build/building.md) says; the tests are found again; they run.
  If the build fails, nothing runs, all results stay as they were, the Error List opens and both the status line and the
  status bar say so (observed); only the results of a project that this build had built again before it failed are
  outdated from then on (TESTEXP-025, decision). A build that somebody cancelled with the build's own Cancel counts the same, which is
  why the sentence says that the build did not succeed; Cancel of the Test Explorer during the build ends the run as
  cancelled (decision). Without a feature that builds, the tests run from the files as they are (decision).
  - **When a file could not be saved before the build**, the status bar names the file and the reason too, as for a start (BUILD-021). An agent
    reads there what FILECMD-053 of [file-commands.md](../shell/file-commands.md) says (decision, 2026-12-26).
  - **While it builds and runs, no window comes to the front** and the focus stays where it is: the Test Explorer stays in
    front from the click to the end of the run (observed 2026-12-23, open question 16). The build chooses its output in the
    Output window (BUILD-050), but does not show that window, whatever the setting that shows it when a build starts says.
    A build that somebody starts by itself shows it as before.
  - **When its build fails**, the Error List comes to the front, also over the Test Explorer, and takes the keyboard focus.
    No message box appears, and the Output window stays where it is (observed 2026-12-23, open question 17). This is the one
    exception to BUILDBASE-004. While the setting that shows the Error List when a build fails is off, nothing comes to the
    front (decision). While the user works in another program or answers a dialog, the Error List comes to the front of its
    group and leaves the focus where it is (decision). When it covers or slides in the tool window that the user worked in
    before the dialog opened, that window's focus inside the main window moves on to the Error List; the dialog stays in
    front and keeps its keys (decision, accepted as it is, 2026-12-24).
  - **A run that an agent starts** takes neither the focus nor the front from the person (decision): when its build fails,
    the Error List comes to the front of its group without the focus, as after a build, and stays where it is when it would
    cover, or slide in, the window that the person works in. That holds too when the Error List is hidden at the edge at
    which that window is docked, since it would slide out over it. The status line and the status bar say what happened all the
    same.
- **TESTEXP-033** (stage 1) — **Results appear as they arrive**: each test's row, the groups above it, the counters, the
  details and the status line (observed). The window stays usable meanwhile (AGENTS.md rule 24).
- **TESTEXP-034** (stage 1) — **Cancel** stops the test processes at once (observed: within 1.5 s). Tests that finished
  keep their new result; the others get their earlier one back, as outdated (observed). Cancelling while tests are still
  being found leaves all results as they were (observed). A run that was cancelled ends as cancelled also when its host
  calls it complete (decision, 2026-12-24).
- **TESTEXP-035** (stage 1) — **One run at a time.** While one is going on, the commands that start another are disabled
  (observed). Building by command is disabled too, since it would replace the files the tests run from (decision).
- **TESTEXP-036** (stage 1) — **A test process that ends by itself or hangs** does not harm Rustide: the tests not yet
  finished are shown as failed with a message that says the process ended, and Cancel always works (decision).
  **A host that calls a run complete without a result for every test** that was to run (TESTEXP-125) has not done what it
  owes. Each test without a result is shown as failed, with a message that no result came for it; the run ends as
  `incomplete` and never as `finished`; and the status line and the "Tests" output say for how many tests no result came
  (TESTEXP-004). When the host said that it runs more tests than the list knows, those it gave no result for count too
  (decision).
- **TESTEXP-037** (stage 1) — The run's whole output goes to the Output window as an output named "Tests" (OUTPUT-010;
  decision). A run neither shows the Output window nor chooses this output in it: after a run that built, the output of the
  build is the chosen one (observed 2026-12-23, open question 16).
- **TESTEXP-038** (stage 1) — **Tests are found and run outside the frontend and outside the language services**, each
  time in a host process of its own that the frontend only talks to over the host protocol (TESTEXP-120), like a build
  (BUILDBASE-020, BUILDBASE-021). Nothing on the UI thread waits for it. Coloring, the completion list and loading
  projects keep working while tests run, hang or crash, and ending a run by force does not end or restart them
  (decision).
- **TESTEXP-039** (stage 1) — **The end of a run.** Cancel asks the host to stop. When the host has not said within 2 s
  that the run has ended, the frontend ends the host and every process it started by force (decision; the limit makes
  TESTEXP-034 hold). When the host process ends without having said how the run ended, the run ends as broken off: the
  tests that have no result yet are shown as TESTEXP-036 says, and the status line and the "Tests" output say in our
  own words that the test process stopped. That holds also when the host ends while it still finds the tests of the run:
  all tests that the run covers and the list knows are shown as failed then. Only when the host process could not be
  started at all do the tests stay as they were, since nothing of them was tried; the status line says why (decision). After a run, however it ended, no process keeps the built files open, and
  when Rustide exits no process it started for tests stays behind (as BUILDBASE-026). That holds also for a host that is
  only being started when its run is cancelled or given up: it is ended by force as soon as it is there. When Rustide
  exits, every such host is ended by force at once and none is started any more, and Rustide waits until they are gone,
  for 5 s at most (EXITING-011; decision). Test programs get no input and open no console window (as BUILDBASE-024).

### Filtering, searching, sorting and grouping

- **TESTEXP-040** (stage 1; clicking, and what the tooltips say about it, stage 2) — **Counters** show the number of
  all, passed, failed, skipped and not run tests (observed). Those for skipped and not run are shown only while there
  are any; the others always (observed; a failed counter of "0" beside the four others is in the operator's capture of
  2026-12-22, 2026-12-22-15-28-36.png). The counters stand side by side without a gap, each as wide as its number
  needs, and the number is written without separators, such as "31641" (observed, same capture). The tooltip says the
  number and the state, in our own words: "31641 tests" for the first, and "30504 passed tests" for the others. From
  stage 2 on, when a click on a counter does something (TESTEXP-041), the tooltip of the others also says that Shift
  and a click takes the state out of the list or puts it back: "30504 passed tests. Shift+click hides or shows them."
  (observed for what the tooltips say, operator's captures of 2026-12-22, 2026-12-22-15-33-41.png to
  2026-12-22-15-34-20.png; that the sentence comes with the click is a decision of the operator, 2026-12-23: a tooltip
  does not promise what does nothing yet, AGENTS.md rule 30). A click on a counter runs `test.filter-by-state`. Until
  stage 2 that command is registered as not implemented, so the counters are marked as NOTDONE-003 says, the number in
  the red, and `isImplemented` of each counter in the state is `false` (decision).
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
  in `State:"Failed"` (public documentation). The list is as wide as the box: one row for each of the last searches,
  then the line "Add a search filter" and the names one after the other, wrapped over as many lines as they need,
  three in the capture (observed, operator's capture of 2026-12-22, 2026-12-22-15-35-40.png).
- **TESTEXP-044** (stage 2) — **Filters in the text**: several are all required; `-` before one leaves its tests out,
  `=` before a text asks for exactly that text (public documentation).
- **TESTEXP-045** (stage 2) — **Sorting.** A click on a heading sorts the rows within each group: upwards, downwards,
  and with the third click by name again (observed). The heading shows an arrow (observed). Shift and click adds a
  second heading (public documentation). A click on a heading runs `test.sort`. Until stage 2 that command is
  registered as not implemented, so the names in the headings are drawn in the red of NOTDONE-004, and `isImplemented`
  of each column in the state is `false` (decision).
- **TESTEXP-046** (stage 2) — **A filter on a column.** The heading under the pointer and the sorted one have a filter
  button that opens a list of the column's values with check boxes (observed for the button; the rest public
  documentation).
- **TESTEXP-047** (stage 2) — **Group By** opens a small window (observed). Its first line says the present grouping.
  The first list has ready-made ones: Project, Namespace, Class (the default); Project, Class; Project, Class, State;
  Project, Class, Duration; State; Traits. The second list has the single levels: Project, Namespace, Class, State,
  Duration, Target Framework, Traits, Environment. Each is added or removed by a click and shows its place in the order,
  such as "Class (3)". The groups of Duration are Fast, Medium and Slow (public documentation). The first line reads
  "Group By: Project, Namespace, Class"; the ready-made grouping in use has a check mark and the fill of a selected
  row; a line separates the two lists; the levels in use have a check mark too (observed, operator's capture of
  2026-12-22, 2026-12-22-15-35-10.png).
- **TESTEXP-048** (stage 2) — **Choosing columns**: a right click on the headings, and Columns in the menu of Options,
  list all columns with check marks: Project, Namespace, Class, State, Duration, Target Framework, Traits, Error
  Message, Stack Trace, Environment, Fully Qualified Name (observed). Test cannot be hidden.
- **TESTEXP-049** (stage 1) — **Widths and order of the columns**: the lines between the headings can be dragged, and the
  headings to another place (public documentation for the headings; both asked for by the operator, 2026-12-24), as
  [../shell/list-columns.md](../shell/list-columns.md) says (LISTCOL-001 to LISTCOL-012). The tree goes with the column
  Test. Widths and order are remembered in the setting `test-explorer.columns`; the commands are `test.move-column` and
  `test.set-column-width`.

### Details

- **TESTEXP-050** (stage 1) — The details show the selected row and follow the selection at once. At the top are the
  buttons Run and Debug for it (observed; Debug is stage D), each its icon and its name, with a line between them
  (observed, operator's capture of 2026-12-22, 2026-12-22-15-28-36.png). Text can be selected and copied (inferred):
  the mouse selects from where it is pressed to where it is released, over several lines too, and Ctrl+A in the window
  selects all text of the details, `test.select-all-details`; Ctrl+C copies what is selected, `test.copy-details`. The
  rows Select All and Copy of the Edit menu do the same while the window is in use (MENUBAR-030). The copied text has
  the lines as they are drawn, without the glyphs, and a space between the texts of one line. A drag over a link selects
  its text and does not open it. What is selected is the field `selectedText` of the details in the state, `null` when
  nothing is; it is gone as soon as the details show anything else. With no text selected, or none to select, the
  commands fail and say so (decision).
  With several rows selected, or none, the details are empty but for the two buttons (inferred).
- **TESTEXP-051** (stage 1) — **For a test** (observed): the heading "Test Detail Summary"; the state's glyph and the
  full name; "Source:" with the file as a link and the line; "Duration:"; then, only those that exist, each foldable:
  "Message:", "Stack Trace:" and "Standard Output:", in the editor's font. Texts of the test framework are shown
  unchanged. The heading is bold. The source line reads "Source:", the file's name without its folder as a link, and
  "line 22", after the glyph of a page; a clock stands before "Duration:" (observed, operator's capture of 2026-12-22,
  2026-12-22-15-29-00.png). A test whose source is not known has no source line (inferred), and neither has one whose
  source is not opened (TESTEXP-027). The state still tells the path that the test program named, with `isLink`, which is
  `false` then (decision).
- **TESTEXP-052** (stage 1) — **Stack trace**: entries in files of the solution are red links with the line and open the
  file there; others are plain text (observed; opening inferred). Parts inside the test framework are left out
  (observed). In detail (decision):
  - **An entry** is a line of the stack trace that names a method and, after it, possibly a file and a line, as .NET
    writes it: `at Shop.Cart.Add(Int32 price) in C:\shop\Shop\Cart.cs:line 14`. The words before the method, before
    the file and before the number are the runtime's and differ with its language, so nothing depends on them. Every
    other line is plain text. A file that is not written with its whole path, and a line that is no number from 1
    on, name no place. When the stack trace was cut (TESTEXP-130), its last line names no place either, since it may
    lack its end.
  - **A link** is an entry whose file belongs to the open solution: a file of one of its projects, or of the solution
    itself. A file that merely lies in the solution's folder, or anywhere else, makes no link, and neither does one
    that is not opened (TESTEXP-027). The whole line is the
    link, written as the test framework wrote it (TESTEXP-051), so it holds the number of the line.
    The solution is asked about each file off the UI thread. Until the answer is there, a moment after a result is
    shown for the first time, its entries are plain text; when the solution changes, they stay as they were until then.
    Opening an entry asks about its one file again, so what opens never depends on that moment.
  - **Left out** are the entries whose method is in a namespace of a test framework or of the test platform: `Xunit`,
    `NUnit`, `Microsoft.VisualStudio.TestTools`, `Microsoft.VisualStudio.TestPlatform` and `Microsoft.TestPlatform`.
    What the runtime itself wrote of how the test was called stays, as plain text (open question 19).
  - **The color** of a link is the theme's link color (THEMEDARK-177), in which the link of the source line is drawn
    too. The theme has no red for links, and red text means not implemented in Rustide (THEMEDARK-108), so the red
    is left open until it is measured and decided (open question 18).
  - **Opening** is the command `test.go-to-stack-entry`, which a click on a link runs. It takes `entry`, the place of
    the line among the lines shown, the first being 0, in digits, and `row` as Go To Test does. It opens the file
    with the caret on the line, in the same way as Go To Test (TESTEXP-027). For a line that is no link it fails and
    says so, and for an agent it is refused as TESTEXP-115 says.
  - **State**: the details of a test list the lines shown as `stackTraceLines`, each with its `text`, its `file` and
    `line` when it names them, and `isLink`; a test without a stack trace has none. `stackTrace` stays the whole
    text as far as it is kept (TESTEXP-130), which the lines are taken from.
- **TESTEXP-053** (stage 1) — **For a group** (observed): the heading "Group Summary", its name, "Tests in group:" with
  the number, "Total Duration:", and under "Outcomes" one line with glyph and number for each state that occurs. The
  heading is bold; a clock stands before "Total Duration:"; the numbers, the duration and the outcome lines, such as
  "6 Not Run" and "7 Passed", are in the editor's font and bold; the outcome lines are in the order of the states'
  names: Failed, Not Run, Passed, Skipped (observed for the first two statements and for Not Run before Passed,
  operator's capture of 2026-12-22, 2026-12-22-15-28-36.png; the order of all four is inferred).
- **TESTEXP-054** (stage 2) — The menu row "Wrap Text in Summary Pane" wraps long lines; off by default (observed for
  the row; the default is inferred, since the operator may have chosen it).

### Context menu

- **TESTEXP-060** (stage 1, or as in TESTEXP-030) — The context menu of a row (observed): Run, Debug, Run Until Failure,
  Clear Test Results; Add to Playlist ▸ (stage 4; "New Playlist" and the open ones); for a group Expand (Ctrl+Right
  Arrow) and Collapse (Ctrl+Left Arrow); Open Test Log (Ctrl+L, stage 4); Go To Test (F12). The last two are disabled
  for a group (observed). The product's rows for a work item system and its assistant are left out (decision). In a
  test's menu the first four rows show the shortcuts of TESTEXP-030, and Run and Debug their icons; a line stands after
  Clear Test Results, after Add to Playlist and after Open Test Log, so that Go To Test is a group of its own; Open
  Test Log has an icon, a page with a blue arrow that points out of it to the right (observed, operator's capture of
  2026-12-22, 2026-12-22-15-28-56.png). The product writes that row "Open test log"; Rustide writes it like its other
  rows (decision). Where Expand and Collapse stand in a group's menu was seen on 2026-12-19 and not captured: after
  Add to Playlist, as a group of their own (inferred). Shift+F10 and the menu key open the menu directly below the row
  that was selected last (CTXMENU-010).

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

  Options... is built with stage 1 already: it opens the options window at Test > General, and while the options
  have no such page it does nothing and says so (decision).

  The product also has Configure Remote Test Environments, which Rustide leaves out until it has such a feature
  (decision). Values seen may be the operator's own choices. The settings of the options window are OPTTEST-001; that
  page and this menu change the same settings. In the two submenus the choice in use has a check mark, and Select
  Solution Wide runsettings File has a gear (observed, operator's captures of 2026-12-22, 2026-12-22-15-26-26.png and
  2026-12-22-15-26-36.png, of the same submenus in the Test menu).
- **TESTEXP-071** (stage 1, or the stage in the table) — **The Test menu** (observed, operator's capture of 2026-12-22,
  2026-12-22-15-25-26.png; separators as "—"):

  | Row | Shortcut | Icon | Stage |
  |---|---|---|---|
  | Run All Tests | Ctrl+R, A | as Run All Tests In View | 1 |
  | Repeat Last Run | Ctrl+R, L | as the toolbar button | 1 |
  | Debug All Tests | Ctrl+R, Ctrl+A | none | D |
  | Debug Last Run | Ctrl+R, D | none | D |
  | Clear All Test Results | Ctrl+R, Del | none | 1 |
  | — | | | |
  | Configure Run Settings ▸ | | none | 4 |
  | Processor Architecture for AnyCPU Projects ▸ | | none | 4 |
  | Play a Sound When Tests Finish Running | Ctrl+R, S | none | 4 |
  | — | | | |
  | Test Explorer | Ctrl+E, T | flask | 1 |
  | — | | | |
  | Options... | | gear | with OPTTEST-001 |

  Run All Tests runs all tests of the solution, whatever the filters show (inferred from the name). Clear All Test
  Results makes all tests not run, whatever the filters show (inferred from the name). Repeat Last Run and Debug Last
  Run are dimmed before the first run of the session (observed). The two submenus and the sound row are those of
  TESTEXP-070. Options... opens the page Test > General of the options window, as the row of TESTEXP-070 does. The
  capture has Configure Remote Test Environments after Configure Run Settings; Rustide leaves it out (TESTEXP-070). The
  rows for code coverage follow as a group of their own (MENUBAR-050).

### In the editor

- **TESTEXP-080** (stage 3) — **Above a test method**, in the line of the reference hints, stands the glyph of its state
  before the number of references, with "|" between them (observed). For a method with several cases it is the state of
  the worst (observed): failed, skipped, passed, not run. Before the tests are found nothing stands there, and a class has no
  glyph (observed). An edit or a build changes nothing: the glyph has no look for "outdated" (observed). While a run goes on the last
  result stays and changes with each result that comes in (observed). A test is found by the full name of its type and its method; where
  tests of several projects have the same, those whose source is this file count alone, if there are any (decision). Overloads have the
  same tests (decision).
- **TESTEXP-081** (stage 3) — **Above a method that tests call**, after the number of references, stand a glyph and the
  number of its passing tests, such as "1/2 passing" (observed). That is for methods, constructors, properties and indexers. The tests
  are those that use the member in their own body (observed), as REFHINT-033 finds them; each case counts, and so does a skipped one
  (observed). The glyph is the state of the worst (observed). A member that no test uses itself has no such part (observed). For the rest
  TESTEXP-080 holds.
- **TESTEXP-082** (stage 3) — **A click on the glyph** opens a small window above it (observed). For a test: state, full
  name, duration and the message, with the links Run, Debug and Show in Test Explorer. For a tested method: a list of
  its tests with state, name and duration, failed ones first, with the links Run All and Debug All, and Run and Debug
  for the row chosen in it. Esc closes it. The box is that of REFHINT-071.
  - **One test:** the glyph with the full name, the duration as TESTEXP-022 writes it, and under "Message:" the message of a failed test or
    the reason of a skipped one; what does not fit scrolls (observed).
  - **Several tests,** also the cases of one test method (decision: the list says more than the summary that was observed): a table with a
    glyph, "Test" and "Duration", sorted failed, skipped, passed, not run, and by name in each (observed; the names are a decision). At
    most seven rows show. A test that was not run has no duration (observed). Up, Down, Page Up, Page Down, Home and End move the
    selection. A double click or Enter on a row goes to the test and closes the box.
  - **While tests run** the box stays open with what it showed, and what starts something is dimmed. At the end it shows the new results, sorted
    again (observed). Tests that are gone by then are gone from it, and a box without tests closes (decision).
  - Debug and Debug All are drawn in the not-implemented red until tests can be debugged (AGENTS.md rule 30). There is no button that moves the
    box into a window, and no link to an AI service (decision of the coordinator, 2026-12-30).
- **TESTEXP-083** (stage 3) — **Commands and keys.** `test.show-test-at-hint` (Alt+1, observed) opens the box of the test method that the caret
  is in, `test.show-tests-of-member` (Alt+5, observed) that of the tests of the member with the caret. With `path` and `line`, a line with a
  hint, they do so there. Where there is nothing to show the status bar says why. In the merge editor Alt+1 keeps its meaning. For the box:
  `test-box.select` with `row`, `test-box.go-to-test`, `test-box.run-all`, `test-box.run`, `test-box.debug-all`, `test-box.debug` and
  `test-box.show-in-test-explorer`, which unfolds the groups around the test and selects it. Running needs the permission of TESTEXP-111. Each acts
  on the open box. The tooltip of a part says the state and the key (observed; the words are ours).
- **TESTEXP-084** (stage 3) — **State.** `test-box` is null while no box is open. Otherwise it has the file and the line of the member, whether it is
  about one test, whether tests run, and the rows, each with name, state, duration, message, whether it is selected, and the file and line of the
  test. An agent is told only of tests whose project and source it may read, here and in the parts of the hints, and every number counts only
  these (decision). It cannot select another one, and the commands for the selected test answer it as if none were open when a person has selected such
  a one. `test-box.run` and `test-box.run-all` start for an agent only these tests, and need Run Programs. A test whose source is not
  known goes by its project (decision, 2026-12-30).

### Playlists

- **TESTEXP-090** (stage 4) — A playlist is a chosen set of tests, opened in a tab of its own and stored as a file with
  the extension `.playlist`, an XML format (public documentation). Add to Playlist > New Playlist makes one from the
  selection. Details are left to the round of stage 4 (open question 3).

### Other features

- **TESTEXP-100** (with stage 1 of [code-coverage.md](code-coverage.md); operator, 2026-12-23, before that stage 1) —
  Test Explorer offers what [code-coverage.md](code-coverage.md) lists under "What the Test Explorer has to deliver",
  through extension points that name no feature (AGENTS.md rules 57 and 60). It is built together with its first user
  and not in stage 1 of the Test Explorer, because an extension point that nothing uses yet would be made for a need
  that nobody has yet (AGENTS.md rule 35). In detail (decision, 2026-12-30): a feature that takes part is asked after the
  build of a run and before its test process starts, and has five seconds to say what it adds; after that the run goes
  on without it, and the output "Tests" says so. When the test process and everything it started are gone, the feature
  is told how the run ended, and the run counts as ended only when the feature has put back what it changed, for which
  it has thirty seconds. Until then no build and no other run begins. What a collector says goes to the feature and not
  to the output "Tests".

### Automation

- **TESTEXP-110** (stage 1) — Every command works headless and through MCP (AGENTS.md rules 22, 61 and 62). Running
  takes a list of full names, a search text or nothing, and reports each result as it arrives. Reading any state,
  selecting, filtering, cancelling and clearing results are harmless. In detail (decision): `test.run` and
  `test.select` take `fullNames`, a list of fully qualified names, each of which chooses every test and case that has
  it; `test.run` without it runs the selected rows. The list is one text with one name in each line. `test.run`
  with nothing selected and without names fails and says that no test is selected; names that no test has start a
  run that ends at once as one without tests. `fullNames` takes whole names only. A test whose fully qualified name
  a state had to cut (TESTEXP-130) is named by `row` instead, the key of its row in `test-explorer.tests`, which stays
  the same while tests are found again and while they run: `test.run`, `test.select` and every other command that acts
  on rows take it, for a row that the list shows. What a state holds of a cut name names no test (decision, operator,
  2026-12-23). `test.run` takes `project`, the path of a project file, or `file`, the path of a source file, instead: it runs
  the tests of that project, of every framework, or those whose source is in that file (decision, 2026-12-29; SECTX-045).
  Of several arguments `fullNames` counts first, then `project`, `file` and `row`. A search text as an argument comes with
  the search of stage 2. **A
  run goes on after its command returns**, like a build (BUILDBASE-051): the result says that it has started and gives
  the run's number, which grows with each run; `test-explorer.run` tells how far that run is and how it ended, and
  `test-explorer.tests` holds each result as soon as it has arrived. No result says that tests passed before they have.
- **TESTEXP-111** (stage 1) — **Permission**: whatever builds or runs tests needs **Run Programs** (ADR 0006,
  BUILDBASE-054). Without it the command does nothing at all: no document is saved, no build and no test process
  starts, no result changes, no window is shown and no output is emptied. The result says that it did not run, which
  permission is missing and that only the user can turn it on. This is checked before anything else, also before
  whether a solution is open, whether there are tests and whether a run is going on. However an agent reaches a run,
  by a command of the Test menu, of the window, of the editor or of Solution Explorer, the same permission applies.
  People are never asked for one (decision, as BUILDBASE-054).
- **TESTEXP-112** (stage 1) — **State**: the tests with state, whether outdated, duration, message, file and line, as a
  long state ([../shell/reading-long-state.md](../shell/reading-long-state.md)); the counters; the run going on and how
  far it is; filters, search, grouping, sorting, columns and selection; and the details of any test by its name. The
  states (decision):

  | State | Holds |
  |---|---|
  | `test-explorer.window` | the toolbar with each button's command, tooltip, whether it is enabled and `isImplemented` (NOTDONE-006); `toolbarOverflow`, what of it does not fit (SETOOL-022); the status line; the counters and the columns, each with `isImplemented`; the selection; the details as they are shown; where they stand and the list's share (TESTEXP-006); an open menu with its rows |
  | `test-explorer.tests` | a long state: the rows of the list in their order, groups and tests alike, each with its key, by which a command names the row (TESTEXP-110), its level, name, kind, number of tests for a group, state, whether outdated, duration, first line of the message, and for a test its fully qualified name, project, target framework, file and line; beside each of these texts, whether it was cut (TESTEXP-130) |
  | `test-explorer.run` | whether tests are being found or run; the run's number; what it is doing (building, finding, running); how many tests it covers and how many have finished; how the last run ended, with its numbers and its time, and for one that ended as `incomplete` how many tests have no result or were not run, by reason; the warnings and errors of the status line |

  Nothing in a state names a file outside the folders an agent may use unless a person could read the same in the
  window (TESTEXP-115).
- **TESTEXP-113** (stage 1) — **What each command needs** when an agent runs it (ADR 0006; the assignment of each
  command is a decision). A new command is added here with its permission before it is built:

  | Commands | For an agent |
  |---|---|
  | `test.run-all`, `test.run-all-in-view`, `test.run`, `test.run-failed`, `test.run-not-run`, `test.run-passed`, `test.repeat-last-run`, `test.run-until-failure` | Run Programs |
  | `test.debug`, `test.debug-all`, `test.debug-all-in-view`, `test.debug-last-run` | Run Programs |
  | `test-box.run-all`, `test-box.run`, `test-box.debug-all`, `test-box.debug` | Run Programs |
  | `test.show-test-at-hint`, `test.show-tests-of-member`, `test-box.select`, `test-box.show-in-test-explorer` | harmless |
  | `test-box.go-to-test` | harmless; refused for a file an agent may not open (TESTEXP-115) |
  | `editor.run-tests`, `editor.debug-tests`, `solution-explorer.run-tests`, `solution-explorer.debug-tests` | Run Programs, as before |
  | `test.cancel` | harmless |
  | `test.clear-results`, `test.clear-all-results-in-view`, `test.clear-all-results` | harmless: the tests can be run again |
  | `view.test-explorer`, `test.select`, `test.expand`, `test.collapse`, `test.expand-all`, `test.collapse-all`, `test.open-run-menu`, `test.open-options-menu`, `test.open-playlist-menu`, `test.open-context-menu`, `test.close-menu`, `test.toolbar-overflow`, `test.close-toolbar-overflow`, `test.move-details-border`, `test.show-output`, `test.copy-details`, `test.select-all-details` | harmless |
  | `test.go-to-test`, `test.go-to-stack-entry` | harmless; refused for a file an agent may not open (TESTEXP-115) |
  | `test.clear-all-filters`, `test.filter-by-state`, `test.sort`, `test.group-by`, `test.search`, `test.toggle-wrap-text`, `test.move-column`, `test.set-column-width` | harmless; they change only what the window shows |
  | `test.options` | never: it opens the options window (OPTIONS-080) |
  | `test.toggle-auto-detect-run-settings`, `test.select-run-settings-file`, `test.toggle-run-after-build`, `test.toggle-run-in-parallel`, `test.set-processor-architecture-auto`, `test.set-processor-architecture-x86`, `test.set-processor-architecture-x64`, `test.set-processor-architecture-arm64` | user only until it is decided in stage 4: they decide what later runs do |
  | `test.toggle-play-sound`, `test.open-playlist-file`, `test.add-to-playlist`, `test.open-test-log` | user only until it is decided in stage 4 |

  A command that is not decided is registered as not implemented and as user only, so it does nothing for anyone until
  then, and an agent is told that it is not for agents (MCPOPTIONS-064).
- **TESTEXP-114** (stage 1) — **Finding tests by itself.** Finding tests loads the files that the test projects built,
  so code of the solution can run. Rustide does it by itself only as part of what was allowed already: after a solution
  is opened, which an agent may do only with **Open Solutions**, whose text says that a solution decides what runs when
  it is opened, and after a build or as part of a run, which need **Run Programs** (decision; open question 10). It
  never builds in order to find tests, and no command of an agent that is harmless starts it.
- **TESTEXP-115** (stage 1) — **Files an agent may open.** `test.go-to-test`, `test.go-to-stack-entry` and the links of
  the details, which run them, are refused for an agent when the file is outside the solution's folder and the folders
  passed on the command line, whatever its permissions (AGENTS.md rule 63, BUILDBASE-053). The file's path and line can
  still be read in the state, as a person reads them in the window. `editor.run-tests` reads the text of the active
  document, so it is refused for an agent in the same way when that document is of a file outside these folders, and
  no run starts.

## The language host protocol

Finding and running tests is version 15 of the language host protocol (AGENTS.md rule 26). All of it is a decision of
Rustide's. A message is one line of JSON, `{"type": ..., "body": ...}`, as before; field names are written as on the
wire. A field that may be `null` is always present. A message or an object with a field that is not listed here is
rejected by both sides, and so is a value that an enumeration does not list.

- **TESTEXP-120** (stage 1) — **Version and kind of host.** These messages come with version 15 of the protocol. A host started as
  `Rustide.Host.dll test` finds or runs tests: after its `hostReadyNotification` it takes exactly one
  `discoverTestsRequest` or one `runTestsRequest`, answers it, and ends when its input is closed. It answers a second
  request, and any request of another kind, in no way. A host started in another way does not answer the two requests.
- **TESTEXP-121** (stage 1) — **`discoverTestsRequest`** (to the host) asks for the tests of test projects, without
  building and without running a test:

  | Field | Value | Meaning |
  |---|---|---|
  | `requestId` | number | identifies the request |
  | `solutionPath` | text | the absolute path of the solution file; the .NET SDK is chosen from its folder, as for a build |
  | `configuration` | text or `null` | the solution configuration whose built files are used, `null` for the solution's default |
  | `platform` | text or `null` | the solution platform, `null` for the default |
  | `projectPaths` | list of texts or `null` | the absolute paths of the project files to look in; `null` for every test project of the solution |

  The host answers with `testOutputNotification`s and `testsDiscoveredNotification`s in the order things happened and
  last with one `discoverTestsResponse`.
- **TESTEXP-122** (stage 1) — **`runTestsRequest`** (to the host) asks to find the tests of the chosen projects again
  and then to run the chosen ones, without building:

  | Field | Value | Meaning |
  |---|---|---|
  | `requestId` | number | identifies the request |
  | `solutionPath` | text | as in TESTEXP-121 |
  | `configuration` | text or `null` | as in TESTEXP-121 |
  | `platform` | text or `null` | as in TESTEXP-121 |
  | `projects` | list of objects or `null` | what to run; `null` for all tests of every test project of the solution |

  Each object of `projects`:

  | Field | Value | Meaning |
  |---|---|---|
  | `projectPath` | text | the absolute path of the project file |
  | `targetFramework` | text or `null` | the target framework to run, such as `net10.0`; `null` for each one the project has |
  | `testIdentifiers` | list of texts or `null` | the `identifier`s (TESTEXP-123) of the tests to run; `null` for all tests of it |

  The host answers with `testOutputNotification`s at any time; first with `testsDiscoveredNotification`s for the chosen
  projects; then with one `testRunStartedNotification`; then with `testResultsNotification`s; and last with one
  `runTestsResponse`. An identifier that names no test any more is not an error: it is counted in the response.
- **TESTEXP-123** (stage 1) — **`testsDiscoveredNotification`** (from the host) names tests of one project and target
  framework:

  | Field | Value | Meaning |
  |---|---|---|
  | `requestId` | number | the request it belongs to |
  | `projectPath` | text | the absolute path of the project file |
  | `targetFramework` | text | the target framework the tests were found for, such as `net10.0` |
  | `tests` | list of objects | the tests; may be empty |
  | `isLast` | `true` or `false` | `true` in the last notification for this project and target framework: it has no tests but those named for it since the request began |

  Each object of `tests`:

  | Field | Value | Meaning |
  |---|---|---|
  | `identifier` | text | names the test among all tests of the solution, and stays the same in later requests while its project, target framework and names stay the same; the frontend does not take it apart |
  | `fullyQualifiedName` | text | namespace, class and method, such as `Shop.Tests.CartTests.Adds_the_price`; the cases of one method share it |
  | `name` | text | what the list shows: the method's name, for a case with its arguments, or the name its author gave it |
  | `namespaceName` | text or `null` | the namespace of its class, `null` when it has none or it is not known |
  | `className` | text or `null` | the name of its class without the namespace |
  | `methodName` | text or `null` | the name of its method |
  | `sourcePath` | text or `null` | the absolute path of the file with its method, `null` when not known |
  | `sourceLine` | number or `null` | the line of its method in that file, the first line being 1; `null` exactly when `sourcePath` is |
  | `traits` | list of objects | its traits, each `{"name": text, "value": text}`, in the order the test platform reports them |

- **TESTEXP-124** (stage 1) — **`testRunStartedNotification`** (from the host) says that the tests of a
  `runTestsRequest` have been found and the run begins: `requestId`, and `testCount`, the number of tests that will
  run. It is sent once, after the last `testsDiscoveredNotification` and before the first result, also when
  `testCount` is 0.
- **TESTEXP-125** (stage 1) — **`testResultsNotification`** (from the host) reports progress of a run, in batches:

  | Field | Value | Meaning |
  |---|---|---|
  | `requestId` | number | the request it belongs to |
  | `startedTestIdentifiers` | list of texts | the tests that began to run since the notification before |
  | `results` | list of objects | the tests that ended since the notification before |

  Each object of `results`:

  | Field | Value | Meaning |
  |---|---|---|
  | `testIdentifier` | text | the test |
  | `outcome` | `"passed"`, `"failed"`, `"skipped"` or `"processEnded"` | how it ended; `processEnded` when its test process ended or was ended before the test had finished |
  | `durationMicroseconds` | number | how long it ran, 0 when not known |
  | `message` | text or `null` | the message of a failed test or the reason of a skipped one, unchanged |
  | `stackTrace` | text or `null` | the stack trace of a failed test, unchanged |
  | `standardOutput` | text or `null` | what the test wrote, unchanged |
  | `isTextCut` | `true` or `false` | whether the host cut one of the three texts because it was longer than 262,144 characters |

  Unless the run is cancelled, every test that was to run gets exactly one result before the response. A notification
  holds at most 1,000 results and is sent at the latest 100 ms after its first result arrived.
- **TESTEXP-126** (stage 1) — **`testOutputNotification`** (from the host) carries what finding and running say, for the
  "Tests" output (TESTEXP-037): `requestId` and `outputs`, a list in order of `{"severity": ..., "text": ...}` with the
  severity `"information"`, `"warning"` or `"error"`. Texts of the test platform and the test frameworks are passed
  through unchanged and can hold line breaks and control characters; what the host itself says, such as that a project
  has not been built, is in our own words. The warnings and errors are what the status line counts (TESTEXP-004).
- **TESTEXP-127** (stage 1) — **`discoverTestsResponse`** (from the host) ends a `discoverTestsRequest`; nothing about it
  follows, and no process it started runs any more:

  | Field | Value | Meaning |
  |---|---|---|
  | `requestId` | number | the request it ends |
  | `outcome` | `"completed"`, `"cancelled"` or `"failed"` | `failed` when the tests could not be looked for at all; an output of severity error says why |
  | `testProjectCount` | number | how many test projects were looked at |
  | `notBuiltProjectPaths` | list of texts | the test projects among them that have no built files, so that their tests could not be found |
  | `durationMilliseconds` | number | how long it took |

- **TESTEXP-128** (stage 1) — **`runTestsResponse`** (from the host) ends a `runTestsRequest` in the same way:
  `requestId`; `outcome`, with the values of TESTEXP-127; `missingTestCount`, the number of chosen identifiers that
  named no test any more; `notBuiltProjectPaths` as in TESTEXP-127; and `durationMilliseconds`.
  **Chosen tests that cannot be run.** A chosen test that the host did not find again, and one
  whose project is not built, is not run and has not failed: when the list still shows it, it keeps the result that it
  had, as outdated. When the host left out more tests than it says, all of them count
  (decision, 2026-12-24). The run ends as `incomplete`, and the status line and the "Tests" output say after the numbers
  of the run how many tests were not run and why; the two reasons are counted apart. When the project is not built and the list
  knows no test of it, the project is counted instead. When no test at all was run for these reasons, the sentence begins
  with "No tests were run" (TESTEXP-004). The state of the last run then has `noResultCount`, `missingCount`,
  `notBuiltCount` and `notBuiltProjectCount` (TESTEXP-112; decision).
- **TESTEXP-129** (stage 1) — **Cancelling.** The `cancelRequestNotification` that exists cancels either request. The
  host ends the test processes it started, sends no further result, and answers with the outcome `cancelled` (TESTEXP-039
  for a host that does not).
- **TESTEXP-130** (stage 1) — **What the frontend does with what it cannot trust.** A message for another request than
  the one it sent, a result or a start for an identifier it was not told, a second response, and anything after the
  response are left out without an error. A test named twice for one project and target framework is one test, the
  later naming replacing the earlier. A line that is not a message of this version ends the request as broken off
  (TESTEXP-039). Texts are shown as text, whatever characters they hold, and a text of any length makes neither the
  list nor the state slow: the list shows the first line only, and the state cuts a text after 4,096 characters and
  says so (decision). That holds for every text of a state, names and paths too (decision, operator, 2026-12-23): the
  name of a row, a fully qualified name, a project, a target framework, a file, and in the details the name and the
  source are cut like a message, and beside each stands a field that says whether it was cut, named after it, such as
  `isNameCut` beside `name`. The details draw a name and the name of the source file as far as their state holds
  them, and say below a name that was cut that it goes on. The rows on the screen that `test-explorer.window` lists hold what the list draws, which ends a text that is too
  long for any window with "..." long before that. A test with a cut name can still be selected and run: a command is
  told its row (TESTEXP-110).

### What the host has to deliver

What has to arrive at the frontend, not how it is produced. The number in brackets is the first stage that needs it.

1. (1) Find the test projects of the solution in a given configuration and platform, and for each target framework the
   file it builds, with MSBuild from the .NET SDK that the solution's folder selects. A test project is one that says
   so in its evaluation (public documentation: the property `IsTestProject`).
2. (1) Find the tests of those files through the test platform of that SDK, without running them, with what
   TESTEXP-123 lists. A project that can only be run the newer way (Microsoft.Testing.Platform, TESTEXP-011) is named
   in the output as not supported yet until that way is built; it is never shown as having no tests (AGENTS.md rule
   30).
3. (1) Run chosen tests, report each start and each result while the run goes on, and the output of the test platform.
4. (1) Stop on request with every process it started, and confirm the end (TESTEXP-129).
5. (1) Survive a test process that ends by itself: report the tests it left unfinished as `processEnded` and go on with
   the other projects.
6. (1) Separation from the language services and from builds (TESTEXP-038), no locked files, no processes left behind,
   no input and no window for test programs (TESTEXP-039).
7. (1) Never build, restore or change a file of the solution.
8. (3) The same for tests found in source text that is not saved (TESTEXP-012).
9. (4) Run settings files, the processor architecture, running in parallel and running until a failure.

How stage 1 delivers it (decision): the host is started with the argument `test`, answers one request and ends. It
knows a test project only after its packages have been restored once, since the property comes from them, and it finds
tests only in what is built: a project that is not built is named in the output and in the response. A test keeps its
identifier from finding to running as long as its project, its target framework and the name the test framework gives
it stay the same. The projects of a request are worked on one after another. A test without a result at the end of
its project's turn, when the run was not cancelled, is reported as `processEnded`, whatever became of its program. A
cancellation ends the test programs after one second at the latest, so that the frontend's limit (TESTEXP-039) is not
reached by a host that works.

## Measurements

Sizes are screen pixels at 100%, measured on captures. Colors are in [../theme/dark.md](../theme/dark.md) (THEMEDARK-305
to THEMEDARK-307).

| Item | Value | How measured |
|---|---|---|
| Toolbar | buttons 22 px wide, row from y 24 to 48 of the window | capture |
| Counter | 37 px wide, 24 px tall; 48 px with "0/5" | capture |
| Counter by its number | 37 px with one digit, 43 with two, 55 with four, 61 with five: 6 px for each further digit | 2026-12-22-15-28-36.png |
| Status line | 22 px; 24 px between the toolbar and the line above the headings in 2026-12-22-15-28-36.png | capture |
| Heading row | 22 px, with a line of 1 px above and below it | capture |
| Row | 20 px, 10 px further in for each level | row pitch |
| Row, from the list's left edge at the first level | arrow at 9 px, glyph at 19 px, name at 39 px | 2026-12-22-15-28-36.png |
| Glyph | 14 px | pixel extents |
| Columns in a list 524 px wide | Test 306, Duration 75, Traits 50, Error Message 72 px | capture |
| Columns in a list 802 px wide | Test 557, Duration 75, Traits 50, Error Message the rest, 117 px | 2026-12-22-15-28-36.png |
| Duration | its text ends 6 px before the column's right edge | 2026-12-22-15-28-36.png |
| Border between the list and the details | 3 px | 2026-12-22-15-28-36.png |
| Progress line | 2 px; the moving piece is about 380 px of 1534 | capture |
| Group By window | 250 × 380 px, rows 24 px | capture |
| Window above a test method | 700 px wide | capture |
| New test method until it is listed | under 6 s | stopwatch, other programs were busy |

## Edge cases

- **Two tests with the same full name** in two target frameworks are two tests, grouped by framework (inferred).
- **100,000 tests**: the list opens and filters without a visible wait; only the rows in view are drawn (AGENTS.md rule
  46; not an observation). While they run, what the host has said meanwhile is taken over together, up to a fixed
  number of its notifications at a time (TESTEXP-125). What the UI thread does for one such batch does not grow with
  the number of tests or results: naming the chosen tests to the host, keeping their results and making the rows happen
  on other threads (decision; AGENTS.md rules 24 and 46).
- **A test is renamed** while results are shown: the old one goes, the new one is not run (inferred).
- **The solution is closed during a run**: the run is cancelled first (decision).
- **A case whose arguments contain line breaks or are very long**: one line, cut off with "..." (inferred).
- **A test that reports several results in one run**, such as cases that are known only while it runs: it shows the
  worst of them, failed before skipped before passed, the sum of their durations and their messages one after another
  (inferred). The host cannot know which case is the last one, so such a test stays running until the tests of its
  project and target framework are done, and a run that is cancelled before gives it no result (decision, 2026-12-23;
  showing its cases while the run goes on would need the protocol to carry them). A result counts as a case's when it
  carries a name of its own that differs from its test's (observed with xunit.v3); a later result under the test's own
  name is told in the "Tests" output only.
- **A test project that has not been built**: its tests are not known yet; the tests it had stay in the list until a
  build shows otherwise, and the "Tests" output names the project (decision).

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
5. Which glyph does a group show that has skipped and passed tests but no failed one? Default: skipped (TESTEXP-024).
6. Which shortcut does Cancel have while tests run? None was captured; Rustide gives it none until then.
7. What do the numbers of warnings and errors at the right of the status line count before any test has run? Default:
   what finding the tests reported (TESTEXP-004).
8. How does the product write a duration of an hour or more? Default: in minutes (TESTEXP-022).
9. Should results be kept when a solution is closed and shown again as outdated, as the capture of 2026-12-22 suggests
   (TESTEXP-028)?
10. Finding tests loads built files of the solution, so its code can run. Is it right that this happens by itself
    after an agent opened a solution with Open Solutions, without Run Programs (TESTEXP-114)? The other choice is to
    find tests by itself only for a person and after a build.
11. Projects that can only be run the newer way (Microsoft.Testing.Platform) are named as not supported until that way
    is built (TESTEXP-011). Is the older way first the right order?
12. How does the product write the traits of a test in the column Traits? None was captured with a trait. Default:
    name, colon and value, with commas between them (TESTEXP-021).
13. Ctrl+R, V is the shortcut of Run All Tests In View (TESTEXP-030) and also stands beside Edit > Refactor > Remove
    Parameters (MENUBAR-031). Default: Remove Parameters has it in the editor only, Run All Tests In View in the Test
    Explorer only. Which keys should Remove Parameters have when it is built?
14. Should a group be unfolded when it is shown for the first time (TESTEXP-020)? With many thousands of tests the
    list then starts long. Default: unfolded.
15. Where does the Test Explorer open when it is shown for the first time?
    **Observed 2026-12-23** (Visual Studio 2022, main window of 1920 × 1040 px, maximized, 100% display scale, a
    sample solution of our own with a library and an xunit test project of five tests; the window layout was the
    operator's; captures in `plan/inspiration/observer-2026-12-23/`): Test > Test Explorer (Ctrl+E, T) opened it as a
    floating window of its own, 1546 × 912 px, on the second display, alone in that window. That is the place this
    layout remembers for it (open question 1 says that the operator's floats), so it is not the answer for a layout
    that has never shown the window: that place could not be seen, because the layout must not be reset. The list
    held the five tests as not run, found without a build in this session. Capture 2026-12-23-18-08-51.png (the
    floating window) and 2026-12-23-18-07-02.png (the Test menu open).
16. A run that has to build first, with the Test Explorer and the Output window in the same tab group: which of the
    two is in front during and after the run, and which output does the Output window show?
    **Observed 2026-12-23** (as in 15; the Test Explorer was dragged into the tab group docked at the bottom, which
    held the Output window and the Error List among others, and was the tab in front; a source file of the test
    project was changed on disk; the run was started with the first button of the Test Explorer's toolbar, which
    runs all tests):
    - **The Test Explorer stays in front, with the focus, from the click to the end of the run.** The Output window
      does not come to the front at any time, and no other window does. Captures 2026-12-23-18-11-45.png,
      2026-12-23-18-11-48.png, 2026-12-23-18-11-52.png, 2026-12-23-18-11-55.png, 2026-12-23-18-12-00.png and
      2026-12-23-18-12-07.png, in the order of the run.
    - **What the Test Explorer shows meanwhile.** Its status line says first that it waits for the build, then that
      the tests were found, with their number and the time that took, then that the run finished, with the numbers of
      tests, of passed, failed and skipped ones and the time. While it runs, the button that cancels is enabled and
      the run buttons are disabled, and a short line in the accent color moves below the status line. The main
      window's status bar turns to the accent color and says that a build started, and at the end repeats the
      sentence of the finished run. During the build the tab of the Error List reads "Error List ...".
    - **The Output window, looked at after the run** by a click on its tab, shows the output "Build" with the text of
      the test project's build. Before the run, in a session in which nothing had been built, its list had no output
      chosen and the window was empty. So the build of a run chooses "Build" in the Output window without showing
      the window. Capture 2026-12-23-18-12-45.png (the colors of the text and the framed lines at its end come from
      an extension of the operator's installation, not from the product).
    - **The run's own text is in the output "Tests"**, which the run does not choose: one line that the tests were
      found, one about the run settings, the lines of the test adapter and the line of the finished run. It is not
      emptied when a run starts: after the next run the text of this one still stood above. The list of outputs
      held "Build", "Build Order", "Package Manager", "Source Control - Git" and "Tests", and two more that belong
      to an extension and a service of the operator's installation. Captures 2026-12-23-18-13-00.png (the list
      open) and 2026-12-23-18-13-14.png.
    - **For comparison, a build that the user starts.** With the Test Explorer in front of the same group and the
      focus in the editor, Build Solution (F6 in the operator's profile) brought the Output window to the front of
      the group at once, over the Test Explorer, without giving it the focus; it first showed the output that was
      chosen ("Tests") and then changed to "Build". Captures 2026-12-23-18-13-38.png and 2026-12-23-18-13-44.png.
      The option that decides whether a build shows the Output window was not looked at.
    TESTEXP-032 and TESTEXP-037 say this now.
17. A run whose build fails, in the same arrangement: what comes to the front, and what does the Test Explorer say?
    **Observed 2026-12-23** (as in 16; the changed source file called a method that does not exist):
    - **The Error List comes to the front of the tab group, over the Test Explorer, and gets the focus** (its title
      bar has the accent line). It was there in the first capture, about 1.5 s after the click, with the compiler's
      error in its list. No message box and no other window appears, and the Output window stays behind. Captures
      2026-12-23-18-14-09.png (before the click), 2026-12-23-18-14-11.png, 2026-12-23-18-14-14.png and
      2026-12-23-18-14-44.png.
    - **The main window's status bar** says in one sentence that the test run is given up because the build failed
      and that the build's output has more.
    - **The Test Explorer**, shown again by a click on its tab, has the same sentence in its status line. The results
      of the run before are all still there and drawn as before (five passed, with their durations); the counters
      are unchanged; the run buttons are enabled again. At the right of the status line the number of warnings went
      from 0 to 1, the number of errors stayed 0. Capture 2026-12-23-18-15-04.png.
    - **The Output window**, looked at afterwards, shows "Build" with the failed build's text. The output "Tests"
      got three lines for this run: the sentence of the status line, a line that names the option which changes
      this behavior (in the options under Projects and Solutions, Build and Run: what to do on a run when the build
      has errors), and the first sentence once more. Captures 2026-12-23-18-15-09.png and 2026-12-23-18-15-35.png.
    TESTEXP-032 says this now. Not in it: the aborted run counts as one warning at the right of the status line (see open
    question 7).
18. Which red do the links of a stack trace have (TESTEXP-052)? None was measured, the theme has no red for links,
    and red text means not implemented in Rustide (THEMEDARK-108). Default: the theme's link color (THEMEDARK-177),
    like the link of the source line.
19. What exactly does the product leave out of a stack trace (TESTEXP-052)? Default: only the entries whose method is
    in a namespace of a test framework or of the test platform. What the runtime wrote of how the test was called,
    below the test's own method, stays as plain text.
20. What do the hints above tests and tested methods show in each state, and what is in the box behind them (TESTEXP-080
    to TESTEXP-082)?
    **Observed 2026-12-30** (Visual Studio 2022, main window of 1920 × 1040 px at 100% display scale, dark theme, editor
    zoom 99%; a sample of our own with an xunit project of ten tests; captures in
    `plan/inspiration/observer-2026-12-30-afternoon/`):
    - **Before the Test Explorer has found the tests** nothing stands there but the references, although the solution
      was built (2026-12-30-14-28-29.png). After the first run the glyphs came late: they were missing about 25 s after
      its end and were there half a minute later.
    - **Above a test** stands only the glyph, about 9 px, then "|" and the references. A green disc with a tick is
      passed, a red disc with a cross failed, a yellow triangle skipped, a blue disc with an exclamation mark not run
      (2026-12-30-14-30-13.png, 2026-12-30-14-33-01.png, 2026-12-30-14-34-17.png). A `[Theory]` with one failed case of
      three has the red one. The class has no glyph.
    - **Under the pointer:** the hand, and a tooltip with the state in two or three words and the keys Alt+1
      (2026-12-30-14-30-40.png). Alt+1 opens the box of the test with the caret.
    - **Above a method or property that tests call** stand the references, "|", the glyph and, for example, "1/3
      passing" (2026-12-30-14-34-02.png). The words "0/3 passing" stand there too when no test has run, with the blue
      glyph. The keys named in the tooltip are Alt+5 there. The glyph is that of the worst result: red with one failed,
      one skipped and one passed.
    - **Which tests count:** only those that call the member in their own body, a skipped one too. Each case of a theory
      counts: "0/3 passing" above `Size`, which one theory with three cases calls. `Total` is also used by other tests
      through `Size` and through a class of another library; those did not count. A method that only other methods call
      has no part for tests.
    - **An edit changes nothing:** after a changed line in a test, a new line and saving, the glyph stayed as it was,
      and the tooltip still said that the test passed (2026-12-30-14-32-19.png). There is no look for "out of date".
    - **While a run goes on** the hint has no look of its own: it keeps the last result until the new one arrives, seen
      every four seconds through a run (2026-12-30-14-32-27.png). Above a method it changes with each result that comes
      in, before the run is over (2026-12-30-14-33-45.png: the triangle of the skipped test while the slow one still
      ran).
    - **The box of a test** is 700 px wide and 158 px high, with the colors and the triangle of the list of references
      (REFHINT-050). At the top stand the glyph and the full name, then the duration, and for a failed one a section
      "Message", which can be folded, with the text; for a skipped one the reason stands there. What does not fit
      scrolls. Below stand the links "Run", "Debug" and "Show in Test Explorer" with lines between them; a failed one
      has one more for an AI service. At the top right is the button that moves the box into a window
      (2026-12-30-14-30-43.png, 2026-12-30-14-30-47.png, 2026-12-30-14-34-20.png).
    - **The box of a theory** has no list of its cases but a summary: the name, the number of tests, the total duration
      and the number of each result, and more below that has to be scrolled to (2026-12-30-14-30-58.png).
    - **The box of a tested method** is a table with a glyph, "Test" and "Duration", 19 px a row and as high as its
      rows, sorted failed, skipped, passed. Not run ones have no duration. Durations stand in ms, 9040 ms for 9 s, while
      the box of the test says 9 sec. The links are "Run All" and "Debug All", and "Run" and "Debug", which are dimmed
      until a row is chosen (2026-12-30-14-33-22.png, 2026-12-30-14-34-03.png). A double click on a row opens the test
      with the caret at the beginning of the line of its declaration (2026-12-30-14-34-06.png).
    - **Esc**, or a click into the text, closes the box. A click also sets the caret.
    - **Run and Run All** leave the box open. The links that start something are dimmed until the run is over, the rows
      keep their old state, and all rows change and are sorted again at the end (2026-12-30-14-33-41.png,
      2026-12-30-14-34-02.png). The box of a single test keeps its old content meanwhile. Run brought the Test Explorer
      to the front, which had been closed before (2026-12-30-14-31-08.png).
    - **Show in Test Explorer** did not choose the test here: the Test Explorer, whose list was folded, showed an error
      of the product in its status line (2026-12-30-14-34-27.png). Not a model.
    - Not tried: the two links that debug, because a debugging session rearranges the windows.
    Differs from TESTEXP-082: it lists for a test the links but no summary for a theory, and it says nothing of skipped
    tests, which stand between failed and passed ones.
