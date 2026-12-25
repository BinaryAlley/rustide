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
| N4 | `R/src/coreclr/vm/eventtrace_gcheap.cpp`, `R/src/coreclr/vm/gcenv.ee.cpp` | when and how the heap is told |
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
- **MEMPROF-003** (stage 1) — **Its areas** (picture P22): at the left, over the whole height, the trail (MEMPROF-060); right of it, from top
  to bottom, a row of buttons with the views of the present subject, of which the chosen one is highlighted; one line of
  text that says what the view shows; a row with a filter box and Clear; and the view. The trail is about a quarter of the
  width (picture P22) and a splitter changes that (decision). In stage 1, which has no trail, the left area lists the
  snapshots (MEMPROF-030).
- **MEMPROF-004** (stage 1) — **Three ways to open it** (decision): Debug > Memory Profiler (`debug.memory-profiler`); Take Snapshot
  and the numbers of a snapshot in Diagnostic Tools, which open this document on that snapshot; from stage 2 on, opening
  a snapshot file as any other file. Without a session it says so and offers what MEMPROF-010 lists.
- **MEMPROF-005** (stage 1) — **One table for DIAGTOOLS-083 and here** (decision). Where the two differ in the names of columns, those
  of MEMPROF-050 hold. The switch Show Just My Code of DIAGTOOLS-083 is the grouping and filter of MEMPROF-061 and 062.
- **MEMPROF-006** (all stages) — **What is not built yet** is in the not-implemented red (AGENTS.md rule 30). Views that a snapshot cannot
  have, such as values in one that was told by events, are something else: they are dimmed and say why (decision).

### Choosing a program

- **MEMPROF-010** (stage 1) — **The program of the debugging session** is used when there is one (decision). Its snapshots belong to the
  session and stay after its end.
- **MEMPROF-011** (stage 1) — **Attach to a running program** (documented P17). A list shows the running .NET programs of the user: name,
  process number and start time (columns: decision). A program counts as one of .NET when its runtime offers the diagnostics connection
  (N5). A box above filters the list. Double-click or Attach begins the session (decision).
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

### While the program runs

- **MEMPROF-020** (stage 1) — **The bar of the session** (picture P1) holds the name and number of the program at the left and the buttons at
  the right: Take Snapshot, Detach, and from stage 3 on Collect Garbage, Snapshot on Condition and End Program. Detach
  shows only for a program that Rustide attached to (documented P16), and the program runs on. End Program asks first, as it can lose
  data (documented P16 for the warning, decision for the question).
- **MEMPROF-021** (stage 3) — **The graph** (pictures P1, P16, P23) draws the memory over the time as areas on top of each other, from below:
  large objects, pinned objects, generation 2, generation 1, generation 0, and what is not managed, with a line over the
  sum. It uses the time line, ruler, scale and following of Diagnostic Tools (DIAGTOOLS-020 to DIAGTOOLS-028; decision, AGENTS.md rule 58).
- **MEMPROF-022** (stage 3) — **The legend** at the right of it (picture P1) names each area with its mark and its present size. With the
  pointer over the graph it shows the sizes at that moment (documented P16: by a click). Unmanaged memory has a box that takes it out of the graph
  (documented P16).
- **MEMPROF-023** (stage 3) — **What the numbers are** (decision). The runtime tells the sizes of the parts of the heap only at the end of a
  collection (N2). Between two collections the areas therefore stay level, and what was allocated since is a lighter
  area of its own on top, worked out from the runtime's counters. Unmanaged memory is the private bytes
  (DIAGTOOLS-112) less the heap; it is an estimate, and its description says so. Frozen objects are not in these numbers (N2) and show in
  snapshots only.
- **MEMPROF-024** (stage 3) — **Collect Garbage** makes the program run a full collection of all generations, during which it stands still
  (documented P16, N4). The graph marks it like any other collection.
- **MEMPROF-025** (stage 3) — **A snapshot in the graph** is an upright line over its whole height with a small label with its name at the
  top (picture P16). A click on the label selects the snapshot in the list, a double-click opens it (decision).
- **MEMPROF-026** (stage 3) — **Snapshot on Condition** opens a small dialog (picture P23, documented P16) with a check box and a number for
  each: memory has grown by so many MB; by so many percent; has passed so many MB; every so many minutes; and one that limits
  how many are taken. While a condition is active the button is highlighted and a click on it ends that (decision).
  Growth is counted from the last snapshot, or from the start of the condition. No condition takes one within 10 seconds after the last (decision).
- **MEMPROF-027** (stage 3) — **Findings while it runs** (documented P16), as a line of small marks above the graph; a click on one selects its stretch. Garbage
  collection took more than 30% of the time; large objects grow fast; pinned objects in generation 0. The product does not
  say when growth is fast: Rustide takes it as twice the size within 10 seconds and at least 50 MB (decision).
- **MEMPROF-028** (stage 1) — **After the end** of the program its snapshots stay and can be looked at (documented P1).

### Snapshots

- **MEMPROF-030** (stage 1) — **The list** (pictures P2, P16). One tile for each snapshot, in the order of time: its name, a pencil to rename it,
  the total memory of the process, the size of the heap, the size of the objects in it, the number of objects, a small
  upright bar that shows the three sizes in proportion, and a check box that adds it to the comparison. A small triangle at a number says whether it
  has grown or shrunk since the snapshot before. The name and the number of objects are links that open the snapshot.
- **MEMPROF-031** (stage 1) — **Names**: "Snapshot 1" and so on, counted in the session (decision). Renaming is in place, as in the Solution
  Explorer (decision).
- **MEMPROF-032** (stage 1) — **Take Snapshot** (`memory-profiler.take-snapshot`) does not end the session (documented P16). It runs a full
  collection first, so that only objects that something still holds are in it (documented P14, N1).
- **MEMPROF-033** (stage 1) — **The program stands still** while the runtime tells its objects (N4: the walk is part of a collection that stops everything; N1 warns of a long time
  for a large heap). The button's description says so in our words. While it lasts the tile shows what goes on, how many objects have
  arrived, and for how long, and afterwards how long the program stood still (decision).
- **MEMPROF-034** (stage 1) — **Steps after that** run in the background while the program runs on: ordering, dominators, retained sizes. Each shows
  its progress, the snapshot can be opened as soon as the types are counted, and columns that are not ready show a sign
  for it instead of a number (decision).
- **MEMPROF-035** (stage 1) — **Cancel** ends it at any time. The runtime is told to stop; the collection it is in runs to its end, because
  nothing can end it (decision). A canceled snapshot leaves no tile and no file.
- **MEMPROF-036** (stage 1) — **An incomplete snapshot is none.** A runtime before .NET 11 drops events when it cannot get rid of them fast
  enough, so a large heap can arrive with gaps (N1, N5). Rustide checks that every numbered block of objects, references and roots
  is there, that there are as many references as the objects announce, that the numbers of the events of each thread have no
  gap (N13), and that the end of the collection was told. If not, the tile says that the program told its objects
  incompletely and offers to try again; from stage 4 on also to take a dump instead, as N1 advises (decision).
- **MEMPROF-037** (stage 1) — **At a pause of the debugger** a program cannot tell its objects, because its runtime stands still too
  (DIAGTOOLS-114). Take Snapshot is dimmed and says that it works while the program runs. This limits DIAGTOOLS-081 until
  stage 4, in which a dump made from outside takes its place (decision; open question 2).
- **MEMPROF-038** (stage 1) — **Delete** removes a snapshot with its files after a question (decision).
- **MEMPROF-039** (stage 1) — **Only one at a time** for one program (decision). A runtime that does not begin within 30 seconds, as in
  DIAGTOOLS-114, or sends no more for 60 seconds, has failed: the tile says which. The time as a whole has no limit.

### Comparing two snapshots

- **MEMPROF-040** (stage 1) — **Choosing them**: with two boxes checked, a row below the list names both, with bars for their sizes, and has Compare and
  Clear (picture P2). The older one is always what the newer one is compared with, whichever was checked first (documented P15). A
  third checked box takes the place of the one that was checked first (decision).
- **MEMPROF-041** (stage 1) — **Comparing by type** (documented P15 for snapshots of different sessions): a table with Type, Objects before, Objects after, Objects difference,
  Bytes before, Bytes after, Bytes difference, and a first row for all together. Sorted by the difference in bytes, the largest growth on
  top (decision). Growth and shrinking have the marks and colors of DIAGTOOLS-082.
- **MEMPROF-042** (stage 1) — **From there on**: a number of objects is a link that opens the objects of that type in that snapshot (documented P15).
- **MEMPROF-043** (stage 3) — **Comparing objects one by one**, for two snapshots of one session (documented P15; picture P2): Type, Surviving, New and Dead objects,
  their difference, and the same four in bytes. New are those that came after the older snapshot, dead those that are gone in the
  newer one, surviving those in both. The difference is new less dead. A click on a number asks in which snapshot to open the set, when
  it is in both.
- **MEMPROF-044** (stage 3) — **How it knows an object again** (decision). A collection moves objects, so an address says nothing by itself.
  From the first snapshot on, the runtime tells of each collection which stretches of memory survived it and where they
  went (N3, N4), and Rustide follows the objects through all of them. That costs the program time at each collection, so
  the setting `memory-profiler.follow-objects` can switch it off. Without it, or when any of these events was lost, the table is
  that of MEMPROF-041 with a line that says why.
- **MEMPROF-045** (stage 2) — **With a snapshot of another session**, such as one before a change to the code, from a file (documented P15):
  always by type, matched by the full name of the type and its assembly without its version (decision).

### One snapshot: the list of types

- **MEMPROF-050** (stage 1) — **The columns** (documented P5): Type, with the namespace after the name in a dimmer color (picture P22); Objects; Bytes, the sum of their own sizes;
  Retained Bytes, what would at least be freed if all of them were gone. The first row sums up all. It is sorted by Retained Bytes at first (documented P1).
- **MEMPROF-051** (stage 1) — **Retained Bytes of a set** counts each object once: the retained sizes of those of its objects that no other object of the
  set dominates (worked example on a picture of P5: "at least", since objects that several of the set hold together are not in it).
  So it is never more than the whole heap (decision).
- **MEMPROF-052** (stage 1) — **Double-click or Enter** opens the objects of the type (documented P5). Go to Source Code in its context menu opens the declaration of a
  type of the solution (documented P23).
- **MEMPROF-053** (stage 1) — **Names of types** are written as in C#: `List<string>`, `Order[]`, `Outer.Inner` (decision). A type whose name the
  runtime did not tell is "Unknown type" with its number.

### One object: what holds it

- **MEMPROF-055** (stage 1) — **The objects of a type** (documented P8): Type, Address, Bytes, Retained Bytes, sorted by Retained Bytes (decision).
  Double-click opens one of them. The list can have millions of rows and still scrolls and sorts as MEMPROF-130 says.
- **MEMPROF-056** (stage 1) — **What Holds It** is the first view of an object (decision). It draws the paths upwards from the object as small boxes with the
  names of the types, joined by arrows that point at what is held (picture P2). First the stretch that all paths share;
  below a line with the number of ways that are left, the ways side by side, each down to its root, whose kind and name
  stand at the end (picture P2).
- **MEMPROF-057** (stage 1) — **Which paths** (documented P13: those that differ most, near copies left out; the rule is a decision). The first is the shortest path to
  a root. Each next one is the shortest that shares no object with the ways before it beyond the stretch that all share. At most five are
  shown, with a line that says when there are more. Equally short ones are taken in the order of their addresses, so
  that the same snapshot always gives the same picture. References from an object that is kept only by what it holds itself lead to no root
  and are no path.
- **MEMPROF-058** (stage 1) — **The kinds of roots** (documented P14; N3, N4 for what the runtime tells): local variable, with the name of its method when it is
  known; static field and static field of a thread, with type and name; handle, pinning handle, counted handle; waiting for its
  finalizer; other. A weak handle holds nothing and is no root (documented P14, N6). A value that lives only as long as another object, as
  in a `ConditionalWeakTable`, is held by that object, not by a root (N10; decision).
- **MEMPROF-059** (stage 1) — **A box is a link**: a click selects it and shows its address and sizes, a double-click opens that object (documented P13). The wheel
  scrolls the drawing up and down, with Shift sideways (documented P13). In stage 1 the names of the fields along the
  arrows are missing, except for static fields, because the runtime does not tell them (MEMPROF-112); a line below the drawing says so.
