# Memory Profiler

Observed in: nothing was operated. The product that this feature takes after is known only from its maker's public pages
and the pictures on them, read on 2026-12-25; it was not downloaded, installed or started
Observer: agent session, 2026-12-25
Sources: named by their letter and number below

**The product, public pages of its maker** (P). `H/` stands for `https://www.jetbrains.com/help/dotmemory/`. A P with
"picture" means that the fact was seen on a picture of that page. Some of the pictures show older versions.

| | Page | About |
|---|---|---|
| P1 | `H/Getting_Started_with_dotMemory.html` | first steps, basic terms |
| P2 | `H/How_to_Find_a_Memory_Leak.html` | finding a leak, step by step |
| P3 | `H/Snapshot_View.html`, `H/Inspections.html` | overview of a snapshot, automatic findings |
| P4 | `H/Heap_Fragmentation.html` | how full the heaps are |
| P5 | `H/Analyzing_an_Object_Set.html`, `H/Type_List.html` | sets of objects, list of types |
| P6 | `H/Retained_by.html` | dominators, their charts |
| P7 | `H/Similar_Retention.html` | grouping by similar paths |
| P8 | `H/Instances.html` | list of objects |
| P9 | `H/Generations.html` | grouping by generation |
| P10 | `H/Creation_Stack_Trace.html`, `H/Back_Traces.html` | which code created the objects |
| P11 | `H/Analyzing_an_Instance.html` | one object, marks, export |
| P12 | `H/Outgoing_References.html`, `H/Incoming_References.html` | fields and references of one object |
| P13 | `H/Key_Retention_Paths.html`, `H/Shortest_Paths_to_Roots.html` | what keeps one object |
| P14 | `H/Analyzing_GC_Roots.html` | kinds of roots |
| P15 | `H/Comparison_View.html`, `H/Cross-Workspace_Comparison_View.html` | comparing |
| P16 | `H/Analysis_Overview_Page.html`, `H/Controlling_Profiling_Process.html` | time line, controls, snapshots, live findings |
| P17 | `H/dotMemory_Profiler_Options.html`, `H/Profile_Standalone_Application.html`, `H/Profile_Running_Process.html` | starting and attaching |
| P18 | `H/Analyze_Memory_Allocation.html`, `H/How_to_Optimize_Memory_Traffic.html` | allocations |
| P19 | `H/Importing_Process_Dumps.html` | dumps |
| P20 | `H/Working_with_dotMemory_Command-Line_Profiler.html`, `H/API_Reference.html` | command line, use from code |
| P21 | `H/Working_with_Workspaces.html` (as summarized by a search) | where sessions are kept |
| P22 | `H/First_Look_at_the_dotMemory_s_User_Interface.html` | the areas of the window |
| P23 | `H/What_s_New_in_dotMemory.html`, `H/Introduction.html`, https://www.jetbrains.com/dotmemory/features/ | list of features by release, systems |
| P24 | https://www.jetbrains.com/help/dotmemory-unit/Introduction.html | memory checks in tests |

**.NET, public documentation and sources under the MIT license** (N). `R/` stands for
`https://github.com/dotnet/runtime/blob/main/`, `D/` for `https://github.com/dotnet/diagnostics/blob/main/`.

| | Page | About |
|---|---|---|
| N1 | https://learn.microsoft.com/dotnet/core/diagnostics/dotnet-gcdump | heap snapshots from events, their limits |
| N2 | https://learn.microsoft.com/dotnet/fundamentals/diagnostics/runtime-garbage-collection-events | events of garbage collections |
| N3 | `R/src/coreclr/vm/ClrEtwAll.man` | content of every event of the runtime |
| N4 | `R/src/coreclr/vm/eventtrace_gcheap.cpp`, `R/src/coreclr/vm/eventtrace_bulktype.cpp`, `R/src/coreclr/vm/gcenv.ee.cpp` | when and how the heap is told |
| N5 | `D/documentation/design-docs/ipc-protocol.md` | the diagnostics connection |
| N6 | `D/src/Tools/dotnet-gcdump/DotNetHeapDump/` | how the public tool reads the events and writes `.gcdump` |
| N7 | https://learn.microsoft.com/dotnet/core/diagnostics/eventpipe | streams of events, rights, lost events |
| N8 | https://learn.microsoft.com/dotnet/core/diagnostics/dotnet-dump | dumps |
| N9 | `R/docs/design/coreclr/botr/xplat-minidump-generation.md` | how a dump is made on Linux and macOS |
| N10 | https://github.com/microsoft/clrmd (`doc/GettingStarted.md`, `ClrHeap.cs`, `ClrObject.cs`, `ClrRootKind.cs`) | reading dumps |
| N11 | `R/docs/design/features/RandomizedAllocationSampling.md` | samples of allocations |
| N12 | https://learn.microsoft.com/dotnet/core/deploying/native-aot/diagnostics | programs compiled ahead of time |
| N13 | https://github.com/microsoft/perfview/blob/main/src/TraceEvent/EventPipe/NetTraceFormat.md | format of the stream |
| N14 | Georgiadis, Tarjan, Werneck: Finding Dominators in Practice, https://doi.org/10.7155/jgaa.00119 | dominators |
| N15 | `R/src/coreclr/vm/eventtrace_gcheap.cpp`, `R/src/coreclr/vm/gcenv.ee.cpp`, `R/src/coreclr/gc/plan_phase.cpp`, `R/src/coreclr/gc/relocate_compact.cpp`, `R/src/coreclr/gc/gcrecord.h` | which survivors a collection tells, and in which order |

## Summary

The Memory Profiler shows what fills the memory of a .NET program and, above all, what keeps it from being freed. The
user takes a snapshot of all objects, takes another one later, sees which types have grown, and follows one of the
objects that should be gone back to the static field, local variable or handle that still holds it. It works with a
program that is being debugged, with any other running .NET program of the user, and later with files. It is also what
Diagnostic Tools opens for its snapshots ([diagnostic-tools.md](diagnostic-tools.md), DIAGTOOLS-080 to DIAGTOOLS-083):
there is one snapshot, one reader and one set of views.

Every requirement names its source in parentheses: **documented** with the letters above, **picture** with the page it is
on, or **decision** for a choice of Rustide. Documented and seen facts say what the product does; where Rustide does it
otherwise, the text says so.

## Stages

Each stage is useful by itself.

| Stage | What the user can do after it |
|---|---|
| 1 Find a leak | take snapshots of a program that is debugged or runs, compare two by type, list the objects of a type, see what holds one and how much it keeps |
| 2 Understand a snapshot | overview, sets of objects with a trail, namespaces, dominators with charts, generations, similar retention, references of an object; save and open files, open `.gcdump` |
| 3 Follow a program | start a program with the profiler, live graph by generation, collections and snapshots by button or condition, new, dead and surviving objects one by one |
| 4 Look into objects | values of fields, texts of strings, names of the referring fields, automatic findings, dumps, .NET Framework |
| 5 See who allocates | allocations over a stretch of time by type, method and call, with samples |
| 6 Extras | marks, export, snapshots from the command line |

## Words

- **Snapshot**: all objects of a program at one moment with their types, sizes and references, and the roots.
- **Heap**: the memory in which the runtime keeps objects. **Generation 0, 1, 2**: objects by how many collections they
  have survived. **Large**, **pinned** and **frozen** objects have parts of the heap of their own.
- **Root**: something outside of the heap that holds an object: a local variable, a static field, a handle.
- **Path**: a chain of references from a root to an object.
- **Dominator** of an object: an object that every path to it goes through. The nearest one is its **direct** dominator.
- **Retained size** of an object: its own size and that of everything it dominates, which is what would be freed with it.
- **Set**: objects that belong together, such as all of one type. **Subject**: the set or the one object looked at.
- **Trail**: the subjects one after the other by which the user has come to the present one.
- **Memory session**: a program being profiled, with its snapshots.
- **Dump**: a file with the memory of a process, made by the operating system or the runtime.

## Requirements

### Where it is

- **MEMPROF-001** (stage 1) — **Our name is Memory Profiler** (decision, AGENTS.md rules 15, 16 and 19). Names, icons, longer texts and the
  colors of the product are not used. All colors, sizes and fonts come from the theme.
- **MEMPROF-002** (stage 1) — **A document**, "Memory Profiler", in the tabs of the editor, one for each memory session (decision; the
  product has a window with a tab for each analysis, P22). Snapshots need the width of a document, not of a tool window.
  Its glyph, a memory chip with a curve in it, stands at the row in the Debug menu and in the list of open documents
  (DOCWELL-030); that of Take Snapshot is a camera (decision, 2026-12-26).
- **MEMPROF-003** (stage 1) — **Its areas** (picture P22): at the left, over the whole height, the trail (MEMPROF-060); right of it, from top
  to bottom, a row of buttons with the views of the present subject, of which the chosen one is highlighted; one line of
  text that says what the view shows; a row with a filter box and Clear; and the view. The trail is about a quarter of the
  width (picture P22) and a splitter changes that (decision). From stage 3 on the first block of the trail stands for the
  session and leads to its page (MEMPROF-017), which has the snapshots; they are no longer a list at the side (decision,
  2026-12-29).
- **MEMPROF-004** (stage 1) — **Three ways to open it** (decision): Debug > Memory Profiler (`debug.memory-profiler`); Take Snapshot
  and the numbers of a snapshot in Diagnostic Tools, which open this document on that snapshot; from stage 2 on, opening
  a snapshot file as any other file. Without a session it says so and offers the programs of MEMPROF-011. The command
  shows the document of the program that is debugged. When that is in front already, or no program is debugged, it shows
  the one document without a session, with the list made anew, so that another program can be chosen (decision). Take
  Snapshot in Diagnostic Tools does the same once it is built there (DIAGTOOLS-081).
- **MEMPROF-005** (stage 1) — **One table for DIAGTOOLS-083 and here** (decision). Where the two differ in the names of columns, those
  of MEMPROF-050 hold. The switch Show Just My Code of DIAGTOOLS-083 is the grouping and filter of MEMPROF-061 and 062.
- **MEMPROF-006** (all stages) — **What is not built yet** is in the not-implemented red (AGENTS.md rule 30). Views that a snapshot cannot
  have, such as values in one that was told by events, are something else: they are dimmed and say why (decision).
- **MEMPROF-007** (stage 1) — **The columns of the tables** are arranged by the user as in every list
  ([../shell/list-columns.md](../shell/list-columns.md)): their widths and their order, and which are shown. Each kind of
  table, that is the programs, the types, the objects, the comparison, the generations, what an object refers to, what
  refers to it, a path and the merged paths, has its own arrangement, which holds for all documents and is kept in a
  setting: `memory-profiler.program-columns`, `memory-profiler.type-columns`, `memory-profiler.object-columns`,
  `memory-profiler.comparison-columns`, `memory-profiler.generation-columns`, `memory-profiler.reference-columns`,
  `memory-profiler.holder-columns`, `memory-profiler.path-columns` and `memory-profiler.merged-path-columns`. The commands of LISTCOL-011 are there for each,
  `memory-profiler.move-type-column` and `memory-profiler.set-type-column-width` and so on, and one more shows or hides
  a column, `memory-profiler.toggle-type-column`. They work whichever table is in view, also without any. The menu of a
  heading and that of a row have Show Columns with a check mark for each shown column. The first column, Type or Name, says
  what a row is and cannot be hidden. It takes the rest of the width and never gets narrower than about 200 pixels, so that
  it can be read in a narrow document too; the list then scrolls to the side (decision, 2026-12-25).
  The dominators and the groups of similar objects have theirs in `memory-profiler.dominator-columns` and
  `memory-profiler.similar-retention-columns` (decision, 2026-12-29).
- **MEMPROF-008** (stage 3) — **How sizes are written** (pictures of the operator; decision, 2026-12-29). Wherever a person reads a
  size it has a unit that fits it: below 1 KB whole bytes, such as "92 bytes", then KB with one digit behind the point, MB and
  GB with two. A unit is 1,024 of the one before it, as in the legend of the graph, which itself always counts in MB. What
  would be rounded up to 1,024 of a unit is 1 of the next. That holds in the tiles, the comparison, the trail, the
  overview with all its findings, the charts, the line about a box, the tables with all their columns of bytes, and in questions. The tooltip of a
  size, in the questions and at the graph excepted, says the exact number of bytes. The state of the Memory Profiler keeps
  the exact numbers of bytes, and only the text of a question is told to agents as a person reads it.
- **MEMPROF-009** (stage 3) — **Pages that scroll** (decision, 2026-12-29). The page of the session and the overview scroll as a
  whole when the document is too low for them, up to their very end, and have the scroll bar of the lists then. No part of them is
  squeezed or covers another one. The bar with the buttons of the session stays where it is. Over the graph the wheel
  does what MEMPROF-018 says.
- **MEMPROF-154** (stage 5) — **Names can be read in a narrow document** (decision, 2026-12-30). In every table with names the
  column of the names comes first and never gets narrower than MEMPROF-007 says, also in the two lists of the allocations,
  whose columns are not arranged by the user. When there is less room, the numbers move out of view at the right, and
  the list scrolls to the side. The views that have two parts beside each other, which are the allocations, the dominators and
  Similar Retention, have them so from a width of 1,000 pixels on. In less the second part goes below the first one, over the
  full width. The share of the first part is the same both ways, and its border can be dragged both ways. Rings that stand above
  a list scroll with it when both do not fit, and the list keeps the height of a few rows.

### Choosing a program

- **MEMPROF-010** (stage 1) — **The program of the debugging session** is used when there is one (decision). Its snapshots belong to the
  session and stay after its end. A program that is chosen from the list while it is debugged is that program too, so
  Take Snapshot is dimmed at its pauses. Attaching to a program that has its document already as the debugged one brings
  that to the front, so that there is never a second one which would miss its pauses and its end (decisions).
- **MEMPROF-011** (stage 1) — **Attach to a running program** (documented P17). A list shows the running .NET programs of the user: name,
  process number and start time (columns: decision). A program counts as one of .NET when its runtime offers the diagnostics connection
  (N5). A box above filters the list. Double-click or Attach begins the session (decision). A program that was started
  with `dotnet app.dll` has the name of its own file, `app.dll`, and not that of `dotnet`; its runtime tells it (N5), and is asked
  only while the list is shown (decision). The programs of Rustide itself are not in the list, and neither is what they have started in
  turn, such as the processes that MSBuild keeps for the next build and the server of the compiler, also when the program that started
  them has ended. What a person starts from Rustide to debug or to run stays in the list. This holds as far as the operating system tells
  what belongs together: on Linux and macOS a program that has begun a process group of its own is not known any more once the one that started it has
  ended, and on no system is what an earlier Rustide has left (decision).
- **MEMPROF-012** (stage 1) — **What cannot be attached to** is told in one line (decision): a program of another user (N7: the same user is
  needed), a program of .NET Framework before stage 4, one whose diagnostics are switched off. The product offers a
  button that asks for administrator's rights to show more (documented P17); Rustide does not, because it never runs with more rights
  than the user (decision).
- **MEMPROF-013** (stage 3) — **Start with Memory Profiler** (`debug.start-with-memory-profiler`), in the Debug menu, builds and starts the
  startup project without the debugger and profiles it from its first moment (documented P17 for starting; decision for the rest). Path, arguments, working folder and
  environment, which the product asks for in a wizard (documented P17), come from the launch profile that Start uses.
- **MEMPROF-014** (stage 3) — **From the first moment**: the runtime waits before it runs any code of the program until Rustide has
  connected and lets it go on (N5, a diagnostic port with "suspend"). If Rustide does not connect within 30 seconds of
  its own start of the program, the start has failed, says so and ends the program (decision).
- **MEMPROF-015** (stage 3) — **Programs that the program starts** (documented P17, with filters by name). Rustide lists the .NET programs among
  its children under it and profiles one of them when the user chooses it (decision). Filters by pattern are left out.
- **MEMPROF-016** (stage 3) — **An executable file that is not a project** can be started in the same way, by its path, arguments, working
  folder and environment (documented P17).

### The page of the session

- **MEMPROF-017** (stage 3) — **The page of the session** (decision of the operator, 2026-12-29) is what a session begins with. It has the
  whole room right of the trail, from top to bottom: the findings (MEMPROF-027) in one line; the graph (MEMPROF-021) over the
  whole width with its legend at the right; the strip with the whole time (MEMPROF-018); the heading "Memory Snapshots" with
  the box Show Unmanaged Memory; the snapshots as tiles (MEMPROF-019); and "Snapshot Comparison" (MEMPROF-046). The first
  block of the trail, with the name and number of the program, is always there and leads to the page from every view
  (`memory-profiler.show-session`). The blocks below it stay while the page is shown. Whoever has gone to the page
  comes back to it with Back and Forward like to any view. When what is shown goes away, because its snapshot is deleted, the page
  is shown if there is no earlier view that is left. A session with a snapshot from a file and without a program has no
  graph, and says so in its place (decisions).
- **MEMPROF-018** (stage 3) — **The part of the time in view** (decision). Below the graph stand its ruler and a strip with the memory
  of the whole time in small. A frame in the strip shows which part the graph has. Dragging the frame moves it, pulling at one
  of its two ends makes the part longer or shorter, and a click beside it brings that time into the middle. In the graph
  itself the wheel makes the part shorter or longer around the time below the pointer, and dragging moves it to earlier or
  later. While the program runs the graph follows it, as DIAGTOOLS-026 describes; whoever moves away from the end stops
  that, and Follow (`memory-profiler.follow-graph`), or bringing the end into view again, goes on with it. Show Whole Time
  (`memory-profiler.show-whole-time`) shows everything. After the end of the program all of this still works.
- **MEMPROF-019** (stage 3) — **The tiles** (decision) of MEMPROF-030 stand side by side in the order of time and go on in a new line
  when the width is used up. Each snapshot has a color of its own, one of eight in turn, that its tile, its line in the graph
  and its row in the comparison share. The mark of each of the three sizes has the color of its piece in the upright bar,
  which stands at the right of the tile, as high as the snapshot is in proportion to the largest. Left and Right go to the tile
  before and behind, Up and Down to the one above and below, or where there is none to the one before and behind.
- **MEMPROF-029** (stage 3) — **Hours of data** (AGENTS.md rules 24 and 46). The graph keeps a fixed number of points at most, and older
  ones closer together become one with their smallest and largest value. It draws at most as many points as it has columns of
  pixels. What a frame costs does not depend on how long the program has run (decision). Numbers of the program are checked as
  MEMPROF-124 says: a size above 2^50 bytes, a time before the last one and an end of a collection that never began are left
  out, and a stretch without numbers is a gap and no line.

### While the program runs

- **MEMPROF-020** (stage 1) — **The bar of the session** (picture P1) holds the name and number of the program at the left and the buttons at
  the right: Take Snapshot, Detach, and from stage 3 on Collect Garbage, Snapshot on Condition and End Program. Detach
  shows only for a program that Rustide attached to (documented P16), and the program runs on. End Program asks first, as it can lose
  data (documented P16 for the warning, decision for the question).
- **MEMPROF-021** (stage 3) — **The graph** (pictures P1, P16, P23) draws the memory over the time as areas on top of each other, from below:
  large and pinned objects as one, generation 2, generation 1, generation 0, what was allocated since the last collection
  (MEMPROF-023), and what is not managed, with a line over the sum. A small upright mark below the areas stands for each
  collection and is as wide as it took, but at least one pixel. An upright line with the label "Now" is at the end while the
  program runs (decision, 2026-12-29). It uses the time line, ruler, scale and following of Diagnostic Tools (DIAGTOOLS-020 to
  DIAGTOOLS-028; decision, AGENTS.md rule 58).
- **MEMPROF-022** (stage 3) — **The legend** at the right of it (picture P1) names each area with its mark and its present size. With the
  pointer over the graph it shows the sizes at that moment (documented P16: by a click). Unmanaged memory has a box that takes it out of the graph
  (documented P16).
- **MEMPROF-023** (stage 3) — **What the numbers are** (decision). The runtime tells the sizes of the parts of the heap only at the end of a
  collection (N2). Between two collections the areas therefore stay level, and what was allocated since is a lighter
  area of its own on top, worked out from the runtime's counters, which it sends once a second. Until the first collection
  after Rustide has connected, the sizes of the parts are those that the counters tell too. Unmanaged memory is the private bytes
  (DIAGTOOLS-112) less the heap; it is an estimate, and its description says so. Frozen objects are not in these numbers (N2) and show in
  snapshots only.
- **MEMPROF-024** (stage 3) — **Collect Garbage** makes the program run a full collection of all generations, during which it stands still
  (documented P16, N4). The graph marks it like any other collection. The button (`memory-profiler.collect-garbage`) is dimmed when
  Take Snapshot is, and until the collection has ended. When the runtime does not answer within 30 seconds, the page says so (decision).
- **MEMPROF-025** (stage 3) — **A snapshot in the graph** is an upright line over its whole height with a small label with its name at the
  top (picture P16). A click on the label selects the snapshot in the list, a double-click opens it (decision).
- **MEMPROF-026** (stage 3) — **Snapshot on Condition** opens a small dialog (picture P23, documented P16) with a check box and a number for
  each: memory has grown by so many MB; by so many percent; has passed so many MB; every so many minutes; and one that limits
  how many are taken. While a condition is active the button is highlighted and a click on it ends that (decision).
  Growth is counted from the last snapshot, or from the start of the condition. No condition takes one within 10 seconds after the last (decision).
  Memory means the private bytes of the process. It has passed a size when it was not above it before, so a program that stays
  above it gets one snapshot. The condition ends after the last snapshot that it may take, and with the program (decisions).
- **MEMPROF-027** (stage 3) — **Findings while it runs** (documented P16), as a line of small marks above the graph; a click on one selects its stretch. Garbage
  collection took more than 30% of the time; large objects grow fast; pinned objects in generation 0. The product does not
  say when growth is fast: Rustide takes it as twice the size within 10 seconds and at least 50 MB (decision). The share of the
  time is that of the last 10 seconds, without the collections during which the program runs on, and what goes on is one finding
  (decision). Pinned objects in generation 0 are left out, because the runtime does not tell in which generation they are (N2).
- **MEMPROF-028** (stage 1) — **After the end** of the program its snapshots stay and can be looked at (documented P1).
  Whether a program that Rustide only attached to has ended is looked up every 2 seconds in the background (decision).

### Snapshots

- **MEMPROF-030** (stage 1) — **The list** (pictures P2, P16). One tile for each snapshot, in the order of time: its name, a pencil to rename it,
  the total memory of the process, the size of the heap, the size of the objects in it, the number of objects, a small
  upright bar that shows the three sizes in proportion, and a check box that adds it to the comparison. A small triangle at a number says whether it
  has grown or shrunk since the snapshot before. The name and the number of objects are links that open the snapshot.
- **MEMPROF-031** (stage 1) — **Names**: "Snapshot 1" and so on, counted in the session (decision). Renaming is in place, as in the Solution
  Explorer (decision). A canceled snapshot gives its number back, one that failed or was deleted does not. A new name is
  one line of at most 200 characters without spaces around it; an empty one changes nothing (decision).
- **MEMPROF-032** (stage 1) — **Take Snapshot** (`memory-profiler.take-snapshot`) does not end the session (documented P16). It runs a full
  collection first, so that only objects that something still holds are in it (documented P14, N1).
- **MEMPROF-033** (stage 1) — **The program stands still** while the runtime tells its objects (N4: the walk is part of a collection that stops everything; N1 warns of a long time
  for a large heap). The button's description says so in our words. While it lasts the tile shows what goes on, how many objects have
  arrived, and for how long, and afterwards how long the program stood still (decision).
- **MEMPROF-034** (stage 1) — **Steps after that** run in the background while the program runs on: ordering, dominators, retained sizes. Each shows
  its progress, the snapshot can be opened as soon as the types are counted, and columns that are not ready show a sign
  for it instead of a number (decision). The steps are: reading the objects, counting the types, linking the objects by
  their references, and working out what holds them, which gives the dominators and the retained sizes (decision).
- **MEMPROF-035** (stage 1) — **Cancel** ends it at any time. The runtime is told to stop; the collection it is in runs to its end, because
  nothing can end it (decision). A canceled snapshot leaves no tile and no file. That holds in every step, also
  when the snapshot could be opened already. Only the attempt of MEMPROF-125 to work out the retained sizes all the same
  leaves the snapshot as it was before (decision).
- **MEMPROF-036** (stage 1) — **An incomplete snapshot is none.** A runtime before .NET 11 drops events when it cannot get rid of them fast
  enough, so a large heap can arrive with gaps (N1, N5). Rustide checks that every numbered block of objects, references and roots
  is there, that there are as many references as the objects announce, that the numbers of the events of each thread have no
  gap (N13), and that the end of the collection was told. If not, the tile says that the program told its objects
  incompletely and offers to try again; from stage 4 on also to take a dump instead, as N1 advises (decision).
- **MEMPROF-037** (stage 1) — **At a pause of the debugger** a program cannot tell its objects, because its runtime stands still too
  (DIAGTOOLS-114). Take Snapshot is dimmed and says that it works while the program runs. This limits DIAGTOOLS-081 until
  stage 4, in which a dump made from outside takes its place (decision; open question 2).
- **MEMPROF-038** (stage 1) — **Delete** removes a snapshot with its files after a question (decision). A comparison
  with it goes too (decision). A snapshot that has failed or is not ready to be opened goes without a question, because
  nothing is lost with it (decision). Trying again after a failure takes a new snapshot, and the tile that says why the
  first one failed stays until it is deleted (decision).
- **MEMPROF-039** (stage 1) — **Only one at a time** for one program (decision). A runtime that does not begin within 30 seconds, as in
  DIAGTOOLS-114, or sends no more for 60 seconds, has failed: the tile says which. The time as a whole has no limit.
  All memory sessions together work on one snapshot at a time, from the request until its last step has ended, so that two
  never need memory at once. Meanwhile Take Snapshot is dimmed and says so (decision). When the program ends before it has
  told everything, the tile says that. A process that has got the number of a program which has ended is not taken for it:
  it has started at another time. That is looked at once more after the objects were told, because the number can change
  hands meanwhile (decisions).

- **MEMPROF-049** (stage 1) — **The keyboard in the list of snapshots** (decision). A click or the arrow keys, Home and End select a tile,
  which has the look of a selected row and is scrolled into view. When the list gets the keyboard and none is selected, the open
  snapshot is, or else the first. Enter opens the selected snapshot, Space ticks its check box, Delete deletes it with the
  question of MEMPROF-038, after which the tile behind it is selected, or the last one. The menu key, Shift+F10 and the
  right mouse button open a menu with what the tile offers: Open, Compare, Rename, Delete, and Cancel or Work Out Anyway
  when there is something to cancel or to work out. While a name is changed, the keys belong to that box.

### Comparing two snapshots

- **MEMPROF-046** (stage 3) — **"Snapshot Comparison" on the page of the session** (decision, 2026-12-29) has a row for each chosen
  snapshot (MEMPROF-040) with its color, its name and a long bar: for the older one what survived and what is dead in the
  newer one, for the newer one what survived and what is new, each with its size. All bars have the same scale.
  While it is not known which objects survived, the bar shows only the size of the snapshot, and a line says why. With none
  chosen the part says how to choose, and with one that another is needed. What survived is known from the comparison of just
  these two (MEMPROF-043), so before that the line says to compare them (decision, 2026-12-29).
- **MEMPROF-040** (stage 1) — **Choosing them**: with two boxes checked, a part below the tiles names both, with bars for their sizes, and has Compare and
  Clear (picture P2; from stage 3 on as MEMPROF-046 says). The older one is always what the newer one is compared with, whichever was checked first (documented P15). A
  third checked box takes the place of the one that was checked first (decision).
- **MEMPROF-041** (stage 1) — **Comparing by type** (documented P15 for snapshots of different sessions): a table with Type, Objects before, Objects after, Objects difference,
  Bytes before, Bytes after, Bytes difference, and a first row for all together. Sorted by the difference in bytes, the largest growth on
  top (decision). Growth and shrinking have the marks and colors of DIAGTOOLS-082. Types of one session are the same
  when the runtime gives them the same number, unless it tells two names for it, because it can use a number again after a
  type was unloaded (decision). Comparing runs in the background, and a new comparison ends the one before (decision).
- **MEMPROF-042** (stage 1) — **From there on**: a number of objects is a link that opens the objects of that type in that snapshot (documented P15).
  Double-click or Enter on the row opens those of the newer snapshot, or of the older one when the newer has none (decision).
- **MEMPROF-043** (stage 3) — **Comparing objects one by one**, for two snapshots of one session (documented P15; picture P2): Type, Surviving, New and Dead objects,
  their difference, and the same four in bytes. New are those that came after the older snapshot, dead those that are gone in the
  newer one, surviving those in both. The difference is new less dead. A click on a number asks in which snapshot to open the set, when
  it is in both.
  The columns are Type, Surviving objects, New objects, Dead objects, Objects difference, Surviving bytes, New bytes, Dead bytes and
  Bytes difference, with a first row for all together, sorted as in MEMPROF-041. Double-click and Enter do what MEMPROF-042
  says. A number that is 0 is no link. The command is `memory-profiler.open-compared` with the arguments `row`, `set`
  (`surviving`, `new` or `dead`) and `side` (`before` or `after`). New objects open in the newer snapshot and dead ones in the
  older one; for surviving ones the command without a side opens the question, and with it the set (decision).
- **MEMPROF-044** (stage 3) — **How it knows an object again** (decision). A collection moves objects, so an address says nothing by itself.
  From the first snapshot on, the runtime tells of each collection which stretches of memory survived it and where they
  went (N3, N4), and Rustide follows the objects through all of them. That costs the program time at each collection, so
  the setting `memory-profiler.follow-objects` can switch it off. Without it, or when any of these events was lost, the table is
  that of MEMPROF-041 with a line that says why.
  - **What is asked for** (decision): a second stream beside that of the snapshots, with the keywords 0x1 and 0x400000 and the
    level 4 (N3). It is opened before the first snapshot that is taken with the setting on, and stays open until the session
    ends. Its buffer is 64 MB, and a full one drops events: the program never waits for Rustide.
  - **What is read** (N3): the start of a collection (event 1: number, oldest generation, reason, manner) and its end (2); the
    stretches of the generations (23), told before and after it; the stretches that stayed where they were (21: start and length)
    and those that moved (22: old start, new start and length), in blocks that are counted from 0; and the summary (205), of
    whose field of mechanisms the bit 2 says that objects were moved (N15).
  - **What follows from it** (N15): a collection looks only at the generations up to its oldest one, and at large and pinned
    objects only together with generation 2. What lies there and is not told as surviving is dead. Everything else stays where
    it is. A collection in the background looks at generation 2, large and pinned objects, moves none, and other collections
    can run while it does.
  - **When it gives up** (decision; never a wrong number): when an event is missing by its number or a collection by its; when
    a stretch reaches into another one by more than 64 bytes or past the end of the memory; when an event contradicts those
    before it; when a survivor is not where an object of the same type and size begins in the newer snapshot; when there is more
    than the limits of MEMPROF-124 allow; and when the runtime itself has left out stretches. The last happens because a runtime
    that has filled a block of one of the two kinds also empties the block of the other one (N15), and shows in no number.
    Rustide takes it to have happened when a collection that moves objects has filled a block and told of both kinds, or
    of survivors in place only, or when a stretch that a generation has afterwards was told by nobody.
    After that the next snapshot begins to follow anew, so that pairs of later snapshots can be compared object by object again.
  - **What it cannot see** (decision): when a collection in the background frees a large object, and before it ends another one of
    the same type and size is made at the same address, the two are taken for one.
- **MEMPROF-045** (stage 2) — **With a snapshot of another session**, such as one before a change to the code, from a file (documented P15):
  always by type, matched by the full name of the type and its assembly without its version (decision).
  The snapshot comes into the session with **Add from File** in the bar of the session, by `memory-profiler.add-file`, and is
  a tile like the others. The events of the runtime tell no assembly, so types are the same when their full names are, and a
  type without a name is never the same as another. The one that was taken first is the older one (decision, 2026-12-29).
  A snapshot with contents is compared with one without in the same way, also within a session. Only the first knows the
  types around a nested type, so both are compared by the name that the events tell (MEMPROF-053). When several types of one
  snapshot have that name, such as `Entry<string>` in two collections, nobody can tell which is which, and each of them has a
  row of its own (decision, 2026-12-29).

### One snapshot: the list of types

- **MEMPROF-050** (stage 1) — **The columns** (documented P5): Type, with the namespace after the name in a dimmer color (picture P22); Objects; Bytes, the sum of their own sizes;
  Retained Bytes, what would at least be freed if all of them were gone. The first row sums up all. It is sorted by Retained Bytes at first (documented P1).
  Objects that nothing holds any more count in Objects and Bytes, but retain nothing (decision). A type without an object is
  not listed. The first row stays first in every order and sums up all types, also those that the filter leaves out. While
  the retained sizes are not known, the list is sorted by Bytes in their place (decision).
- **MEMPROF-051** (stage 1) — **Retained Bytes of a type** counts each object once: the retained sizes of those of its objects that no other object of
  the type dominates (decision). It is a lower limit: what several objects of the type hold only together is not in it,
  which the line of text above the list says (MEMPROF-003). The product counts that in as well (worked example on a picture of P5), and so
  does Rustide where it is asked for one set: what the set retains (MEMPROF-063) is exact.
- **MEMPROF-052** (stage 1) — **Double-click or Enter** opens the objects of the type (documented P5). Go to Source Code in its context menu opens the declaration of a
  type of the solution (documented P23). For an array that is the type of its elements. The files of the open solution are
  looked through in the background for a type of that name with as many type arguments; an open document counts as it is,
  also when it is not saved. A type that the runtime tells without a namespace can be a nested one (MEMPROF-053), so
  without a declaration of exactly that name one inside of another type is taken. Of several, as a partial type has them, the first in
  the order of the files is opened, and the status bar says how many there are. When there is none, it says that. Another
  search, or closing a document of the Memory Profiler, ends the search (decisions). For an agent only the files that it may
  use are looked through (MEMPROF-149).
- **MEMPROF-053** (stage 1) — **Names of types** are written as in C#: `List<string>`, `Order[]`, `Outer.Inner` (decision). A type whose name the
  runtime did not tell is "Unknown type" with its number. The runtime tells a nested type without the type around it, so
  until stage 2 it is `Inner` and not `Outer.Inner`. It tells no names of modules and methods either: until then no module
  is shown, and a local variable is "local variable" without its method (decision). The names in the lists have no namespaces, not
  even those of their arguments; the description of a row has the name with all of them. An array of arrays has its outer
  dimensions first, as in C#, and types that C# has a word for have that word. The runtime tells the arguments of the type around a
  nested type with those of the type itself, so `Dictionary<string, int>.Entry` is `Entry<string, int>` until stage 2. A name that cannot be
  read, because the program made it up or because it was cut (MEMPROF-124), stays as the runtime told it (decision).

### One object: what holds it

- **MEMPROF-055** (stage 1) — **The objects of a type** (documented P8): Type, Address, Bytes, Retained Bytes, sorted by Retained Bytes (decision).
  Double-click opens one of them. The list can have millions of rows and still scrolls and sorts as MEMPROF-130 says.
- **MEMPROF-056** (stage 1) — **What Holds It** is the first view of an object (decision). It draws the paths upwards from the object as small boxes with the
  names of the types, joined by arrows that point at what is held (picture P2). First the stretch that all paths share;
  below a line with the number of ways that are left, the ways side by side, each down to its root, whose kind and name
  stand at the end (picture P2). When several roots hold the last object, the first of them in the order of MEMPROF-058 stands there, with the number
  of the others. The paths are worked out in the background, and that ends when another object is opened, the snapshot is
  deleted or the document is closed. They need the retained sizes (MEMPROF-034); until those are known, a text in place of the drawing says so, and the
  drawing follows by itself. An object that no root holds has no drawing but a text that says it (decisions).
- **MEMPROF-057** (stage 1) — **Which paths** (documented P13: those that differ most, near copies left out; the rule is a decision). The first is the shortest path to
  a root. Each next one is the shortest that begins with another object than the ways before it and shares no object with
  them, except those that every path to the object goes through (decision). At most five are
  shown, with a line that says when there are more. Equally short ones are taken in the order of their addresses, so
  that the same snapshot always gives the same picture. References from an object that is kept only by what it holds itself lead to no root
  and are no path.
- **MEMPROF-058** (stage 1) — **The kinds of roots** (documented P14; N3, N4 for what the runtime tells): local variable, with the name of its method when it is
  known; static field and static field of a thread, with type and name; handle, pinning handle, counted handle; waiting for its
  finalizer; other. A weak handle holds nothing and is no root (documented P14, N6). A value that lives only as long as another object, as
  in a `ConditionalWeakTable`, is held by that object, not by a root (N10; decision). A static field of a thread that the
  runtime does not tell as one is a root of the kind "other" in stage 1. A local variable whose address is 0 holds nothing
  and is left out without being counted (decision). The type that the runtime tells with a static field is the one that
  declares it, not that of its value (N4, in `eventtrace_bulktype.cpp`). The drawing shows the name and then that type, as
  the state has them, and only the name when the runtime did not tell the type (decision).
- **MEMPROF-059** (stage 1) — **A box is a link**: a click selects it and shows its address and sizes, a double-click opens that object (documented P13). At
  first the object itself is selected (decision). The wheel
  scrolls the drawing up and down, with Shift sideways (documented P13). In stage 1 the names of the fields along the
  arrows are missing, except for static fields, because the runtime does not tell them (MEMPROF-112); a line below the drawing says so.
  In a snapshot with contents the name of the field stands beside each arrow, or the place in an array, such as `[3]`, and there
  is no such line. The example paths of Similar Retention have no names and say where they are (decision, 2026-12-29).

### Moving through a snapshot

- **MEMPROF-060** (stage 2) — **The trail** (documented P1, P22; pictures P2, P22) is the area at the left: one block below the
  other, from the session over the snapshot or comparison to the present subject, which is highlighted. Each block says how
  the user came to it, such as the grouping and the type, and how many objects of what size it has; one object shows its
  retained size instead. A click on a block goes back to it with the view it had. The blocks below it stay, dimmed, until
  another subject is opened from there, which takes their place (picture P23 for the dimmed block). Back and Forward go
  through the views as in an editor (documented P23), at most 30 of them. A view that the present subject does not have is
  that of the nearest block above it, or else below it, that has it. Opening the snapshot at the top of the trail shows it
  as it was left. When a snapshot or a comparison is deleted, its blocks go, and the view before is shown (decisions).
- **MEMPROF-061** (stage 2) — **Grouping of types** (documented P5; pictures P2, P18): the heading of the column Type holds
  Plain List, Namespace, Assembly and Interface, in the menu that a right click on it opens; the button Group By beside the
  filter has the same rows, so that they are found (decision). The groups are rows of a tree with the sums of what is below
  them, which a filter does not change; while something is filtered, the groups with a match are open. Namespaces are inside
  each other, and types without one have a group of their own (decisions). Left and right close and open a row, and left on
  a closed one goes to the row above it (decision). With
  Interface a type is below each interface that it has. This needs the assemblies of the program: where they are not
  found, Interface is dimmed (decision).
- **MEMPROF-062** (stage 1; menu and addresses stage 2, texts stage 4) — **The filter** above each list (documented P5) finds
  parts of names and their capitals, as `SB` finds `StringBuilder`, with `*` for any text, and marks what it has found. A
  menu beside it leaves out or shows only arrays, generic types, value types, types with a finalizer and the types of the
  solution. The product has signs to type for that (documented P5); a menu can be found without a manual (decision). Clear
  or Esc empties it. For objects the filter finds an address too, and the text of a string, also by regular expression
  (documented P8). In stage 1 the objects of one type have nothing else to be found by, so their filter finds parts of
  the address already; and when the name of a type does not match, its namespace is searched (decision). The list of
  running programs is filtered by name or process number.
  Texts are looked through in the tables of objects of a snapshot with contents: Objects, Refers To, Referred To By and the
  merged paths. The whole text counts, capitals do not, and `*` stands for any text, also over the ends of lines. A button
  beside the box, "Use Regular Expressions", which only these tables have, and `memory-profiler.use-regular-expressions`
  make what is typed a regular expression; the names of the types and the addresses have to match it then too, `^` and `$`
  stand for the ends of lines, and an expression that is wrong has its problem in the place of the rows. The rows show what
  was found in the part of the text that they have (MEMPROF-084) (decisions, 2026-12-29).
- **MEMPROF-063** (stage 2) — **Open What It Retains** (documented P5 to P9), a button in the block of the present subject
  (picture P22) and in the context menu of a row, opens the set of everything that would be freed with it, as a list of
  types.
- **MEMPROF-064** (stage 2) — **The views of a set** (documented P5; pictures P1, P22): Types, Dominators, Similar Retention,
  Objects, Generations, and from stage 5 on Call Tree and Callers. A set with one object opens that object (decision; the
  product shows Similar Retention, P23), but a type that is opened shows its objects also when it has only one, because that
  is what was asked for. The objects of one type have no view Types. Which objects belong to a set is worked out in the
  background, and it opens when that is known; opening something else ends the work. When there are none, a line below the
  text of the view says so (decisions).

- **MEMPROF-069** (stage 1) — **The keyboard in the document** (decision). Tab goes from the list of snapshots to the filter box, on to the
  table or the drawing, and round again; Shift+Tab goes the other way. A view that takes the place of the one with the
  keyboard gets it. In a table the menu key and Shift+F10 open the menu of the selected row. In What Holds It up and down go
  from box to box of a stretch and between the shared stretch and the ways, down to the way whose place is nearest and,
  of two equally near ones, to the left one. Left and right go to the next way that has a box in the same row. Roots are
  not selected, because there is nothing to open. The row in place of the boxes that are left out is selected like a box.
  Enter opens the object of the selected box as a double-click does, and on that row it shows more, of which the first is
  selected then. What the keys select is scrolled into view.

### Overview

- **MEMPROF-065** (stage 2) — **Overview** is the first view of a snapshot (documented P3; picture P1). From top to bottom:
  two rings beside each other; the findings; how full the heap is.
- **MEMPROF-066** (stage 2) — **The rings** (picture P1, documented P3). Largest Types: the five types with the most bytes.
  Largest Retained: the five dominators, or groups of dominators of one type, that keep the most. The whole size stands in
  the middle, the parts are arcs of a ring, and beside it is a list of size and name, in which a name is a link: to the
  objects of the type, or to Dominators with that one selected. What is left of the whole is one gray arc, Everything else.
  The whole of Largest Retained is what the roots hold (decisions). The sizes have a narrow column of their own, and the
  names, Everything else among them, all the room behind it. In Largest Retained the number of objects stands before the name,
  as in "252 × Order" (picture of the operator). Where the two rings with their lists have no room beside each other, they stand below each
  other, and in a very narrow document each list below its ring (decision, 2026-12-29).
- **MEMPROF-067** (stage 4; the finding about finalizers stage 2) — **Findings** (documented P3; pictures P1, P2). Each has a
  heading, a sentence of ours that says why it matters, how much memory it is about and a link with the number of objects
  that opens them as a set. Beside it are its five largest objects or groups; a double-click opens one. A finding without
  a result says so in one dim line.

  | Finding | What it finds | Needs |
  |---|---|---|
  | Equal strings | strings with the same text; wasted is the size of all but one of each (decision) | texts |
  | Nearly empty arrays | arrays of at least 1 KB of which at least three quarters are zero; wasted is the empty part (decision) | values |
  | Event handlers that hold objects | an object that would be free if the delegates that point to it did not; its size is what it retains (documented P3 for the idea; the rule is a decision) | names of fields |
  | Waiting for a finalizer | objects that only the queue of finalizers still holds (documented P3) | the kind of the root |
  | Bindings of WPF | objects held by the lists of bindings, watched properties and names that WPF keeps, four kinds in the product (documented P3) | names of fields |

  Details (decisions, 2026-12-29): the first three need a snapshot with contents (MEMPROF-106); one without says in one line how
  to get such a snapshot. They are looked for after the figures of the rings, in the background and with a percentage. The list
  beside each has the columns Wasted, or Retained, and Count, or Elements, as wide as those of the rings; what it does not name
  is a line with how many more there are. Where there is no room for two rings side by side, the list stands below the sentence
  (decision, 2026-12-30). A text is shown in quotation marks with its first 100 characters. An array counts elements, not bytes, as zero,
  because small numbers have zeros in them too. A handler is a delegate, and what it points to is the object in its field
  `_target`; an object counts when no root holds it and everything else that refers to it is there only because of it, and a
  delegate itself never counts. Memory that the dump did not have reads as zeros. The commands are
  `memory-profiler.open-equal-strings`, with the number of a group or for all, `memory-profiler.open-nearly-empty-arrays` and
  `memory-profiler.open-event-handlers`.

- **MEMPROF-068** (stage 2) — **How full the heap is** (documented P4; pictures P1, P4). One row each for generation 1,
  generation 2, large, pinned and frozen objects: how many stretches it has, total size, pinned, used and free, and below
  it a bar of that length in which each piece is drawn at its place in one of three colors. The heading opens Generations
  for all objects. The links Pinned Objects and, for a dump, Objects That Nothing Holds open those sets (documented P4), the
  second by `memory-profiler.open-not-held` (decision, 2026-12-29).
  From events, pinned means held by a pinning handle or a pinned local variable (N3). They do not tell the frozen objects
  apart, so these are in the row Other of MEMPROF-077 and have none here (decision).

### Dominators

- **MEMPROF-070** (stage 2) — **The view** (documented P6; picture P23): a chart at the left, a tree at the right. The tree has
  Type, with the number of objects of a group, Retained Bytes and Retained Objects. Dominators of one type below the same
  parent are one row, such as "String × 37,000" (picture P23). The first row is the whole set.
  Opening a row below which nothing is, with Enter or a double click, opens its objects (decision, 2026-12-29).
- **MEMPROF-071** (stage 2) — **The chart** is made of rings around the size of the whole: each ring is one level of the tree,
  the angle of an arc is the size that it retains (documented P6). Buttons above it change it into bars below each other
  with the same meaning (documented P6, P23). Arcs below half a degree are drawn together as one gray arc (decision). The
  colors come from the theme, and the tree shows the same color at the row (picture P23).
  The chart has at most eight levels, and what is too small to be seen stands together in one gray part at the end of its
  level. The colors go by the place in the chart and mean nothing else (decision, 2026-12-29).
- **MEMPROF-072** (stage 2) — **Chart and tree go together** (documented P6): a click on an arc selects its row in the tree,
  opened down to it, and the reverse. Only This Path leaves the rows from the top to the selected one. Double-click makes
  an arc or a row the middle of the chart; a click on the middle goes one level back.
- **MEMPROF-073** (stage 2) — **What several hold together** has no single dominator and is directly below the first row
  (documented P6). A line above the tree says so when more than half of the memory is of that kind, with a link to Similar
  Retention (decision).
- **MEMPROF-074** (stage 2) — **Dominators of a set**: the tree has only the branches that lead to objects of the set, and the
  numbers count only these (decision).

### Similar retention and generations

- **MEMPROF-075** (stage 2) — **Similar Retention** (documented P7; pictures P7, P22): a list of groups with Type, Objects and
  Bytes at the left, and at the right, for the selected group, the two shortest paths that differ most, drawn as in
  MEMPROF-056. It answers why many objects of one type are kept that have no common dominator. A double-click on a row
  opens the group.
- **MEMPROF-076** (stage 2) — **Which objects are similar** (decision; the product does not say how it finds out). Two objects
  of one type are in one group when the types along their shortest path are the same, where a row of the same type one
  after another, as in a linked list, counts once and only the 32 types nearest to the object count.
- **MEMPROF-077** (stage 2) — **Generations** (documented P9): Generation, Total Bytes, Share Used, Objects, Used Bytes; for the
  set of all objects also how far the free memory is split. Its rows are generation 0, 1 and 2, large, pinned and frozen
  objects; a double-click opens one. An object outside of every stretch that the runtime told is in a row Other (decision).
  After the full collection of MEMPROF-032 few objects are left in generation 0, which the text of the view says
  (decision). How the free memory is split is told by the number of its pieces and the largest of them. The rows keep their
  order, and the row Other is there only when it has objects (decisions).

### One object, further views

- **MEMPROF-080** (stage 2) — **Views of one object** (documented P11; picture P2): What Holds It, Refers To, Referred To By,
  Paths, and from stage 5 on Created At.
- **MEMPROF-081** (stage 2; names and values stage 4) — **Refers To** (documented P12): the objects that it points to, with
  Field, Type, Address, References, Bytes and Retained Bytes; above them its simple fields with their values, which can be
  copied. Rows can be opened like a tree (decision). An array shows its elements in groups of 1,000 (decision). So does any
  object with more references than that. Several references to one object are one row with their number. Type is the first
  column, because it has the arrows of the tree. In a snapshot without contents the column Field is empty, and the text says why
  (decisions). Of several fields that refer to the same object the first is named (decision, 2026-12-29).
  A field that refers to a string stands above the table too, with the beginning of the text, and so does one that refers to
  nothing, because that is in no table. For an array these are its elements, unless they are references. Eight rows are in
  view, and the others are scrolled to. A link in each row, and `memory-profiler.copy-value`, copies the value, of a text
  all of it; it is not put into the history of the clipboard, because it can be a secret. An object without such values has
  only the table (decisions, 2026-12-29).
- **MEMPROF-082** (stage 2) — **Referred To By** (documented P12): the objects that point to it, with the same columns. More
  than 10,000 are cut off, with a line that says how many there are (decision).
- **MEMPROF-083** (stage 2) — **Paths** has two forms (documented P13). One by One shows the shortest path from one root at a
  time as a list with Field and Type, with arrows to the next root. Merged is a tree that begins at the object and goes
  towards the roots, with Type, how many roots are reached through the row, and Bytes. An object that several roots hold
  directly has one path, whose last row names the first of them and how many there are beside it (decision).
- **MEMPROF-084** (stage 4) — **Values** are those at the moment of the snapshot (documented P12). Strings show their first
  1,000 characters, and more on demand (decision).
  The text of a string that is open stands above its table in Refers To, with the number of its characters; "Show more", and
  `memory-profiler.show-more-text`, adds 1,000, and a link copies all of it. In the tables of objects and in Paths a string has
  the first 100 characters of its text behind the name of its type, in one line and in quotation marks (decisions, 2026-12-29).
  An agent reads the values of the open object in parts in the state `memory-profiler.values` (MEMPROF-144): the fields with
  their names, the elements of an array, or the characters of a string. A reference has the address and the type of its object,
  and the first 1,000 characters when that is a string (decision, 2026-12-29).

### Allocations

- **MEMPROF-090** (stage 5) — **Opening it** (documented P18): dragging over the graph selects a stretch, over which a link says
  how much was allocated in it; or for all that was allocated up to a snapshot, or between two that are compared. It needs
  no snapshot and works while the program runs. Details (decisions, 2026-12-30):
  - Below the graph stands a line with Record Allocations, which ends the recording while it goes on, and what there is: how
    many samples, that a limit was reached, why the recording has ended, how many events are missing, or, before the first
    recording, what it is good for and that it costs time.
  - Once something was recorded, dragging over the graph selects a stretch, and what is beside it is covered: the background of the document
    lies over it at 60%, so that the stretch is the brightest part of the graph (decision). With Shift, and
    before anything was recorded, it moves the time as MEMPROF-018 says; the strip always does that. A click takes the
    selection back. The command is `memory-profiler.select-stretch` with `start` and `end`, or without them to take it back.
  - Above the graph, over the stretch, stands "About 1.24 MB allocated" as a link, which shows the views of MEMPROF-092 at once,
    because the answer is there already. While it is worked out, when nothing was recorded in the stretch, or when it fails, a
    text without a link says so.
  - The menu of a tile has Allocations Until This, and Snapshot Comparison has Allocations Between.
  - The views take the place of the page of the session. Back to the Session, and the block of the session in the trail, lead
    back and end the question. Going to another block keeps it, and the way back leads to it again.
  - Above the views stand the time they are about, the sum with "about", and, where it is so, that nothing or only a part of
    the time was recorded, and that events are missing.
- **MEMPROF-091** (stage 5) — **The numbers are estimates from samples**, and the view says so with "about" (decision). The
  runtime tells about one allocation in each 100 KB (N2). The runtime of .NET 10 can choose them at random (N3 in its
  version for .NET 10), so that sums can be worked out with a known error (N11). A number from fewer than 10 samples gets
  a sign that it is rough, since its error is about half of it (N11). The product shows no number of objects for samples
  (documented P18), nor does Rustide.
  Of the older kind of sample (N3, event 10) each stands for the bytes that the event itself says were allocated since the
  one before. One that was chosen at random (event 303) stands for its size divided by the chance that an object of that
  size is chosen, which gives a sum that is right on average (N11). Rustide asks for both. As soon as a runtime tells
  the second kind, only that counts, and what came of the first kind before is taken back, so that nothing counts twice
  (decision, 2026-12-30).
- **MEMPROF-092** (stage 5) — **Four views** (documented and pictures P18):
  - Types: a table with Type and Bytes; at the right, or below in a narrow document (MEMPROF-154), for the selected type, the
    callers as a tree that begins with the method that allocated.
  - Methods: a table with Method and Bytes; at the right a ring of the five types it allocated most, and below it its
    callers.
  - Call Tree: from the start of each thread downwards, with total and own bytes and the allocated types below the calls;
    also as a chart of bars (documented P10), in which a double-click makes a call the whole width.
  - Parts: the same by type, namespace or assembly of the methods, with rings of the five largest types and methods and a
    merged tree. Del takes a part out of the numbers and puts it back.

  Details (decisions, 2026-12-30): a click on a row says at once what is about it, and the first row that has allocated something
  is selected from the beginning. For the parts, what stands beside them is about everything until one is selected. In the call
  tree the types that the selected call has allocated itself stand below the tree, because its rows need the width; the border can
  be dragged with `memory-profiler.move-view-splitter` as in the other views. The tree can begin with each thread, with all threads
  together, or with the methods that allocated. Opening a row opens those below it too as long as there is only one, because
  there is nothing to choose. Left and Right close and open rows. A size from fewer than 10 samples has the sign "~", and
  the tooltip of a size says the exact number, from how many samples it comes, and that it is rough. The menu of a row has
  the same type, method or part in the other views. Bars shows the calls below each other, each as wide as its share, and those
  that are too small as one gray bar. A click selects one, whose types then stand below, a double-click gives it the whole width,
  and a click on the uppermost one goes back to everything. Bars that are deeper than the view are reached by scrolling, and only
  what is in view is drawn. What the views show of one type, method or part is named above them, with a link to everything.
- **MEMPROF-093** (stage 5) — **A method** goes to its source with a double-click in a list, when it is of the solution
  (decision), and by its context menu to the same method in the other views (documented P18). Details (decisions, 2026-12-30): it
  is found by its type as in MEMPROF-052 and then by its name; of several with the name the first is opened, and the status bar
  says how many there are. What the compiler has made of a method leads to that method: the state of an asynchronous one, a
  function inside of one, and the accessors of a property. Where no member has the name, as for a constructor that nobody has
  written, the type is opened. A type in a list goes to its source in the same way, and both have Go to Source in their menus. In
  a tree a double-click opens and closes the row.
- **MEMPROF-094** (stage 5) — **Which code created an object**: Call Tree and Callers of a set and Created At of an object
  (documented P10) know only objects that were samples and were followed since (MEMPROF-044). The others are counted in a
  row "Not recorded" (decision); the product has such rows for what came before the session and for what it skipped
  (documented P10).
- **MEMPROF-095** (stage 5) — **Allocated and collected between two snapshots** by type, with the callers below (documented and
  picture P18). Collected is what was allocated less the new objects of MEMPROF-043 (decision). The allocated bytes are an
  estimate and those of the new objects are exact, so the difference is never told as less than nothing. A type of which no
  sample was taken is not in the table. Without MEMPROF-043 there is no such table, and a line says why (decision, 2026-12-30).
- **MEMPROF-096** (no stage) — **Exact numbers of all allocations** (documented P18) are left out: they need a native component
  inside of the program from its start, and slow it down a lot (documented P18 for the cost). See open question 1.
- **MEMPROF-097** (stage 5) — **Recording** (decision, 2026-12-30). The samples come in a stream of their own, with the keywords
  0x1 and 0x80000000000 and the level 5 (N3), and a buffer of 64 MB. A full one drops events: the program never waits for
  Rustide. Rustide keeps the time, the type, the bytes, the thread and the calls of each sample.
  - It begins with the session when the setting `memory-profiler.record-allocations` is on, and at any time with
    `memory-profiler.record-allocations`. It ends with `memory-profiler.stop-recording-allocations`, when Rustide lets go of
    the program, and when that ends. What was recorded stays, and recording again adds to it.
  - It holds at most 4 million samples, 4 million different places in the calls, 1 million types, 1 million methods and
    256 calls of one stack, of which the ones nearest to the allocation are kept. At a limit other than the last the
    recording ends and says which one it was.
  - How many events are missing by their numbers is counted and told, because then the estimates are too low.
  - A question about a time in which nothing was recorded says so.
- **MEMPROF-098** (stage 5) — **The names of the methods** (decision, 2026-12-30) come in a second stream, with the keywords 0x8,
  0x10 and 0x20 and the level 5 (N3), which tells each method that is compiled from then on. When such a stream is stopped,
  the runtime tells all methods that it has, if it was asked to (N5, N7). So Rustide stops it at once after the start, which
  names what was there before Rustide attached, and opens another one. It does the same again when samples have calls whose
  methods are not known, 2 seconds after the last time, and after twice as long each further time up to 30 seconds.
  A method that nobody names is "unknown method" and counts as one. Each compiled form of a method is the same method.
  Of the file of an assembly only its name is kept, never its folder.
- **MEMPROF-099** (stage 5) — **What can be asked** (decision, 2026-12-30). A question is about a stretch of time, about all until a
  snapshot, or about what is between two, by the times at which these were taken. The answers for the views of MEMPROF-092 are:
  the types; the methods that allocated; the types or the methods of one type, method or part; the calls from the start of
  each thread downwards; the callers of a type, a method or a part, which begin with the method that allocated; the merged calls
  of a part, without the threads; and the parts by type, namespace or assembly. Own bytes are what a method allocated itself. Each row
  has its bytes and its number of samples, and the largest is first. The part of an allocation is that of the method that
  allocated. The parts that were taken out stay in the list, marked. An answer is worked out in the background, tells how far it is, and can be canceled.

### Files

- **MEMPROF-100** (stage 1; files stage 2) — **Where snapshots are**: in stage 1 in memory, which MEMPROF-125 watches. Only
  what the runtime tells goes into a file first (MEMPROF-116). It lies in the operating system's folder for temporary
  files, which the user can move to a fast drive, never beside the solution, in a new folder that only the user can look
  into. File and folder are deleted as soon as the file was read, and also after a failure or a cancellation. What a Rustide
  that crashed has left goes at the next start: only folders and files with Rustide's names for them, and only when no
  running Rustide uses them. Closing the document drops its snapshots, after a question that names their size. Exiting
  Rustide asks the same; both questions do nothing by default, and without a snapshot that can be opened nothing is asked
  (decision). A snapshot that is still being worked on is canceled when its document closes, also that of the program that is
  debugged, and when Rustide exits; exiting waits up to two seconds for its file to be deleted (decision). From stage 2 on
  snapshots are in files, in `Rustide/memory-snapshots` in the user's cache folder, because they can be larger than the
  memory (decision).
  - **Beside unsaved changes** (decision, 2026-12-25) there are two questions, one after the other: first the save prompt
    (EXITING-005), and once that is settled the one about the snapshots. They are not one question, because Save cannot
    keep a snapshot. Until the second is answered nothing has closed and no change was thrown away, so its Cancel leaves
    everything open; only what Save wrote stays written. When something else would be lost by the time of the answer, the
    questions come again (QUESTION-022).
  - **Closing the solution** asks nothing about snapshots: the document shows no file, so it stays with them
    (RECENTSLN-008; decision, 2026-12-25).
  A snapshot is written to its file when everything about it is known, as the last stage of its work, which can be canceled
  as the others. One whose retained sizes are missing for lack of memory, or whose file cannot be written, stays in memory,
  and only then closing asks (decision, 2026-12-29).
- **MEMPROF-101** (stage 2) — **Kept for a while** (documented P21). Snapshots of closed sessions stay in that folder. The oldest
  go first when all together are larger than `memory-profiler.storage-limit` (at first 20 GB; 0 keeps none), and those
  that were not opened for `memory-profiler.storage-days` (at first 30) go too. `memory-profiler.storage-folder` moves the
  folder. The document without a session lists them, with program, date and size (decision).
  The document without a session lists them below the programs, and `memory-profiler.open-kept` opens one. Only files with
  the names that Rustide gives (`snapshot-`, three numbers and `.rtsnapshot`) are listed or deleted, so that the folder can be
  one of the user with other files. What is open stays. The limits are looked at after the settings were read at the start, and
  after each snapshot. The three settings are on no page of the options window yet (decision, 2026-12-29).
- **MEMPROF-107** (stage 1) — **Free space**: before a snapshot Rustide checks the drive, and refuses when less than 1 GB is
  free. That is before the program is asked for anything. While events arrive Rustide checks again after each 64 MB that it has
  written, and stops when less than 1 GB is left. 1 GB is 1,024 MB of 1,024 KB, and exactly that much is enough. The tile says that too
  little space is free (decision).
- **MEMPROF-153** (stage 2) — **The drive never fills up with kept snapshots** (decision, 2026-12-29). 5 GB (of 1,024 MB of
  1,024 KB) stay free on the drive of the folder, whatever `memory-profiler.storage-limit` allows. Rustide looks before it
  writes the file, whose length it knows then, and again before each piece, because others write there too. A snapshot
  that would leave less is not kept: nothing stays of its file, no other snapshot is deleted for it, it stays in memory with
  everything that can be done with it, and closing its document asks as MEMPROF-100 says. The status bar says that it is
  only in memory and why, and so it does after any other failure to keep one. Save As goes where the user says, without
  this limit.
- **MEMPROF-102** (stage 2) — **Save As** writes one snapshot to one file with the ending `.rtsnapshot`, which Rustide opens like
  any file, also on another computer or system (documented P21 for giving it to others). It holds the names of types and
  fields, and values when they were taken, which the dialog says (decision).
  The dialog for a new file is that of the operating system and can say nothing more, so the status bar says it after the file
  was written. **Save As...** is in the menu of a tile (`memory-profiler.save-snapshot`), and a link below the programs opens a
  file (`memory-profiler.open-file`). A snapshot from a file has a document of its own without a program; deleting it there
  leaves the file of the user alone (decision, 2026-12-29).
- **MEMPROF-103** (stage 2) — **`.gcdump` files** open as a snapshot (N1, N6). They can lack generations, and their roots are
  groups with names (N6); the views that need more are dimmed. Files of versions before 8 are refused with a line that says
  so (N6 for the versions; decision).
- **MEMPROF-104** (stage 4) — **Dumps** of a process open as a snapshot (documented P19): from Windows, Linux and, from .NET 5
  on, macOS (N8). Rustide makes a file of its own from it, once, and then no longer needs the dump. A dump that holds no
  heap is refused (N8, "Mini" and "Triage"). A dump that the user opens stays as it is. The session has no program then, as
  one from a file (MEMPROF-102), and how long the program stood still is not known (decision, 2026-12-29).
  A file that ends with `.dmp` opens like any other file and by `memory-profiler.open-file`; its document says how far the
  reading is and shows the overview when it has ended. A dump cannot be added to a session: its snapshot is saved to a file
  first, and that is added (decision, 2026-12-29).
- **MEMPROF-105** (stage 4) — **In a dump nothing was collected before**, so it has objects that nothing holds. They are left out
  of all numbers and are a set of their own (documented P4, P19; the numbers are a decision). Only how full the parts of the
  heap are counts them, because it is about the heap itself. What is held is known only after the objects were linked, so a
  snapshot from a dump can be opened only then (decision, 2026-12-29).
- **MEMPROF-106** (stage 4) — **Take Snapshot with Contents**, below an arrow at Take Snapshot, makes a dump of the program with
  its heap, turns it into a snapshot and deletes the dump (decision). Its description says that the texts and values of the
  program are in the file. The arrow opens a menu with both kinds of snapshots, by `memory-profiler.open-taking-menu`; the
  row for the one with contents names the texts and values, and its tooltip is that description (decision, 2026-12-29).
  The runtime itself writes the dump, asked over the connection of MEMPROF-110, into the folder of
  MEMPROF-100. Before that at least twice the private bytes of the program and 1 GB more have to be free on the drive. Nobody
  can tell the runtime to stop: after a cancellation Rustide waits up to 30 seconds for it, and what is left then goes at the next
  start. A runtime whose file does not grow for 300 seconds, and a reader that says nothing for 60 seconds, have failed. The
  command is `memory-profiler.take-snapshot-with-contents`, with the argument of `memory-profiler.take-snapshot`
  (decisions, 2026-12-29).

### What the runtime tells and what it does not

- **MEMPROF-110** (stage 1) — **The snapshot comes over the diagnostics connection** that `rustide-process-diagnostics` speaks
  (decision). Asked for the keywords of collections, types, heap dump, collection now and names of types, together
  0x1980001 (N3; the public tool asks for the same group, N6), the runtime runs one full collection that is not in the
  background and tells in it (N3, N4) what the table says. The keyword 0x400000 is asked for as well, because without it the
  runtime does not tell the generations (N3), so that together it is 0x1D80001 (decision):

  | Event | What it has |
  |---|---|
  | types | number, name, module, whether it is an array or a delegate or has a finalizer |
  | objects | address, size, type, how many references |
  | references | the address of the target, in the order of the objects |
  | roots | the object, its kind (local variable, finalizer, handle, other), whether it pins, is weak, points inside of an object or is counted; for a local variable the method |
  | static fields | type, name of the field, the object, whether it belongs to a thread |
  | pairs of a weak table | key and value |
  | generations | stretches of addresses with their generation |

  The runtime tells the generations twice. Those before the objects are from before the collection, which moves objects, so only those
  behind the first objects count. A stretch in a part of the heap with a number that Rustide does not know has the
  generation "unknown", and so have its objects (decision).
- **MEMPROF-111** (stage 1) — **Objects and references belong together only by their order** (N4). One lost block makes
  everything behind it wrong, which is why MEMPROF-036 is strict. A runtime of .NET 11 or later can be asked to wait
  instead of dropping events (N5: the sixth form of the request). Rustide asks for that first and for the older form when
  it is refused, as the public tool does (N6). The buffer lies in the program itself, with 1,024 MB as its limit as in the
  public tool (N6).
- **MEMPROF-112** (all stages) — **What is not told**: names of the fields through which objects refer to each other (their place
  in the event is always 0, N4), values, texts of strings, lengths of arrays, stacks of creation. They need a dump (stage
  4) or samples (stage 5).
- **MEMPROF-113** (stage 4) — **Dumps are read in a separate .NET process** with ClrMD (MIT, N10), which gives fields with names
  and values, strings, arrays, delegates, the kinds of roots and the generations. It is a mode of the program in `host/`,
  like the ones for builds and tests, never the language host itself, so that a broken dump harms nothing else. It sends
  what MEMPROF-120 needs (decision). It writes that into three files in the folder of MEMPROF-100, which only the user can
  read: the objects as the runtime tells them, the bytes of the objects, and where the fields of each type are. The messages have
  only counts and lengths, never a text of the program. Rustide checks the files as it checks events, works out the texts and
  values of an object from its bytes when they are looked at, and deletes the files as soon as they are in the snapshot
  (decision, 2026-12-29).
- **MEMPROF-114** (stage 4) — **Reading a dump needs a part of the runtime that made it**, and a reader of the same processor
  architecture (N10). Rustide looks for that part beside the runtimes installed on this computer. Only on Windows can it be
  loaded from Microsoft's server (N10), and Rustide asks before it does. Otherwise it names the version that is missing
  (decision).
  Loading it from the server is not built yet: Rustide uses only the parts of installed runtimes with the same first two numbers
  of the version, the newest first, and otherwise names the version (2026-12-29).
- **MEMPROF-115** (all stages) — **Where it works**:

  | Program | Events (stage 1) | Dump (stage 4) |
  |---|---|---|
  | .NET 5 and later on Windows, Linux, macOS | yes (N7) | yes (N8) |
  | .NET Core 3.1 | yes (N1) | Windows and Linux (N8) |
  | .NET Framework 4.5 and later | no: it has no such connection | Windows only (documented P19) |
  | compiled ahead of time | no (N12) | no (N12) |
  | in a container | not from outside | its file only (decision) |

  On Linux and macOS the program must have the same folder for temporary files as Rustide (N1), and a dump can need the
  right to trace a process (N8).
- **MEMPROF-116** (all stages) — **How long the program stands still** cannot be promised (N1). For events it is the time to
  collect and to tell every object, so it grows with the number of objects and with how fast Rustide takes them. Therefore
  Rustide only checks and writes the arriving bytes to a file while the program stands still, and works on them afterwards
  (decision). For a dump it is the time to write the memory of the program to the drive.

### Data and limits

- **MEMPROF-120** (stage 1) — **Objects are numbers.** Each object has a number of 32 bits in the order of the addresses.
  Everything about objects is in plain arrays by that number, from stage 2 on in files that are read as if they were
  memory (decision).
  Only `rustide-platform` maps files (AGENTS.md rule 28). For 50 million objects with 125 million references, where 2.5 for
  each object is an assumption:

  | Array | Bytes each | Together |
  |---|---|---|
  | address | 8 | 400 MB |
  | type | 4 | 200 MB |
  | size, larger ones in a list of their own | 4 | 200 MB |
  | references, with the start of each object's | 4 + 4 | 700 MB |
  | the same backwards | 4 + 4 | 700 MB |
  | direct dominator | 4 | 200 MB |
  | retained size | 8 | 400 MB |
  | order and end in the tree of dominators | 4 + 4 | 400 MB |
  | distance to the nearest root, from which the shortest path follows | 4 | 200 MB |

  Together 3.4 GB on the drive. The arriving events need about 3.1 GB more until they are worked on (32 bytes for an object
  and 12 for a reference, N3).
- **MEMPROF-121** (stage 1) — **Sets are ranges or lists.** The objects of a type and what an object retains are ranges of an
  ordered array. Other sets are a list of numbers or, when they have more than a thirty-second of all objects, one bit for
  each object (decision).
- **MEMPROF-122** (stage 1) — **Dominators** are worked out with the simple form of the algorithm of Lengauer and Tarjan, which
  was among the steadiest on large graphs (N14), without recursion, because a linked list can be millions of objects deep.
  All roots hang below one that is made up, and an object that two of them hold is directly below it (decision).
- **MEMPROF-123** (stage 2) — **The file** begins with a name, a version and a table of its parts, each with its place, length,
  number of entries and a checksum. An unknown version is refused; an unknown part is skipped (decision).
  The format is that of ADR 0009. A file with the texts and values of a program has version 2, any other version 1.
- **MEMPROF-124** (stage 1 for the stream, stage 2 for files) — **Nothing that arrives is believed**, neither from a program nor
  from a file (decision; as `rustide-process-diagnostics` does). Every place and length is checked against the size of the
  file before it is used, every number of an object or a type against how many there are; the starts of references must
  rise, and the tree of dominators must have no circle. Limits: 1,000 million objects, 4,000 million references, 1 million
  types, 4 MB for one block of events. Beyond them the file is refused, or the snapshot ends, with a line that says which
  limit it was. The name of a type or of a static field has at most 4,096 characters. A longer one does not end the
  snapshot: it is cut to that length, and its last character is then `…`. A file with a longer one is refused (decision).
  Memory is taken only for bytes that are there. All objects together have at most 2^62 bytes.
  A reference to an address where no object begins is left out and counted. It does not make the snapshot incomplete, but the
  snapshot says how many there were (decision). So is a root that leads to no object.
  Following objects (MEMPROF-044) has limits of its own: 4 million stretches for one collection or waiting to be put in order,
  16 million pieces of memory that are followed from one snapshot on, 8 million stretches of collections that nobody was led
  through yet, and 30 seconds after a snapshot for its collection to be
  told. Beyond them the comparison is by type (decision).
  The limits for objects and references hold for all kept snapshots together. A snapshot that would pass them fails and
  says so; none that is kept is dropped for it (decision).
  Any program can listen in the place of a runtime. So Rustide connects only where the process itself listens: on Windows to a pipe that
  belongs to that process, on Linux and macOS to a socket of the user that is no link and is named after the number and the start
  of that process (decision).
- **MEMPROF-125** (stage 1) — **Too little memory**: before the dominators Rustide compares what they need with what is free. If
  it is not enough, the snapshot opens without retained sizes and says so, with a button that tries it all the same
  (decision). As long as snapshots are in memory, Rustide also compares before it reads the file and before it links the
  objects, and looks again after each 64 MB that it has taken for something whose amount the program did not tell before,
  such as names and roots. 512 MB have to stay free. If they would not, the snapshot fails and says how much is missing
  (decision). The memory can still go between such a look and the work. When the operating system refuses some, Rustide goes
  on: a snapshot that can be opened stays as it is without retained sizes, one that cannot be opened yet fails, and a
  comparison, a sorted table or What Holds It says so in its place. After an attempt with the button the tile also says why
  it has failed, until the next attempt (decisions).

### Speed

- **MEMPROF-130** (stage 1) — **The window never waits** (AGENTS.md rule 24): lists ask for the rows in view only. Sorting and
  filtering run in the background, and a new one cancels the one before (decision). Nor is anything that grows with the heap
  freed there, when a snapshot, a table or a document goes (decision).
- **MEMPROF-131** (stage 1) — **Budgets** (decision). They are targets, not results. `cargo xtask perf` measures those for 1 million
  objects on a made heap, other than the two for snapshots in files, which come with stage 2. Those for 10 million are listed there
  as not measured: before stage 2 the most memory passes its target. In a **scattered heap** the references that hold nothing go
  anywhere instead of to owners and neighbors, so that the processor seldom has the next object in its cache. Its target is higher,
  and still a wait that a person accepts (decision, 2026-12-26).

  | What | 1 million objects | 10 million | 50 million |
  |---|---|---|---|
  | from the end of the events to the list of types | 0.5 s | 4 s | 20 s |
  | to all retained sizes | 2 s | 25 s | 150 s |
  | to all retained sizes of a scattered heap | 3 s | — | — |
  | most memory of Rustide while it works | 150 MB | 700 MB | 3 GB |
  | memory for an open snapshot, once it is in files | 50 MB | 200 MB | 800 MB |
  | opening a finished file | 0.1 s | 0.1 s | 0.3 s |
  | What Holds It for one object | 0.1 s | 0.3 s | 1 s |
  | objects of a type, sorted | 0.1 s | 0.5 s | 2 s |

- **MEMPROF-132** (stage 3) — **What following costs the program** is measured before MEMPROF-044 or the samples are on at
  first (decision). Without them, and while no snapshot is taken, the program sends only the few events of its collections
  and once a second its counters, about 25 small events.
  Until it is measured, `memory-profiler.follow-objects` is off at first, and its description says why. `perf/README.md` says
  how to measure it.
  `memory-profiler.record-allocations` (MEMPROF-097) was measured on 2026-12-30 with programs of our own on .NET 11, the only
  runtime in `tools/`; .NET 10 and older ones were not tried:
  - A program that does nothing but allocate, about 7 GB a second, made 26,300 rounds a second without and 13,200 with
    recording (the middle ones of 35 runs of 4 seconds each), so it took twice as long. No event was missing.
  - One that allocates about 300 MB a second and works in between made 1,170 rounds without and 1,140 with recording (three
    runs of 8 seconds each), which is less than the runs differ among themselves.
  - In 3 of about 145 recorded runs the first program made about a tenth of the usual rounds; in none of 38 runs without
    recording. The cause is not known.

  So it stays off at first (decision, 2026-12-30). The sums were right: of arrays from 100 bytes to 200,000 bytes, each kind
  allocated alike, the estimates were within 5 % of what the program had counted. When Rustide did not read for 12 seconds,
  events were missing, and all of them were counted.
- **MEMPROF-133** (stage 5) — **Allocations** (decision, 2026-12-30): a question about 1 million samples is a target of 0.5 s, and it tells
  its progress. Recording does nothing on the UI thread. Measured on 2026-12-30 with 520,000 made samples that nearly all came
  another way, so that the limit of the places in the calls was reached: 1.4 s to put them together, 2 ms for a list, and 4 s
  and 6 s for the 4 million rows of the calls and the callers. The target is missed there. Real programs come the same few ways
  again and again: those of the first program of MEMPROF-132 came 19 ways.

### Automation

- **MEMPROF-140** (stage 1) — **Commands** for everything a person can do, also headless and through MCP (AGENTS.md rules 22, 61
  and 62; decision): `debug.memory-profiler`, `memory-profiler.attach`, `memory-profiler.detach`,
  `memory-profiler.take-snapshot`, `memory-profiler.cancel-snapshot`, `memory-profiler.delete-snapshot`,
  `memory-profiler.rename-snapshot`, `memory-profiler.compare`, `memory-profiler.open-type`,
  `memory-profiler.open-compared`, `memory-profiler.open-object`, and one for each view. Beside these there are commands for the smaller steps, such as
  filtering, sorting, selecting a row, a box or the tile of a snapshot, choosing a snapshot for a comparison and working
  out the retained sizes all the same. What the keys do is done by the same commands.
  `memory-profiler.take-snapshot` takes the argument `program`: with `debugged` it is about the program that is debugged,
  whose document it opens and brings to the front, and that is how Diagnostic Tools runs it. Without the argument it is
  about the document that was in front last. When there can be no snapshot, no document opens (decision).
  From stage 3 on there are for the page of the session (decision, 2026-12-29): `memory-profiler.show-session`,
  `memory-profiler.zoom-in-graph` and `memory-profiler.zoom-out-graph`, with a time around which they do it,
  `memory-profiler.show-stretch` with `start` and `end`, `memory-profiler.follow-graph`,
  `memory-profiler.show-whole-time`, `memory-profiler.point-in-graph` with a time, for which the legend then has the sizes,
  `memory-profiler.toggle-unmanaged-memory`, `memory-profiler.collect-garbage`, `memory-profiler.end-program`,
  `memory-profiler.snapshot-on-condition`, `memory-profiler.set-condition`, `memory-profiler.cancel-condition`,
  `memory-profiler.start-condition` and `memory-profiler.stop-condition`. Times
  are milliseconds since the session began.
  From stage 5 on (decision, 2026-12-30): `memory-profiler.record-allocations`, `memory-profiler.stop-recording-allocations`,
  `memory-profiler.show-allocations` with `start` and `end`, with `snapshot`, or with `before` and `after`;
  `memory-profiler.select-stretch` with `start` and `end` or nothing (MEMPROF-090);
  `memory-profiler.select-allocation-row` and `memory-profiler.toggle-allocation-row` with `number`, the place of a row in the
  answer, and `list`, which is `main` or `beside`; `memory-profiler.toggle-allocation-bars`, and
  `memory-profiler.set-allocation-middle` with `number`, or without it for everything;
  `memory-profiler.show-allocations-by` with `view` (`types`, `methods`, `calls`, `merged-calls`, `callers`, `parts` or
  `collected`), for all but the last two with `of`, and for `parts` with `kind` (`type`, `namespace` or `assembly`);
  `memory-profiler.toggle-allocation-part` with `row`; and `memory-profiler.close-allocations`, which also cancels. `of` and
  `row` are the field `row` of a row in the state, such as `method-12`, because several methods can have the same name. It counts
  until `memory-profiler.show-allocations` is run again.
- **MEMPROF-141** (stage 1) — **State** (decision): the session, the snapshots with their progress and why one failed, the
  two chosen snapshots with the pieces of their bars and the line below them, the
  comparison (whether it is one object by object, why not, and then the bytes that survived, are new and are dead), the subject and its view, and the rows of the present table in parts
  ([../shell/reading-long-state.md](../shell/reading-long-state.md)). Paths are told as lists of type, field and address
  with the root at the end, so that an agent can find a leak without a picture. They are the rows while What Holds It is
  shown, those of the shared stretch first, each with the name by which the commands call it (decision).
  The page of the session has a state of its own in parts, `memory-profiler.graph` (decision, 2026-12-29): the stretch in
  view, the present sizes and those at the pointer, the findings, the condition, and the sizes over the time, one row for a point
  of the graph as it is drawn, so that an agent gets as many as the picture has and not all that were measured.
  The allocations have one too, `memory-profiler.allocations` (decision, 2026-12-30): whether they are recorded and why not, in
  which stretches they were, how many samples there are and how many events are missing, the question with its answer or how
  far that is, and the rows in parts. In a tree each row says which rows are directly below it. Each number is told exactly as it was worked out, with its samples and whether it is rough.
  The question also has the first hundred rows in view with the selected one, and the same for what stands beside them.
- **MEMPROF-142** (stage 1) — **What an agent does with a program** (DIAGTOOLS-147, DEBUGRUN-073; decision, 2026-12-25) needs
  **Run Programs**: to attach, start, detach, collect, take or cancel a snapshot, set a condition and end a program.
  Deleting a snapshot, closing a document whose snapshots go with it, and replacing a file need **Delete Files**. The
  descriptions in MCPOPTIONS-022 cover this. Working out retained sizes although too little memory is free (MEMPROF-125) is
  for the user alone in any case, because it can slow down the whole computer (decision). A snapshot that an agent has begun
  goes on when the permission is switched off meanwhile (MCPOPTIONS-041), but the agent cannot cancel it any more. Its answer
  to a question that is open then is refused (decision).
- **MEMPROF-143** (stage 1) — **What an agent reads** (decision, 2026-12-25): the names of the running programs, and the types,
  objects, numbers, sizes, addresses and paths of a snapshot, are what programs hold, and tell what a person works on.
  They need **Read Program Output**.
  - Without it the states of MEMPROF-141, such as `debug.memory-profiler` and `memory-profiler.rows`, have the one field
    `withheld`, which says so and names the permission. It is the same text whatever is open, listed, taken or searched for,
    also without a document, and in every part that is asked for.
  - Nothing else tells it either: no other state, no question, no message of a command and not the status bar. The tab of
    the document is "Memory Profiler" for such an agent, without the name of the program. The questions of MEMPROF-038 and
    MEMPROF-100 leave out the names and sizes of the snapshots.
  - A person sees everything all the time.
- **MEMPROF-144** (stage 4) — **Read Program Memory**, a new permission in the group Programs, off by default,
  `mcp.allow-read-program-memory`: values of fields, texts of strings, elements of arrays, and everything worked out from
  them, such as the texts in Equal strings or how many objects a filter by text finds (ADR 0006, point 6; decision). The
  memory of a program can hold passwords and the data of people. Without it an agent is told that this is withheld and by
  which permission. The state `memory-profiler.values` tells types too, so it needs Read Program Output as well. Saving a
  snapshot that has contents to a file needs the permission too, because the agent could read the file. Taking one needs only
  Run Programs, because it tells the agent no text (decision, 2026-12-29).
  Such an agent may filter: its filter goes by names and addresses and leaves the texts out, and when nothing is found, the
  message says that. While the filter of somebody else has looked through the texts, the state `memory-profiler.rows` has
  `withheld` in the place of the rows and their number, the message of the table is withheld, and commands about a row of that
  table are refused in the same words whether there is such a row or not. Otherwise its rows have no texts, and the
  field `texts` says so and names the permission (decisions, 2026-12-29).
- **MEMPROF-145** (stage 1) — **Running programs that an agent sees**, with Read Program Output: name, number and start time,
  never the command line, which can hold secrets, nor the folder of the program (decision). MEMPROF-011 shows none to a
  person either.
- **MEMPROF-146** (stage 2) — **Files of an agent** are only in the folders it may use, for opening and saving (AGENTS.md rule
  63). The folder of MEMPROF-101 is closed to it as a folder; it reaches those snapshots through the commands (decision).
  A path that a command gets has to end with `.rtsnapshot`, or for `memory-profiler.open-file` with `.dmp` (decision, 2026-12-29).

- **MEMPROF-147** (stage 1) — **What each command needs from an agent** (decision, 2026-12-25). The permission is looked at before
  anything else, so a refusal is the same whatever the arguments are and whatever is open (MCPOPTIONS-040).

  | Commands | For an agent |
  |---|---|
  | `debug.memory-profiler`, `memory-profiler.refresh-programs`, `memory-profiler.move-splitter`, the commands for columns (MEMPROF-007) | harmless: they give away nothing |
  | `memory-profiler.attach`, `memory-profiler.detach`, `memory-profiler.take-snapshot`, `memory-profiler.take-snapshot-with-contents`, `memory-profiler.cancel-snapshot`, `diagnostic-tools.take-snapshot`, `memory-profiler.collect-garbage`, `memory-profiler.snapshot-on-condition`, `memory-profiler.set-condition`, `memory-profiler.cancel-condition`, `memory-profiler.start-condition`, `memory-profiler.stop-condition`, `memory-profiler.end-program` and the answer "End Program" to its question, `memory-profiler.record-allocations`, `memory-profiler.stop-recording-allocations` | Run Programs |
  | `memory-profiler.delete-snapshot`; the answer "Delete" to its question; the answer that closes a document with its snapshots | Delete Files; before exiting also Exit Rustide |
  | `memory-profiler.work-out-retained-sizes` | not possible, user only |
  | `memory-profiler.save-snapshot` for a snapshot with contents | Read Program Output and Read Program Memory |
  | `memory-profiler.open-equal-strings`, `memory-profiler.open-nearly-empty-arrays`, `memory-profiler.open-event-handlers`, `memory-profiler.copy-value`, `memory-profiler.show-more-text`; the part `contents` of the overview in `debug.memory-profiler` (decision, 2026-12-29) | Read Program Output and Read Program Memory |
  | every other command of the feature: what shows, searches, filters, sorts, selects, chooses, compares or renames | Read Program Output, because what comes of it tells what there is |

  Attaching without a process number takes the selected row. An agent without Read Program Output has to give the number then
  and is told so, because the row is what a person or another agent has chosen (decision).
- **MEMPROF-148** (stage 1) — **Names are not believed** (decision, 2026-12-25; MEMPROF-124). A program chooses the names of its types
  and fields, and its own. In all that Rustide shows and tells, control characters, line breaks among them, and characters
  that change the direction of writing are shown as the replacement character U+FFFD, as in QUESTION-068. The name of a
  program has at most 4,096 characters, as that of a type. In the states a name stands only in the fields for names and in
  the texts that a person reads; a row is known by its number and never by a name of the program.
- **MEMPROF-149** (stage 1) — **Go to Source Code for an agent** (decision, 2026-12-25) looks only through files that the agent may
  use: those in its folders, links followed, and not in the folders that are closed to agents (MCPOPTIONS-054,
  MCPOPTIONS-059). A declaration elsewhere is as if there were none: no document opens, and neither the status bar nor the
  number of declarations tells of it.

### Extras

- **MEMPROF-150** (stage 6) — **Marks** (documented P11): an object gets one of ten numbered marks or one with a name and color
  of its own, and is found by it in every view and, with MEMPROF-044, in the other snapshots of the session. The tile of a
  snapshot links to its marked objects (documented P16).
- **MEMPROF-151** (stage 6) — **Export** writes the present table as CSV or JSON (decision), and an object or set with what it
  refers to, up to a chosen depth, as JSON (documented P5, P11).
- **MEMPROF-152** (stage 6) — **Snapshots from the command line** (documented P20): `rustide-cli` takes one of a process by its
  number, now, after a time or when memory passes a limit, and writes the file of MEMPROF-102, for use on a server or in a
  build.

## Measurements

None were taken: the pictures on the pages are scaled, and nothing was operated. Sizes are those of Rustide's documents,
tables and tool windows. Taken from pictures, as proportions only:

| Item | Value | How measured |
|---|---|---|
| Trail | about a quarter of the width | picture P22, by eye |
| Chart and tree of Dominators | about three fifths and two fifths | picture P23, by eye |
| Types and callers of allocations | two halves | picture P18, by eye |
| Legend of the graph | at the right, about a quarter of the width | picture P1, by eye |

## Edge cases

- **The runtime does not answer the graph**, or the program is no longer heard from: the graph shows what the operating system tells,
  which is the private bytes as one area, and a line says that the parts of the heap are not known (decision).
- **The program ends while it tells its objects**: the snapshot is incomplete (MEMPROF-036), and the session ends as in
  MEMPROF-028.
- **The program gets no memory for the events**: some are lost even when it waits (N1); the same.
- **Another tool takes a snapshot at the same time**: names of types can be missing, because the runtime tells each only the
  first time (N4). Rustide first opens and closes a short stream of its own, as the public tool does (N6); types that still
  have no name are those of MEMPROF-053.
- **A type that is in only one of two compared snapshots**: a row with 0 at the other side, which is no link.
- **Objects that hold each other in a circle** without a root are not in a snapshot, since it follows a collection.
- **A path through thousands of objects**, such as a linked list: What Holds It shows the first 20 and the last 20 boxes with
  a row between them that says how many are left out and opens them, the next 1,000 with each click, so that a list of millions
  cannot stop the window (decision). The state has all of them, in parts.
- **A 32-bit program**: addresses are shorter; everything else is the same for events. A dump needs a reader of 32 bits
  (N10).
- **The drive is full while events arrive**: the snapshot fails with that reason, its files are deleted, and the program goes
  on (MEMPROF-107).

## Out of scope

- Native memory by what allocated it. The graph shows only how much is not managed.
- What the product offers and Rustide leaves out: see the next section.

## All features that were found

The stage of each feature, or why it is left out.

| Feature | Source | Stage or reason |
|---|---|---|
| Profile a program that is debugged | decision | 1 (MEMPROF-010) |
| Attach to a running program | P17 | 1 (MEMPROF-011) |
| Attach by dragging a sign onto a window | P23 | left out: the list does the same on every system |
| Show the programs of other users with more rights | P17 | left out: Rustide does not raise its rights (MEMPROF-012) |
| Start a project or an executable file | P17 | 3 (MEMPROF-013, 016) |
| Saved run configurations, wizard | P17 | left out: launch profiles do it |
| Programs started by the program | P17 | 3 (MEMPROF-015) |
| Filters for processes by pattern | P17 | left out: a choice from the list instead |
| Wait for a program that starts later | P17 | left out: it can be started with the profiler or attached to |
| Start under IIS or IIS Express, as a Windows service, WCF or WinRT | P17 | left out: only on Windows and tied to Microsoft's servers; attaching works for .NET 5 and later |
| Start MAUI programs and app bundles of macOS | P23 | left out as kinds of start; attaching works where the runtime has the connection |
| .NET Framework | P23 | 4, by dump |
| Programs in containers | P17 | left out: the connection is inside of the container; its dump files open in 4 |
| Live graph by generation, large and pinned objects | P16 | 3 (MEMPROF-021) |
| Frozen objects | P4, P9, P23 | 2 in snapshots (MEMPROF-077); not in the graph (MEMPROF-023) |
| Unmanaged memory, switched on and off | P16 | 3 (MEMPROF-022) |
| Collections shown with the graph | P23 | 3 (MEMPROF-024) |
| Numbers at a point of the graph | P16 | 3 (MEMPROF-022) |
| Findings while it runs: pressure, pinned, growth | P16 | 3 (MEMPROF-027) |
| Collect garbage by button | P16 | 3 (MEMPROF-024) |
| Take a snapshot by button | P16 | 1 (MEMPROF-032) |
| Snapshot on a condition, limit of their number | P16 | 3 (MEMPROF-026) |
| Detach, end the program | P16 | 1 and 3 (MEMPROF-020) |
| List of snapshots with sizes, names, links | P16 | 1 (MEMPROF-030) |
| Work on snapshots only when they are opened | P23 | left out: it runs in the background at once (MEMPROF-034) |
| Compare two snapshots by type | P15 | 1 (MEMPROF-041) |
| New, dead, surviving objects | P15 | 3 (MEMPROF-043) |
| Group and filter a comparison | P15 | filter 1, groups 2 (MEMPROF-061, 062) |
| Compare with a snapshot of another session | P15 | 2 (MEMPROF-045) |
| Overview with rings | P3 | 2 (MEMPROF-066) |
| Finding: equal strings | P3 | 4 (MEMPROF-067) |
| Finding: sparse arrays | P3 | 4 (MEMPROF-067) |
| Finding: objects with finalizers | P3 | 2 (MEMPROF-067) |
| Finding: event handlers | P3 | 4 (MEMPROF-067) |
| Findings: four kinds for WPF | P3 | 4 (MEMPROF-067); open question 3 |
| How full the heap is, pinned objects | P4 | 2 (MEMPROF-068) |
| Objects that nothing holds | P4, P19 | 4 (MEMPROF-105) |
| Sets of objects and the trail | P22 | 2 (MEMPROF-060) |
| Several analyses of one session side by side | P22 | left out: a saved snapshot can be opened beside it |
| Back and forward | P23 | 2 (MEMPROF-060) |
| List of types | P5 | 1 (MEMPROF-050) |
| Group by namespace, assembly, interface | P5 | 2 (MEMPROF-061) |
| Filter by parts of names; signs for arrays and others | P5 | 1; a menu in 2 (MEMPROF-062) |
| Find objects by address, strings by text | P8 | 2 and 4 (MEMPROF-062) |
| What a set retains | P5 | 2 (MEMPROF-063) |
| Dominators as a tree | P6 | 2 (MEMPROF-070) |
| Dominators as rings and as bars | P6 | 2 (MEMPROF-071) |
| Similar retention | P7 | 2 (MEMPROF-075) |
| Shortest path of a set to the nearest root | picture P22 | left out: Similar Retention shows it for each group |
| Generations of a set | P9 | 2 (MEMPROF-077) |
| List of objects | P8 | 1 (MEMPROF-055) |
| Main paths that keep an object | P13 | 1; names of fields 4 (MEMPROF-056) |
| Kinds of roots | P14 | 1; those that only a dump tells 4 (MEMPROF-058) |
| Objects that it refers to | P12 | 2 (MEMPROF-081) |
| Values of its fields | P12 | 4 (MEMPROF-084) |
| Objects that refer to it | P12 | 2 (MEMPROF-082) |
| Shortest path from each root, merged paths | P13 | 2 (MEMPROF-083) |
| Which calls created an object or a set | P10 | 5, for samples (MEMPROF-094) |
| Allocations over a stretch of time by type, method, call tree, part | P18 | 5 (MEMPROF-092) |
| Samples of allocations | P18 | 5 (MEMPROF-091), on all systems |
| All allocations, exact | P18 | left out (MEMPROF-096); open question 1 |
| Allocated and collected between snapshots | P18 | 5 (MEMPROF-095) |
| Go to the declaration of a type | P23 | 1 (MEMPROF-052) |
| Paste a stack and go to its code | P23 | left out: it has nothing to do with memory |
| Keep sessions, limits of size and age | P21 | 2 (MEMPROF-101) |
| Save, give to others, open | P21 | 2 (MEMPROF-102) |
| Read the files of the product | P21 | left out: a private format, which nobody may look into |
| Open dumps of Windows and Linux | P19 | 4 (MEMPROF-104), of macOS too |
| Open `.gcdump` | N1 | 2 (MEMPROF-103); not found among the features of the product |
| Marks on objects | P11 | 6 (MEMPROF-150) |
| Export of objects | P5, P11 | 6 (MEMPROF-151); not in the binary forms |
| Command line | P20 | 6 (MEMPROF-152) |
| Control from the code of the program, a program that profiles itself | P20 | left out: needs a package of ours in other programs |
| Checks of memory in unit tests | P24 | left out: a library for tests, not a part of the IDE |
| Use inside of the IDE | P23 | all of it |

## Open questions

1. **Exact allocations**: is a native component wanted that Rustide loads into the user's program at its start? Only that
   gives every allocation with its stack. It would be a new kind of part, with unsafe code for each system. Default: no,
   samples are enough.
2. **A snapshot at a pause of the debugger** was seen to work in Visual Studio (DIAGTOOLS-081), and with events it cannot. Is
   it good enough that the button says so until stage 4? Default: yes.
3. **Findings for WPF** are four of the eight findings of the product, for one toolkit of Microsoft. Are they wanted? Default:
   yes, last in stage 4.
