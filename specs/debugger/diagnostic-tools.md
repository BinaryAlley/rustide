# Diagnostic Tools

Observed in: Visual Studio 2022 Community (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-25, with a small console program of our own for .NET 9 that allocates in waves, uses the
processor in bursts, writes output, and throws and catches exceptions
Sources: the observation, and Microsoft's public documentation, named by its number below:

1. https://learn.microsoft.com/en-us/visualstudio/profiling/running-profiling-tools-with-or-without-the-debugger?view=vs-2022
   (when the window shows, its Events tab)
2. https://learn.microsoft.com/en-us/visualstudio/profiling/memory-usage?view=vs-2022 (snapshots of the heap)
3. https://learn.microsoft.com/en-us/visualstudio/profiling/beginners-guide-to-performance-profiling?view=vs-2022 (use of the
   processor by function)
4. https://learn.microsoft.com/en-us/visualstudio/profiling/dotnet-counters-tool?view=vs-2022 (counters)
5. https://devblogs.microsoft.com/devops/diagnostic-tools-debugger-window-in-visual-studio-2015/ (the parts of the window, the
   kinds of project; from 2015)
6. https://devblogs.microsoft.com/devops/searching-and-filtering-the-events-tab-of-the-diagnostic-tools-window/ (filter and
   search of the Events tab)

## Summary

While a program is debugged, this window draws its memory, its garbage collections and its use of the processor on one
time line that moves with the present, and marks on it where the program paused. A user looks at it to see whether
memory grows, how often garbage is collected, and what a step or a stretch between two breakpoints cost. It opens by
itself when a session starts.

Requirements are marked **observed**, **public documentation** with the number of the source, **inferred** or
**decision** (a choice for Rustide that the observation does not settle).

## Stages

| Stage | What the user can do after it |
|---|---|
| 1 | see the window in every session: the time line, memory with garbage collections, the processor, pauses; zoom, scroll and select; the tabs Summary and Events |
| 2 | take and compare snapshots of the heap, record the processor by function, show counters as graphs |

## Words

- **Time line**: the ruler and the graphs below it, which share one scale of time.
- **View**: the stretch of time that the time line shows. **Following**: the view moves with the present.
- **Selection**: a stretch of time that the user or a pause has chosen. The tabs show only what lies in it.
- **Session time**: the time that the program has run in this session. It stands still while the program is paused.

## Requirements

### When it shows

- **DIAGTOOLS-001** (stage 1) — **Start Debugging opens the window by itself** (observed; public documentation 1). It is
  part of the arrangement of windows of a session (DEBUGRUN-003): it comes when the session starts and goes when it ends
  (observed).
- **DIAGTOOLS-002** (stage 1) — **A window that the user closes stays closed**, in this session and in the next one
  (observed) and all later ones (inferred), until the user shows it again; then it comes with every session again
  (observed). No message says so (observed).
- **DIAGTOOLS-003** (stage 1) — **Show Diagnostic Tools**, Ctrl+Alt+F2, in Debug > Windows, shows it (observed). The row
  is there with and without a session, after Output (observed; DEBUGRUN-014). In a session it comes back at the place
  and with the size it had (observed). The command is `view.diagnostic-tools`.
- **DIAGTOOLS-004** (stage 1) — **Data is collected also while the window is closed**: shown after 26 seconds, it had
  all 26 seconds (observed).
- **DIAGTOOLS-005** (stage 1) — **Start Without Debugging** (Ctrl+F5) shows no window and collects nothing (observed).
- **DIAGTOOLS-006** (stage 1) — **The option** "Enable Diagnostic Tools while debugging" of Debugging > General
  (OPTDEBUG-001), on by default (observed for the operator's settings; public documentation 1 and 3 say that it shows
  unless it was switched off). The setting is `debug.diagnostic-tools`. Off:
  - nothing is collected; a window that is part of the arrangement still opens, with one centered line of text that says
    that it is switched off in the options (observed). The toolbar then has only the menu Select Tools (observed);
  - Show Diagnostic Tools shows it and asks whether to switch the option on, with Yes and No (observed). Yes switches it
    on (observed), and the line of text then says that it works from the next session on (observed). It does not begin
    in the middle of a session (observed).
- **DIAGTOOLS-007** (stage 1) — **Which programs**: every .NET program that Rustide starts under the debugger. The
  product supports programs for .NET, ASP.NET, ASP.NET Core and native code (public documentation 2 and 3). A program
  that Rustide attaches to is supported as well (public documentation 5).
- **DIAGTOOLS-008** (stage 1) — **When a tool cannot collect** (the runtime does not answer, the system refuses the
  numbers), its graph stays, empty, with one sentence that says why; the other graphs and the session go on (decision;
  AGENTS.md rule 30). This sentence, and the one of a window without data (DIAGTOOLS-101), break into lines where they
  have less room (decision, 2026-12-25).

### Where it is and what it holds

- **DIAGTOOLS-010** (stage 1) — **Place in a session**: docked, between the documents and the window at the right edge,
  over the whole height, 461 px wide of 1920 (observed, in the operator's arrangement; the default of the product was
  not seen).
- **DIAGTOOLS-011** (stage 1) — **From top to bottom** (observed): title bar; a bar with information if there is one
  (DIAGTOOLS-016); toolbar; the line with the session time; the ruler; the graphs; a horizontal scroll bar; a splitter;
  tabs with their content. The splitter shares the height between the graphs and the tabs; if the graphs do not fit,
  they get a vertical scroll bar (observed).
- **DIAGTOOLS-012** (stage 1) — **Toolbar** (observed), from the left: Select Tools (a gear); a separator; Output (a
  sheet with an arrow to the right); a separator; Zoom In and Zoom Out (magnifiers with plus and minus); Reset View
  (bars with a bent arrow), which is dimmed while the view follows at its first scale and nothing is selected.
- **DIAGTOOLS-013** (stage 1) — **Select Tools** opens a menu with a box for each tool, all checked at first (observed):
  CPU Usage, .NET Counters, Memory Usage; and below a line Settings... (observed). A tool whose box is cleared has no
  graph and no tab from the next session on (inferred from DIAGTOOLS-016). .NET Counters and Settings... are stage 2.
- **DIAGTOOLS-014** (stage 1) — **Output** shows the Output window with a source of its own, in which the tools report
  their problems (observed). The command is `diagnostic-tools.show-output`. It chooses the source "Diagnostic Tools" and
  shows the window whether or not a session runs, also when the tools have reported nothing yet: then the source is
  empty (decision, 2026-12-25). It changes nothing in Diagnostic Tools.
- **DIAGTOOLS-015** (stage 1) — **The line with the session time** reads "Diagnostics session: 25 seconds", from one
  minute on "Diagnostics session: 1:01 minutes" (observed). With a selection its length follows in parentheses, in the
  unit that fits: "(1 ms selected)", "(7.151 s selected)", "(5:36 min selected)" (observed). It counts on every second
  while the program runs and stands still at a pause (observed).
- **DIAGTOOLS-016** (stage 1) — **Changed tools count from the next session on.** A bar in our own words says so, below
  the title bar, with a blue information sign and a cross that closes it (observed; the product also shows it when the
  menu was only opened, which Rustide does not copy: decision).

### Time line and ruler

- **DIAGTOOLS-020** (stage 1) — **Time begins at 0** with each session, and all graphs share the scale of the ruler
  (observed).
- **DIAGTOOLS-021** (stage 1) — **First scale**: 10 seconds are 140 px, so that 387 px show 27.6 seconds (observed).
  Whether a wider window shows more time or stretches it is open (question 1).
- **DIAGTOOLS-022** (stage 1) — **Marks of the ruler** at this scale (observed): a short one each second, a longer one
  each 5 seconds, and a line over the full height each 10 seconds with its time at the right of it. The line of 10
  seconds goes on through all graphs as a grid line. At other scales the distance of the labels is a round number: 1, 2,
  5, 10, 20 and 100 seconds and 5 milliseconds were seen.
- **DIAGTOOLS-023** (stage 1) — **Labels** (observed): "40s"; from one minute on "1:00min"; with fractions if the scale
  needs them, "15.285s", "8:10.885min".
- **DIAGTOOLS-024** (stage 1) — **Following** (observed). New data is drawn at the right of what is there. The view
  stands still while it has room; when the data comes to its right edge, the view jumps on by a third of its length. So
  the newest data lies between two thirds and the whole of the width, and what is drawn does not move in between.
- **DIAGTOOLS-025** (stage 1) — **The scroll bar** shows as soon as the session is longer than the view (observed).
  Moved away from the end, the view stands still, the session time goes on, and the graphs are still filled where they
  are in view (observed). Moving it back to the end lets the view follow again (inferred). While the window shows no
  session there is nothing to scroll: `diagnostic-tools.scroll-to` is refused and says so (decision, 2026-12-25).
- **DIAGTOOLS-026** (stage 1) — **Zoom In** and **Zoom Out** halve and double the time in the view, around its middle
  (observed). Afterwards the view no longer follows after Zoom In (observed); after Zoom Out it does when the present is
  in it (inferred). The wheel does not zoom (observed without a modifier).
- **DIAGTOOLS-027** (stage 1) — **Reset View** goes back to the first scale at the present, drops the selection and
  follows again. In the product the first click selected everything up to that moment and stood still, and only the
  second did this (observed twice); Rustide needs one click (decision).
- **DIAGTOOLS-028** (stage 1) — **Context menu of the graphs** (observed): Zoom In, Zoom To Selection, Zoom Out, Reset
  View. Zoom To Selection makes the selection fill the view (inferred).

### Selecting

- **DIAGTOOLS-030** (stage 1) — **Dragging over a graph selects** the stretch (observed); over the ruler too (public
  documentation 5). The two white handles in the ruler stand at its ends; without a selection they stand at the ends of
  the view (observed). Dragging a handle moves that end (inferred).
- **DIAGTOOLS-031** (stage 1) — **What lies outside the selection** is covered by a half transparent gray, in the ruler
  and all graphs (observed). The data below stays visible.
- **DIAGTOOLS-032** (stage 1) — **With a selection the view stands still** while the program runs on (observed).
- **DIAGTOOLS-033** (stage 1) — **A pause selects by itself** the time from the last Continue to the pause; steps keep
  the start and move the end (observed; public documentation 5). The view then shows the selection; its scale differed:
  it stayed, fitted 30 seconds that were longer than the view, and after short steps showed a few milliseconds
  (observed; question 2). Rustide keeps the scale and widens it only if the selection does not fit (decision). At the
  first pause of two sessions nothing was selected, of a third everything (observed; question 2).
- **DIAGTOOLS-034** (stage 1) — **The tabs follow the selection**: Summary counts the events in it and all, such as "(1
  of 5)" (observed). Events is filtered to it in public documentation 5; in our observation it went on listing all of
  them (question 3).

### The graphs

- **DIAGTOOLS-040** (stage 1) — **Each graph has a heading** with a triangle that folds it away (observed), in this
  order: Events, Process Memory (MB), CPU (% of all processors), then the counters (observed). The scale's largest and
  smallest value stand at the left and the right of the graph, the largest at the top and 0 at the bottom (observed).
- **DIAGTOOLS-041** (stage 1) — **Process Memory** draws the private bytes of the process in megabytes as a filled area
  with a line on it (observed; DIAGTOOLS-112 says what they are). At the right of the heading is a legend: GC, Snapshot, Private Bytes, each with its mark
  (observed). If there is not enough room, the names go and the marks stay (observed).
- **DIAGTOOLS-042** (stage 1) — **Its scale grows with the data and never shrinks** in a session (observed). The
  observed numbers fit the largest value plus a tenth: a value of 240 MB gave 264 (inferred). Until the first value
  comes the scale is 0 to 100 and the heading has no unit (observed).
- **DIAGTOOLS-043** (stage 1) — **Each garbage collection is a small yellow mark** at the upper edge of the graph, at
  its time (observed), for every generation alike (observed: collections of generations 0, 1 and 2 that the program
  asked for looked the same). With the pointer on one only the value of the graph shows, no detail of the collection
  (observed once; question 4).
- **DIAGTOOLS-044** (stage 2) — **Each snapshot is a blue triangle** at the upper edge (observed).
- **DIAGTOOLS-045** (stage 1) — **CPU** draws the share of all processors together that the process uses, from 0 to 100,
  always with this scale (observed: one busy thread gave about 4, all threads busy about 100).
- **DIAGTOOLS-046** (stage 1) — **How often**: memory and processor have 4 to 5 values a second (measured: one each 0.22
  s). With enough zoom each value is a dot on the line (observed: at 100 px a second, not at 14).
- **DIAGTOOLS-047** (stage 1) — **With the pointer over a graph** (observed): a thin upright line, a dot on the graph's
  line, and beside it a box with two rows, "Time: 44.022s" and "Value: 196 MB". For a counter, whose values are farther
  apart, a row between them says that it is the nearest data.
- **DIAGTOOLS-048** (stage 1) — **A paused program** adds no data: the time line stands still, so a pause takes no room
  on it (observed).

### Events on the time line

- **DIAGTOOLS-050** (stage 1) — **The track Events** has a pause sign at its left and shows the stretches that the
  program ran as gray bars, from Continue or a step to the pause that ended them, with a gap of 1 px between them
  (observed). The bar of a stretch comes only when the pause comes; while the program runs the track is empty there
  (observed).
- **DIAGTOOLS-051** (stage 1) — **With the pointer over the track** each bar gets a colored upper edge that tells what
  ended it (observed; public documentation 5): Break All blue, a step yellow, a breakpoint red, an exception red. The
  edge of the bar under the pointer is thicker, and a box says what it was, file and line, the time at which it began,
  and how long it took: "Breakpoint", "Program.cs line 20", "Time: 490.89 seconds", "Duration: 6,001 milliseconds
  elapsed" (observed).
- **DIAGTOOLS-052** (stage 1) — **A click on a bar** selects its stretch, and the row of its event in the tab Events
  (observed). When that event was left out (DIAGTOOLS-135), the stretch is selected and no event is (decision, 2026-12-25).

### Summary

- **DIAGTOOLS-060** (stage 1; the last three headings stage 2) — **Summary** is the first tab and the one in view at
  first (observed). It has headings with links below them (observed): Events: Show Events (0 of 0); .NET Counters: View
  Performance Counters; Memory Usage: Take Snapshot, and Snapshots: 2 once there are some; CPU Usage: Record CPU
  Profile. A link opens the tab (inferred) or does what it says (inferred).
- **DIAGTOOLS-061** (stage 1) — The tab that is in view stays the same in the next session (observed).

### Events

- **DIAGTOOLS-070** (stage 1) — **A list with the columns** (a mark without heading), Event, Time, Duration, Thread
  (observed), the oldest at the top (observed). Time is the session time at which the program paused, "485.72s";
  Duration how long it ran before, "5,167ms"; Thread the number in brackets, "[24060]" (observed).
- **DIAGTOOLS-071** (stage 1) — **Pauses** are listed as a kind in bold and the place: "Break All: Program.cs line 33",
  "Step: Program.cs line 21", "Breakpoint: Program.cs line 20", "Stop at Exception: Program.cs line 18" (observed). The place
  of an exception that code without a source threw is the newest call that has one (decision, 2026-12-25; DEBUGRUN-126). A
  yellow arrow marks the pause that the program stands at (observed). A pause of which the debugger did not say why
  (DEBUGRUN-026) is a "Pause", `pause` in the states, and its edge (DIAGTOOLS-051) has the color of Break All (decision,
  2026-12-25).
- **DIAGTOOLS-072** (stage 1) — **A selected row** gets a second line with the link Go to Source Code (observed), which
  opens the file at the line (inferred).
- **DIAGTOOLS-073** (stage 1) — **Exceptions that the program handles, and output,** are no events in the observed
  edition: the list stayed empty while the program threw, caught and wrote (observed). Public documentation 1, 5 and 6
  list them for editions that record more. Rustide lists both, as kinds "Exception" and "Output" (decision, from the
  operator's wish for stage 1); they have a time but no duration, exceptions have a thread, and neither has a bar in the
  track (DIAGTOOLS-143, DIAGTOOLS-144).
- **DIAGTOOLS-074** (stage 1) — **Filter** is a menu with a box for each kind that has events, and how many (public
  documentation 6). Without such kinds it holds one dimmed row that says so (observed, also with pauses in the list).
  Pauses cannot be filtered out (inferred).
- **DIAGTOOLS-075** (stage 1) — **A search box**, hint "Filter Events", at the right of it (observed), searches all
  columns, also while the program runs; Esc or its cross empties it (public documentation 6).
- **DIAGTOOLS-076** (stage 1) — **Many events**: a program can throw or write thousands of times a second. The list
  keeps a limited number of the newest ones and says how many it left out; it never slows down the window (decision;
  AGENTS.md rules 24 and 46).

### Memory Usage

- **DIAGTOOLS-080** (stage 2) — **Toolbar** (observed): Take Snapshot, View Heap, Delete; the last two are dimmed
  without a selected snapshot. Without any, a text in the middle says so, with a link that takes one (observed). For an
  agent View Heap needs Read Program Output and Delete needs Delete Files, as in the Memory Profiler (MEMPROF-147; decision).
- **DIAGTOOLS-081** (stage 2) — **Take Snapshot** works while the program runs and while it is paused (observed). It
  puts a mark on the time line, and causes a garbage collection first (inferred: the heap was small right after it). At
  a pause it is dimmed until stage 4 of the Memory Profiler (MEMPROF-037).
  - **Until this stage is built** (decision, 2026-12-25) `diagnostic-tools.take-snapshot` does what
    `memory-profiler.take-snapshot` does for the program that is debugged, and shows its document (MEMPROF-004). So it is
    implemented, for a person and for an agent. Without a session and at a pause it fails, changes nothing and says why.
    Its link in Summary is dimmed then, and the state of the window says so (decision).
    The list and the reports of DIAGTOOLS-082 and DIAGTOOLS-083 stay marked as not implemented.
- **DIAGTOOLS-082** (stage 2) — **The list** (observed) has ID, Time ("251.46s"), Objects (Diff) ("4,001 (-240)"), Heap
  Size (Diff) ("367.89 KB (-78,133.13 KB)"), Label. The part in parentheses is the difference to the snapshot before,
  "n/a" for the first, with a green arrow down or a red one up (observed for green; public documentation 2 for red). In
  the selected row the numbers are links. The snapshot taken at the present pause has a mark before its ID (observed).
- **DIAGTOOLS-083** (stage 2) — **A number opens a report as a document** (observed), "Snapshot #1", with the heading
  Managed Memory, a list to compare with another snapshot, the tabs Types and Insights, a filter, the boxes Show Just My
  Code (on), Collapse small object types and Show dead objects (off), and a list of generations. Its table has Object
  Type, Count, Size (Bytes) and Inclusive Size (Bytes), sorted by Count, with a row Total. Below, for a selected type,
  are the paths to the root and the types it refers to (public documentation 2). A link of a difference opens the same
  with the differences (public documentation 2).

### CPU Usage

- **DIAGTOOLS-090** (stage 2) — **Recording is off at first**, and the tab says so with a link that switches it on
  (observed). A round button at the left does the same and is red while it records (observed). It stays on in the next
  session (observed).
- **DIAGTOOLS-091** (stage 2) — **Results show only while the program is paused**; while it runs, a text says that a
  pause is needed (observed; public documentation 3). At a pause a sign turns until the data is ready, with a link
  Cancel (observed). The part of the graph that was recorded has another color (observed).
- **DIAGTOOLS-092** (stage 2) — **The result** for the selection (observed): Top Functions, Hot Path, and a circle with
  the shares of the largest kinds. Open details... opens a document with the views Caller/Callee, Call Tree, Flame
  Graph, Functions and Modules, with Total CPU and Self CPU (public documentation 3). The rows for an assistant are left
  out.

### Counters

- **DIAGTOOLS-095** (stage 2) — **The tab Counters** lists the counters of the runtime by provider with Name and Latest
  Value, a box before each name and a search box (observed). A checked one has a graph of its own below CPU, as a line
  without fill, 38 px high (observed). GC Heap Size, ThreadPool Thread Count and Working Set are checked at first, but
  their graphs come only when the tab was opened once; until then a line of text above the graphs says how to add some
  (observed).

### After the session and the next one

- **DIAGTOOLS-100** (stage 1) — **After the end** the data of the last session is kept and can be looked at: Show
  Diagnostic Tools shows it, with the whole session in the view (observed). Zooming, selecting and the tabs work on it
  (inferred).
- **DIAGTOOLS-101** (stage 1) — **Without a session** the window has a place of its own in the usual arrangement: it
  slid in from the right edge, 304 px wide (observed). Before the first session it is empty and says so (decision).
- **DIAGTOOLS-102** (stage 1) — **The next start drops the data** and begins at 0; scale, selection and graphs of
  counters go back to what they are at first (observed). The data is not written to a file in stage 1 (decision).

### Speed and limits

- **DIAGTOOLS-110** (stage 1) — **Nothing here waits.** Collecting runs beside the window and beside the debugger, and
  neither the program's start, a pause nor typing waits for it (AGENTS.md rule 24). Drawing costs the same after eight
  hours as after a minute: per column of pixels at most the lowest and the highest value are drawn (decision).
- **DIAGTOOLS-111** (stage 1) — **Long sessions**: the memory that the data takes has a limit. The product stops the
  collection when it uses more than a share of the disk or an amount of memory, after a shortest time (observed
  defaults: 20%, 8192 MB, 5 minutes). Rustide thins out the oldest values instead (decision).
- **DIAGTOOLS-112** (stage 1) — **Private bytes** are the memory that belongs to the program alone. Each system counts it in
  its own way (decision):
  - Windows: what the system has promised to the process and shares with no other one, in memory or in the page file,
    also when the program has not touched it yet;
  - Linux: the memory without a file behind it that the process really uses, in memory (`RssAnon`) or swapped out
    (`VmSwap`). Memory that is only reserved is not in it, so the number is smaller than on Windows for the same program;
  - macOS: the physical footprint of the process, which Activity Monitor shows as its memory, compressed memory included.
- **DIAGTOOLS-113** (stage 1) — **Where the numbers come from** (decision). Memory and processor time are asked of the
  operating system. Garbage collections are told by the program's own .NET runtime over its documented diagnostics
  connection; those before the connection stood, in the first moments of the program, have no mark. A value of the
  processor is an average over the time since the value before; what the program works while it is paused, for example
  when the debugger works out an expression, is not in it. When the program pauses, one more value is taken, so that the
  graphs reach up to the pause, unless the value before is less than a tenth of a second old: over so little time the
  system counts processor time too coarsely.
- **DIAGTOOLS-114** (stage 1) — **The runtime is not waited for without end, nor trusted** (decision). It has 30 seconds of
  session time to begin telling about garbage collections; a pause does not count, because a paused program cannot
  answer. After that, or when it sends something that makes no sense, garbage collections are no longer collected in this
  session (DIAGTOOLS-008), while memory and processor go on. The end of the program is no failure: a runtime that ends
  its report counts as failed only when its program still runs after 60 more seconds of session time. What is said here
  of garbage collections holds for exceptions, too (DIAGTOOLS-144).

### Automation

- **DIAGTOOLS-120** (stage 1) — **Commands** for everything the toolbar, the context menu and the tabs do, also headless
  and through MCP (AGENTS.md rules 22, 61 and 62). Selecting takes a start and an end in milliseconds of session time
  (decision).
- **DIAGTOOLS-121** (stage 1) — **State** (decision): whether data is collected or why not, the session time, the view
  and whether it follows, the selection, the newest value of each graph, the number of garbage collections; the values
  and the events of a stretch in parts ([../shell/reading-long-state.md](../shell/reading-long-state.md)).
- **DIAGTOOLS-122** (stage 1) — **What an agent may read**: the text of output and exceptions is what the program
  writes, and follows DEBUGRUN-082 (decision).

### Decided while building stage 1

All of these are decisions. DIAGTOOLS-149 is kept for this window and not used yet.

- **DIAGTOOLS-130** (stage 1) — **A gap**: where no value came for more than 3 seconds of session time, the graph has a gap
  and no line across it, and the pointer reads no value there.
- **DIAGTOOLS-131** (stage 1) — **Limits of the scale**: the view is at least 10 milliseconds and at most 7 days long.
  Where Zoom In or Zoom Out would pass that, it is dimmed. Labels stand at least 100 px apart, at 1, 2 or 5 times a
  power of ten up to 100 seconds, then at 5, 10 and 30 minutes and at 1, 2, 5, 10, 24 and 48 hours and a week; nine
  marks, the middle one longer, divide each distance into ten parts.
- **DIAGTOOLS-132** (stage 1) — **A collection under the pointer**: with the pointer in the row of the yellow marks, near
  one, the box says "Garbage collection", its generation and its time instead of the value of the graph.
- **DIAGTOOLS-133** (stage 1) — **Continue drops the selection that a pause made**, and the view follows again. A step
  keeps it until the next pause moves its end. What the user selected stays.
- **DIAGTOOLS-134** (stage 1) — **Which events a selection has**: those after its start, up to and with its end. So the
  pause that ended a stretch belongs to it, and the pause before it does not. What happened at 0 belongs to a selection
  that begins there.
- **DIAGTOOLS-135** (stage 1) — **Limits of the data**: 65,536 values of each graph, 20,000 marks of collections, 10,000
  bars and 10,000 events, each with up to 1,000 characters of its text. Beyond that, neighbors among the oldest three
  quarters of the values and marks are joined, so that about half of these stay, evenly over their time: a value keeps
  the lowest and the highest of them, and a mark the earliest time and the highest generation. The oldest bars and events
  are left out, and a line above the list says how many events. A text that was cut has one more sign after its 1,000
  characters, "…", which says so (decision, 2026-12-25). An event is one line: a line break, of which a carriage return
  with a line feed is one, and every other control character in a text of the program is shown as a space (decision,
  2026-12-25).
- **DIAGTOOLS-136** (stage 1) — **The chosen tools are kept** in the settings `debug.diagnostic-tools-cpu-usage` and
  `debug.diagnostic-tools-memory-usage`, both on at first, and the arrangement of the columns of Events in
  `debug.diagnostic-events-columns`. Without memory there are no marks of collections either.
- **DIAGTOOLS-137** (stage 1) — **A click without a drag** selects nothing and changes nothing, except on a bar of the
  track Events (DIAGTOOLS-052).
- **DIAGTOOLS-138** (stage 1) — **After the end**, Reset View shows the whole session, as the end itself does.
- **DIAGTOOLS-139** (stage 1) — **An agent that may not read what the program writes** gets every event without the text of
  exceptions and output. While something is searched for it gets no events and no number of them, because what is found
  tells what the text is. What is searched for is not told to it either, because a person types what the program wrote:
  in the state of the window `search` is null then, and `withheld` names the permission (decision, 2026-12-25).
- **DIAGTOOLS-140** (stage 1) — **When time runs**: it begins when the program begins to run, so while the debugger starts
  it is 0. It stands still from the moment the debugger tells of a pause, before the calls of the paused thread are
  known, and goes on when the program does. The place of a pause is added to its event when the debugger has told it,
  also when no thread of the pause was known at first and one becomes known during it (DEBUGRUN-056). A
  pause that is none for the user, because a condition did not hold or the breakpoint only writes a message
  (BREAKPOINT-032, BREAKPOINT-034), is no event, and the time goes on over it.
- **DIAGTOOLS-141** (stage 1) — **Which process**: the one that the debugger names as the program. If it has named none
  after 10 seconds of session time, or by the end of the session, the graphs say that the numbers cannot be collected
  because the debugger did not tell which process the program is (DIAGTOOLS-008). If it names one later, collecting
  begins then.
- **DIAGTOOLS-142** (stage 1) — **When the runtime does not tell**, memory and processor go on, so their graphs stay as they
  are. That garbage collections or exceptions are missing, and why, is said in a bar with information that can be closed
  (as DIAGTOOLS-016), in the state as `runtimeProblem`, and in the output of the tools.
- **DIAGTOOLS-143** (stage 1) — **Output as events**: each line that the program writes to its standard output or its error
  output is an event "Output" with the time at which it reached Rustide and without a thread, since the program does not
  say which one wrote it. Empty lines, and what the debugger itself says, are none.
- **DIAGTOOLS-144** (stage 1) — **Exceptions as events**: every exception that the program throws, handled or not, is an
  event "Exception" with its type, its message and its thread, told by the runtime as in DIAGTOOLS-113, but over a
  connection of its own, so that a program that throws without end does not keep garbage collections from being told.
  Those before the connection stood are missing. If the program pauses at one, the pause is an event of its own beside
  it. An exception that is thrown again is an event again.
- **DIAGTOOLS-145** (stage 1) — **What is told late**: the runtime tells of collections and exceptions a moment after they
  happened. They get the time at which they happened. In the list, whose rows stand in the order of their times, one that
  comes after a later event gets the time of that event.
  - Measured values keep their own time, too: when the window was busy and takes several of them only later, each is drawn
    where it was measured, so that neither an upright line nor a gap (DIAGTOOLS-130) appears that never was (decision,
    2026-12-25).
  - **After the end** the runtime is listened to for one more second at most, or until the next session begins, because the
    debugger can tell of the end before the runtime has told of the last exceptions and collections. These are added with
    their times, none of them later than the end. Nothing else changes any more: the session counts as ended at once, its
    time stands still, no value of memory or processor is added, and that the runtime tells no more is no problem
    (decision, 2026-12-25).
- **DIAGTOOLS-146** (stage 1) — **Switching the option** during a session changes nothing in it: one that collects goes on to
  its end, and one that does not never begins. While the option is off, the data of an earlier session is not shown, and
  the next session drops it. Agents may change the option, because it harms nothing; the question of DIAGTOOLS-006 may be
  answered by them for the same reason.
- **DIAGTOOLS-147** (stage 1) — **Agents and stage 2**: Take Snapshot and Record CPU Profile need the permission Run Programs
  from the start, because a snapshot stops the program for a while and recording slows it down. That is the rule of
  MEMPROF-142. What the snapshot holds, in the document that opens and everywhere else, an agent reads only with Read
  Program Output (MEMPROF-143). Record CPU Profile is not implemented and says so once the permission is on (decision,
  2026-12-25).
- **DIAGTOOLS-148** (stage 1) — **Events of places outside** (decision, 2026-12-25; DEBUGRUN-117). An agent gets an event whose place lies in a file outside the folders that it may use without the
  file, the line, the name of the code and anything that says that there is a source, as if the debugger had told no place. What is searched for is not looked for in them, neither in the list nor in its
  number. The same holds for the box beside the pointer in the state of the window, and `diagnostic-tools.go-to-source` refuses such an event in the words for one without a place. Where the path led when
  the program paused is kept with the event, links followed; until that is known, and when it could not be found out, the place counts as outside. A person sees everything.
  An agent that was given no folder has none that it may use while no solution is open, so every place is outside for it (decision, 2026-12-25).

## Measurements

Sizes are screen pixels at 100%, measured on captures of a maximized window of 1920 × 1040 px. Colors are the exact
pixels of the Dark theme; they belong into [../theme/dark.md](../theme/dark.md) when the window is built. Colors not
listed are those of every tool window (THEMEDARK-001 to THEMEDARK-019).

| Item | Value | How measured |
|---|---|---|
| Window in a session | 462 px wide with its borders, 888 px high | pixel columns |
| Toolbar buttons | 28 px from one to the next, separators 1 px #3D3D3D | pixel row |
| Ruler | 24 px high with its lines above and below, #555555 | pixel column |
| Marks of the ruler | each second 5 px high, each 5 seconds 9 px, each 10 seconds the full height, #474747 and near | pixel columns |
| Label of the ruler | 2 px at the right of its line, near the top | capture |
| Handles of the selection | 5 px wide, the height of the ruler, #F1F1F1 | pixel row |
| Graphs from the left | 37 px of room at the left and at the right for the numbers | pixel row |
| Track Events | 23 px high with its border; bars 14 px high, #717171 | pixel column |
| Colored edge of a bar | 3 px, 5 px under the pointer; Break All #117AD1, step #FCB714, breakpoint and exception #BF3F00 | pixel columns |
| Graphs of memory and processor | 70 px high with their border | pixel column |
| Graphs of counters | 40 px high with their border | pixel column |
| Heading of a graph | bold, 25 px from the graph above to the graph below | pixel column |
| Border of a graph | 1 px #555555 | pixel row |
| Grid lines | 1 px #333337; over a filled area #5E8295 | pixel rows |
| Background of a graph | #1F1F1F | pixel row |
| Filled area, line on it | #577B8C, 1 px #70A4BD | pixel column |
| Part of the processor graph that was recorded | area #99B914, line #AECD00 | pixel column |
| Mark of a garbage collection | 6 px wide at the top, narrower below, 10 px high, #FCCB58 | pixel rows |
| Mark of a snapshot | 10 px wide, 9 px high, a triangle pointing down, #3C9EEF | pixel rows |
| Dot of the legend for memory | 12 px, the line's color | capture |
| Cover outside the selection | #C7C7C7 at one half; over the background #737373, over the area #8FA1AA | calculated from two pairs |
| Line under the pointer | 1 px #707070, dot 7 px #70A4BD | capture |
| Box with a value | fill #424242, border 1 px #3D3D3D; 88 × 42 px for two rows | pixel rows |
| Splitter between graphs and tabs | 4 px, #424242 with a line #555555 above | pixel column |
| Tabs | 20 px high; the selected one has a border #999999, and a line of this color below all | pixel column |
| Summary | headings 23 px high, links 29 px, lines between them #3D3D3D | pixel column |
| Rows of Events | 19 px; a selected one 39 px with its second line, fill #383838 | pixel column |
| Rows of the counters | 22 px, with a black line between them | pixel column |
| Rows of the snapshots | 24 px | capture |
| Bar with information | 28 px high for one line, fill #433519, lines above and below #3D3D3D | pixel column |

## Edge cases

- **A session shorter than the first value**: the graphs stay empty with the scale 0 to 100 (observed for a pause after
  6 seconds in a session that had no values yet).
- **The program ends by itself**: the same as Stop (observed: the arrangement goes, the data stays).
- **The program is restarted**: a new session from 0 (DIAGTOOLS-102).
- **Several programs in one session**: one program at a time, chosen as in the box Process of the toolbar (decision; not
  seen).
- **The computer sleeps**: a gap without data, not a line across it (decision).

## Out of scope

- The Performance Profiler, which works without the debugger, and files of recorded sessions.
- Native code, custom allocators and tools for graphics processors.
- Going back to an earlier state of the program from an event.
- Suggestions by an assistant.

## Open questions

The answers marked **Observed 2026-12-25** were seen in Visual Studio 2022 on Windows, in a window of 1920 × 1040 px
(maximized) at 100% display scale, dark theme. The captures named are kept in `plan/inspiration/observer-2026-12-25/`;
the magenta parts of them were painted over before they were saved.

1. Does a wider window show more time at the first scale, or the same time stretched? Not looked at in a session. After
   a session the narrow window fitted all 37 seconds into 210 px (2026-12-25-00-38-49.png). Default: more time.
2. Which scale and which selection does a pause choose? **Observed 2026-12-25**, not explained by one rule: first pause
   of a session by Break All, nothing selected, scale kept (2026-12-25-00-22-42.png); second one, 5.167 s selected,
   scale kept; two steps after it, 5.168 s selected, view of about 13 ms (2026-12-25-00-23-11.png); a session that
   paused first at an exception, all 30.196 s selected and fitted (2026-12-25-00-43-32.png). Default: DIAGTOOLS-033.
3. Does Events show only the events of the selection? **Observed 2026-12-25:** all five stayed in the list when one was
   selected by its bar (2026-12-25-00-24-28.png), while Summary counted "1 of 5" in another session
   (2026-12-25-00-48-41.png). Public documentation 5 says that it is filtered. Default: filtered, as Summary counts.
4. Is there more to see at the mark of a garbage collection, such as its generation or reason? Seen once, with the
   pointer near a mark: only time and value (2026-12-25-00-15-25.png). Default for Rustide: a box with the generation
   (decision).
5. When does the window not appear, though a program is started? **Observed 2026-12-25:**
   - after Start Without Debugging (2026-12-25-00-39-11.png);
   - when it was closed in an earlier session: it stayed closed in the next one, without a word
     (2026-12-25-00-39-57.png); Ctrl+Alt+F2 brought it back, also for later sessions (2026-12-25-00-40-11.png);
   - with the option off, the window came with a line that says so, and the command asked whether to switch it on
     (2026-12-25-00-41-13.png, 2026-12-25-00-41-39.png).

   Not observed, from public sources: a kind of project that is not supported, an old debugging engine chosen in the
   options (public documentation 5), a missing part of the installation (answers of users on Microsoft's question
   pages).
6. What does the window show in its default place, in an arrangement that nobody has changed? Not seen, since the
   arrangement was the operator's and was not reset.
7. Which captures show what? 2026-12-25-00-15-25.png the window while following, with the box of a value; 00-16-35 the
   counters; 00-17-32 Select Tools; 00-19-05 two snapshots; 00-19-24 and 00-19-33 zoomed in and out; 00-20-13 a
   selection; 00-20-24 the context menu; 00-22-57 and 00-24-15 the boxes of Break All and of a breakpoint; 00-24-30 the
   filter without kinds; 00-37-47 a recorded profile; 00-44-37 the report of a snapshot; 00-44-52, 00-45-00 and 00-45-04
   the settings; 00-47-49 the dots of single values; 00-48-41 the box of a step (all of 2026-12-25).
