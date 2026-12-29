# Performance budgets

`cargo xtask perf` checks the performance budgets in `perf/budgets.toml` (AGENTS.md rule 46). A budget is a limit on a measured
value in a release build: typing latency, scrolling, the work the UI thread does for a Git state, and the other targets the
specs record. The measurements are not unit tests: they take minutes and depend on the machine, so they run here and not in `cargo nextest`
(AGENTS.md rules 41 and 46).

Run it in a shell where `build/environment.ps1` has been dot-sourced:

```powershell
cargo xtask perf
```

The task:

1. reads and checks `perf/budgets.toml`;
2. makes sure the reference set under `temp/perf/references/` exists (generating it when it is missing or out of date);
3. builds the measurement harness (`apps/rustide/examples/perf.rs`) in release mode and runs the modes the measured budgets
   need;
4. compares every measured value with its target and prints a table;
5. exits non-zero when a measured budget was exceeded or when a measured budget has no value the harness should have reported.

A budget marked `status = "not_measured"`, or one the harness could not measure on this platform (with a reason), is printed as
`NOT MEASURED` and never as passed (AGENTS.md rule 53). A budget whose `platforms` do not include the current platform is
printed as `NOT APPLICABLE`.

## `budgets.toml`

Each `[[budget]]` table has:

| Key | Meaning |
|---|---|
| `id` | Stable identifier, unique in the file, printed in the report. No white space. |
| `description` | What is measured, in one sentence. |
| `source` | The spec requirement or rule that sets the target (`AGENTS.md rule 46`, `GITBASE-021`, ...). |
| `measurement` | The key the harness reports the value under. Unique in the file. |
| `target` | The limit the measured value must not exceed, in `unit`. Required for `status = "measured"`; left out for a `not_measured` budget when no spec records a target yet. |
| `unit` | `ms`, `seconds`, `frames` or `MB`. The harness reports a measurement in the unit of its budget. |
| `platforms` | Non-empty list of `windows`, `linux`, `macos`. |
| `status` | `measured` or `not_measured`. |
| `reason` | Why the budget is not measured yet. Required for `not_measured`, not allowed for `measured`. |

The harness prints one JSON object per mode: `{"measurements": {"key": number, ...}, "not_measured": {"key": "reason", ...}}`.
`cargo xtask perf` merges the modes, refusing a measurement reported twice.

## Reference set

The reference files are generated, never committed, under `temp/perf/references/` (`temp/` is gitignored). The generator lives in
`build/xtask/src/reference_files.rs`. Its content is deterministic: a fixed SplitMix64 seed shapes every file, and a marker file
(`manifest.txt`) records the sizes and the format version, so a later run reuses the set and a changed size or version generates
it again. Delete `temp/perf/references/` to force regeneration.

| Path | What it holds |
|---|---|
| `files/large.cs` | One C# file of 100,000 lines, the large typing and scrolling reference. |
| `files/typical/file_0000.cs` ... | Eight C# files of 400 lines, the typical typing and scrolling references. |
| `solutions/thousand/` | A `.slnx` solution with 1,000 projects and their project files, for the Solution Explorer budgets that are not measured yet. |
| `repos/repo-100k/` | A Git repository with 100,000 tracked files in one commit (`src/s00/file_00000.cs` ...), plus an untracked `Solution.slnx` excluded through `.git/info/exclude` for opening the solution in Git measurements. |

`repo-100k` starts clean. The save measurement edits one tracked file and restores its original bytes afterwards.
Generating the reference repository writes 100,000 files and commits them once, which can take a few minutes on Windows; later
runs reuse it.

## Measurements

All modes run in release builds (`cargo run --release --example perf`) in the headless test application context (`gpui`'s
`TestAppContext`): a deterministic platform with no window manager and no GPU. Frame times therefore cover the editor and window
work Rustide itself does — event handling, state updates, layout, prepaint and paint into the gpui scene — and not the platform's
GPU rasterization or presentation. Background executor tasks run on the test scheduler in the same process; each measurement
says below how background work is kept apart from what is timed.

### `editor` — `editor.typing.p99_ms`, `editor.scrolling.dropped_frames`, `editor.long_line.frame_p99_ms`

- **Typing.** The harness opens the large file and each typical file in the real text editor view with the real C# syntax support
  (`register_csharp`, no language host), settles structure and syntax classification, and then sends one keystroke (`a`) at
  positions spread from the bottom of the file to the top. Each sample is the wall time of `TestAppContext::dispatch_keystroke`
  for that keystroke: key handling, the effects it triggers, and the window frame drawn from it (layout, prepaint and paint). The
  background executor is not ticked during the sample, so a classification task scheduled by the edit is not part of the sample;
  it is drained only when the mode moves on to the next file. There are 120 samples on `large.cs` plus 8 on each of the 8 typical
  files (184 total). The budget compares the 99th percentile with 16 ms.
- **Scrolling.** In a fresh shell, the harness opens each reference file, settles it, and sends wheel events that scroll 10 lines
  per step: 120 steps on `large.cs` and 20 on each typical file (280 steps). Each step is timed from `simulate_event` until the
  resulting frame has been drawn, including the event's dispatch and draw; the scroll position is checked to have moved on the
  large file. A step drops a frame when it takes longer than one 60 Hz frame (16.67 ms); the budget is zero dropped frames.
- **A long line.** In a fresh shell with `editor.brace-pair-colorization` on, the harness writes `long_line.cs` beside `large.cs`, a
  C# file whose only line has 1,000,000 characters, nearly half of them brackets, opens and settles it, puts the caret into the
  middle of the line and sends 120 wheel events that scroll 10 columns to the right. Each is timed as the other scroll steps are, and
  the 99th percentile is compared with 16 ms (BRACKET-031). Typing in such a line is not measured.

### `editor-host` — `editor.typing.unresponsive_host_p99_ms`, `editor.opening.colors_asked_ms`

**Opening.** The harness opens the large file with a `FakeLanguageService` and lets its virtual clock go on in steps of 5 ms until
the service has been asked to classify something. The time on that clock is the pause that the editor makes on its own
(SYNTAX-093), without any work, so it is the same on every machine. What the language host then needs is not part of it.

**Typing.** The same large-file typing measurement, but C# files get a `FakeLanguageService` whose `classify` answers are held and never
arrive. After opening the file, the harness settles the editor until a classify request is pending (`classify_calls` is not
empty), then types 120 keystrokes the same way. The 99th percentile of the keystroke-to-frame times is compared with 16 ms:
completing frames while the language service owes an answer shows that the typing path does not wait for the host.

### `task-list` — `task_list.typing_p99_ms`

The same large-file typing measurement with the Task List registered and shown below the editor (TASKLIST-024). The setting
`task-list.tokens` holds the one token `Member`, with which the comment above each member of `large.cs` begins, so the list holds
a task for every member of the file. The harness opens the file, shows the Task List with `view.task-list`, lets the list look
through the document, and checks that the window is shown, that the list has finished looking and that `view.next-task` goes to
a task, which fails while the list is empty. It then gives the focus back to the document and types 120 keystrokes the same way
as the `editor` mode. Each sample therefore includes what the Task List
does on the UI thread for an edit: noting the edit, by which its tasks stay on their lines, and drawing its rows again. Looking
through the document again happens in the background after a pause and is not part of a sample, as with classification. The 99th
percentile is compared with 16 ms.

### `breakpoints` — `breakpoints.typing_p99_ms`, `breakpoints.typing_in_session_p99_ms`

Typing above 10,000 breakpoints (BREAKPOINT-070). The harness writes 20 C# files with 500 statements each into a temporary folder,
opens all of them, and adds a breakpoint on each statement with one import. It then types 120 keystrokes in one of the documents the
same way as the `editor` mode. For the second value it does the same in a debugging session with a fake debugger, once that has
bound every breakpoint. Each sample includes moving the breakpoints and marking them again. The Breakpoints window is not open.
Both 99th percentiles are compared with 16 ms.

### `immediate-window` — `immediate_window.huge_answer_ui_work_ms`, `immediate_window.long_line_keys_p99_ms`

Huge answers in the Immediate window (IMMEDIATE-005), in a debugging session with a fake debugger whose program is paused.

- **`immediate_window.huge_answer_ui_work_ms`.** The harness runs three inputs, whose answers are 2.3 million short lines, 9,990 lines
  of 1,500 characters and one line of 15 million characters. The work in the background is run first and apart. The value is the
  longest single piece of work on the UI thread that is left, with the frame drawn from it, compared with 16 ms.
- **`immediate_window.long_line_keys_p99_ms`.** With the caret in the line of the last answer, which is shown in part, the harness
  presses 120 keys that move the caret and select. Each sample is the time from the key to the painted frame. The 99th percentile is
  compared with 16 ms.

### `git-real` — `git.first_state_ms`, `git.save_to_row_ms`

A headless Rustide shell with the real `GitService`, the Git Changes window and the installed `GitProgram`, against
`repos/repo-100k`.

- **`git.first_state_ms`.** Wall-clock time from dispatching `file.open-project-solution` for the reference repository's
  solution until `git.repository` reports `status = "ready"` with no read running. That covers the solution load, the Git read
  (version check, repository lookup, status of 100,000 files, commits), the background tree build and the window taking over the
  state. The budget is 5 seconds.
- **`git.save_to_row_ms`.** With the file system caches warm from the first read, the harness opens `src/s00/file_00000.cs` in the
  editor, inserts a line through the editor command and dispatches `file.save`, and lets the save finish. The editor's write of
  the file to disk, with its flushes, is not part of this Git budget: the clock starts when the save has completed and the Git
  service has been told that a file was saved, which is when the pause of GITBASE-013 begins. Wall-clock time then runs until
  `git.repository` is ready after the read that the save caused and the first rows of `git.changes` include the saved file's
  row. The service waits the pause of GITBASE-013 (half a second, or as long as the last read took) on the deterministic test
  clock, which does not advance in real time; the harness advances that virtual clock in 5 ms steps until the service starts its
  read and adds the virtual time it waited to the wall-clock result. The pause of GITBASE-013 is therefore included. The budget
  is 1 second (1000 ms).

### `git-state` — `git.ui_thread_state_work_ms`, `git.memory_100k_changed_files_mb`

A headless Rustide shell with the real `GitService` and Git Changes window, whose repository reader is a fake answered by the
harness with an empty snapshot first and then a snapshot of 100,000 modified files in the reference repository's layout.

- **`git.ui_thread_state_work_ms`.** The UI-thread work of taking over the 100,000-file state, consisting of:
  - `measure_state_takeover` (feature `perf` of `rustide-git`): the time of `ChangesView::follow_trees` and of building
    `TreeRowSource`, the two things the Git Changes window's observer does on the UI thread when the service shows a new state
    (the trees themselves are built before that and are reported separately, not timed as UI work);
  - the median of three `window.refresh()` redraws of the main window with the 100,000-row Git Changes tree shown, i.e. the
    frame drawn only from the visible rows.

  The budget is 16 ms.
- **`git.memory_100k_changed_files_mb`.** The increase in the process's resident working set (`resident_memory_bytes`, Windows
  `GetProcessMemoryInfo`) from the empty state to the 100,000-file state after it has been taken over and drawn: the snapshot,
  its trees and the visible rows. It is an approximation: it includes allocator slack and whatever else the process holds at
  that moment, and it is not the heap size of the state alone. On platforms without a resident memory reading the harness reports
  this measurement as not measured with that reason. The budget is 100 MB.

### `memory-profiler` — `memory_profiler.*_1m_*`

The real `MemoryProfiler` with its threads, its temporary file and its analysis takes a snapshot of a made heap (MEMPROF-131). The
runtime is the `FakeHeapRuntime` of the tests, which sends the events of a heap with 1 million objects of 5,000 types and 2.5
million references: a tree of owners, a linked list, an array with a hundredth of all objects, and references back to owners, to
neighbors and to a few objects that many know. That stands for most programs. The heap is the same in every run.

A second snapshot is of a **scattered heap**: the same but for 1.5 million references, which go anywhere at random. It stands for
the hard case, a program whose objects refer to others all over its memory, such as large graphs and caches: the processor seldom
has the next object in its cache. Only all retained sizes are measured of it, with a budget of their own.

- **`memory_profiler.types_1m_ms`** and **`memory_profiler.retained_sizes_1m_ms`.** Wall-clock time from when the snapshot
  leaves the stage in which the runtime tells its objects, until its types are there and until it is complete. The harness looks
  every millisecond. How fast the made runtime sends is not part of it. The budgets are 0.5 and 2 seconds.
- **`memory_profiler.scattered_retained_sizes_1m_ms`.** The same time until the snapshot of the scattered heap is complete. The
  budget is 3 seconds.
- **`memory_profiler.most_memory_1m_mb`.** By how much the resident working set of the process grows at the most in the same
  time, above the least that it had before. That is an approximation, as in the `git-state` mode, and Windows only like there.
  The budget is 150 MB.
- **`memory_profiler.sorted_objects_1m_ms`** and **`memory_profiler.what_holds_1m_ms`.** The objects of the largest type sorted by
  what they retain, and What Holds It for the slowest of 20 of these objects. The budget is 0.1 seconds for each.

### `comparison` — `comparison.*_100k_ms`

The engine that finds the differences between two versions of a text (COMPARE-110), without a window: `TextComparison::try_new` on
made texts of 100,000 lines, with white space at the ends of lines ignored, which is the more work. Reading the texts is not part of
it. Each comparison runs five times and the slowest counts.

- **`comparison.all_differences_100k_ms`.** 1,000 differences spread over the texts, by line and by word: changed lines, by
  themselves and three together, and removed ones. The budget is 300 ms.
- **`comparison.nothing_equal_100k_ms`.** Two texts without an equal line. The budget is 1 second.

### `comparison-view` — `comparison_view.*`

The tab with both of those texts, 1,000 differences between them, in the main window of the editor shell (COMPARE-110). The file is
open in the editor before, and the earlier text is given, so reading either is not part of it.

- **`comparison_view.open_100k_ms`.** From opening the comparison to the end of the update that draws both texts, five times; the
  slowest counts. The budget is 100 ms.
- **`comparison_view.new_differences_100k_ms`.** After an edit in the right text, the pause on the virtual clock and the work on the
  real one until the new differences are drawn. The work of the background runs on one thread here, so the file is one of no
  language: with one, the time would be mostly that of reading the whole file for its colors, which a user does not wait for. The
  budget is 350 ms.
- **`comparison_view.typing_p99_ms`.** 120 keys in the right text, spread over its lines. The budget is 16 ms.
- **`comparison_view.dropped_frames`.** 120 wheel steps over the right text; the left one goes along. The budget is 0.
- **`comparison_view.next_difference_100k_ms`.** 60 times to the next difference, each to its painted frame; the slowest counts.
  The budget is 50 ms.
- **`comparison_view.mode_change_100k_ms`.** 60 changes between the four modes, each to its painted frame; the slowest counts.
  The budget is 50 ms.
- **`comparison_view.undo_last_100k_ms`.** Undoing the only difference between two texts whose lines end otherwise, so that the
  line break of every line changes with it (COMPARE-086), five times; the slowest counts. The budget is 50 ms. The step is
  worked out in the background while the difference is on the screen, and the clock starts once that is done. Whoever undoes
  the difference sooner, within the first half second or so, waits until it is worked out on the spot, about 340 ms; that is
  not measured.

### `annotations` — `annotations.*`

The tab of Blame (Annotate) for a file of 100,000 lines in the main window, with the real Git service and a fake reader that names
another commit for each line, so that every line has a note of its own (GITLINK-040, GITLINK-043, GITLINK-044). All notes are there
before anything is timed.

- **`annotations.drawing_p99_ms`.** 120 times `edit.go-to-line`, spread over the text, each to the end of the update that draws the
  lines there with their notes. The budget is 16 ms.
- **`annotations.dropped_frames`.** 120 wheel steps over the text. The budget is 0.

### `rename` — `rename.*`

An open rename in the main window, of a name that stands at 10,000 places of a text of 100,000 lines (RENAME-011, RENAME-012). A fake
language service tells the places.

- **`rename.first_marks_100k_ms`.** From the answer with the places to the end of the update that draws their marks. The places are
  worked out in the background, so nobody waits; the budget of 500 ms keeps that short.
- **`rename.typing_100k_p99_ms`.** 200 keys in the box, letters and Backspace, each to the end of the update that draws the new name at
  the places in view. The budget is 16 ms.

## Following objects (MEMPROF-132)

The setting `memory-profiler.follow-objects` is off until these two were measured. They are run by hand and have no budget yet.

**The work in Rustide.** `perf/following/follow_objects.rs` follows 1,000,000 objects of 64 bytes through 1,000 collections and
compares them one by one. Each collection looks at one of 16 parts of the heap, frees one of 200 objects there, and in every fourth
round moves the others together. Only the work on what a collection tells and the comparison are timed, not making it up.

```powershell
cargo run --release -p rustide-heap-snapshot --example follow_objects
```

**The cost for the program.** `perf/following/AllocatingProgram.cs` allocates as fast as it can for 12 rounds of 10 seconds and
prints after each how many objects a second it made and how long its collections have stopped it. After round 4 start
`listen_to_program` in a second shell with the number that the program printed, for 40 seconds. It listens as the Memory
Profiler does. Compare the rounds without a listener with those that had one from their beginning to their end.

```powershell
dotnet run -c Release perf/following/AllocatingProgram.cs
cargo run --release -p rustide-process-diagnostics --example listen_to_program -- <process> 40
```

Build `listen_to_program` before starting the program, so that the build does not take time from it. When it says that it ended
early, the runtime told too much or left something out; the rounds up to then still count.

## Recording allocations (MEMPROF-132, MEMPROF-133)

The setting `memory-profiler.record-allocations` is off until its cost was measured. Both are run by hand and have no budget yet.

**The work in Rustide.** `perf/allocations/ask_about_allocations.rs` records 1,000,000 samples with 30 calls each and asks for the
types, the methods, the namespaces, the calls and the callers. The target is 0.5 s for a question, the first one together with
"putting them together".

```powershell
cargo run --release -p rustide-heap-snapshot --example ask_about_allocations
```

**The cost for the program.** Do the same with `AllocatingProgram.cs` as above, and with `listen_to_allocations` as the listener.
When it tells of missing events, the program allocates faster than the runtime can tell. It also prints the largest types, the
most frequent ways to an allocation with the names of their methods, and how many calls have no name, to compare with what the
program really does. The numbers of 2026-12-30 are in MEMPROF-132 and MEMPROF-133.

```powershell
cargo run --release -p rustide-process-diagnostics --example listen_to_allocations -- <process> 40
```

## Not measured yet

The budgets of MEMPROF-131 for 10 million objects, and those for snapshots in files, are in `budgets.toml` with the reason why they
are not measured.

The Solution Explorer, shell and file-change budgets from `plan/TODO.md` section 7 are listed in `budgets.toml` with
`status = "not_measured"` and the reason each is missing (no harness for the real window, the Solution Explorer over the
1,000-project reference solution, MSBuild project evaluation through the language host, searching, a burst of disk changes, or
dragging a tool window). None of them is reported as passed.

`cargo xtask perf` has been run on Windows only so far. Resident memory is read only on Windows (`rustide-platform`); Linux and
macOS report that budget as not measured until the reading is implemented there. The reference generator and the harness use
only portable code, so the other platforms are expected to work once the reading exists, but they have not been run yet.
