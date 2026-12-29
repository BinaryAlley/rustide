# Running and stepping

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling
Observer: agent session, 2026-12-19, with a small console program of our own for .NET 8
Sources: https://learn.microsoft.com/en-us/visualstudio/debugger/navigating-through-code-with-the-debugger (page dated
2026-10-13: the stepping commands, running to a line, breaking into the program)

## Summary

The debugger starts the program, stops it where the user wants, and moves through it line by line. This spec covers
starting, breaking, stepping and stopping, the marks in the editor, the Call Stack window, and what happens when the
program throws an exception. Breakpoints are in [breakpoints.md](breakpoints.md), the values of variables in
[variables.md](variables.md). What Start starts, and the toolbar at rest, is in
[../build/start-toolbar.md](../build/start-toolbar.md).

Requirements are marked **observed**, **public documentation**, **inferred** or **decision** (Rustide's own choice).

## Stages

The stages are shared by the three specs of this folder.

| Stage | Name | What the user can do after it |
|---|---|---|
| 1 | The basics | start, stop at breakpoints, step, see the call stack, the local variables and unhandled exceptions |
| 2 | More control | conditions and messages at breakpoints, watches, editing values, exception settings, running to a line |
| 3 | Comfort | restart, attaching, threads, values in the editor, hot reload |

## Words

- **Running**: the program runs. **Paused**: it stands still, and its state can be looked at.
- **Next statement**: the statement that runs next when the program goes on.
- **Frame**: one call on the call stack. The **current frame** is the one whose variables are shown.

## Requirements

### States

- **DEBUGRUN-001** (stage 1) — The session is stopped, starting, running or paused (DEBUGRUN-076 says when it is
  which), and every command below says in which of them it is enabled. Commands that are not enabled are dimmed
  (observed; `starting` is a decision, no capture shows it).
- **DEBUGRUN-002** (stage 1) — **Marks of a session** (observed while paused): the window title reads
  "Shop (Debugging)"; the status bar has its own color (THEMEDARK-308); Start becomes Continue; the controls of
  DEBUGRUN-010 come onto the toolbar. The title while the program runs is "Shop (Running)" (inferred). In Rustide the
  title goes on with the product's name, as without a session: "Shop (Debugging) - Rustide". The words and the color
  are there from the moment the session begins (DEBUGRUN-076) until it has ended: "(Running)" while the session is
  `starting` or `running`, "(Debugging)" while it is `paused` (decision for `starting`; inferred that the color holds
  while the program runs, open question 1). An agent reads the same from `debug.session`.
- **DEBUGRUN-003** (stage 1) — **Arrangement of the windows.** A session has an arrangement of tool windows of its own.
  It comes when a session starts and goes when it ends, and what the user changes in it is kept for the next session
  (observed: both arrangements; the keeping is inferred). Documents stay as they are (observed). By default the bottom
  holds Autos, Locals and Watch 1, and Call Stack, Breakpoints, Exception Settings and Output, and the right side
  Diagnostic Tools (DIAGTOOLS-001) (inferred: the observed arrangement was the operator's).
  - The first session begins with the arrangement that the user has at that moment, and with those of the windows named
    above that exist open in it: one that was closed opens at its place, behind the tab in view there. Every later
    session begins with what the last one left (decision, 2026-12-24).
  - The arrangement comes when the session begins and goes when it has ended (DEBUGRUN-076), not at a pause. A start
    that is given up or fails before there is a session changes nothing (DEBUGRUN-085) (decision, 2026-12-24).
  - What an arrangement is, what happens to the focus, how it is reset and that both are kept from one run to the next
    is in DOCK-064 of [../shell/docking.md](../shell/docking.md) (decision, 2026-12-24).
- **DEBUGRUN-004** (stage 1) — When the program pauses, Rustide comes to the front, if the option says so
  (OPTDEBUG-001; observed as on).
  - **How** (decision, 2026-12-24): the setting is `debug.bring-to-front-on-pause`, on by default, and a change counts
    from the next pause on. Each pause brings Rustide forward once, whoever let the program run, so also after a
    command of an agent. The main window comes, or the dialog that waits for an answer, with the keyboard focus in it
    where it was. While a window of Rustide is active, or a file picker of the operating system that Rustide opened,
    nothing changes: the user is working there. An operating system that lets no program come forward by itself shows
    only that Rustide asks for attention.
- **DEBUGRUN-005** (stage 1) — **A console program** runs in a console window of its own. After the session ends it
  stays open until the user closes it, unless the option closes it (OPTDEBUG-033; observed with the option off).
  DEBUGRUN-140 to DEBUGRUN-149 say how; on Windows only so far.
- **DEBUGRUN-006** (stage 1) — **A debugged console program without a window**, which is every one on Linux and macOS, and
  one on Windows when something of the window fails (DEBUGRUN-145): what
  the program writes to its standard output and standard error goes to the Output window's source "Debug"
  (DEBUGRUN-025), in the order it comes, and the program gets no input: reading from its standard input waits until the
  session ends, which Stop Debugging does at any time (decision, 2026-12-25; tried with the pinned debugger: it gives the
  program an input of its own, keeps that open, and has no option to end it). No console window opens. Start Without
  Debugging keeps its console window (STARTBAR-023). (decision: the debugger
  starts the program itself and hands on what it writes, and has no way to start it in a window of ours.) Text without
  a line end, such as a question to the user, shows as it is when nothing has followed it for 100 ms, or when 65,536
  characters of it are held, whichever comes first; what follows goes on in the same line. What is held is looked
  through once, not again with every piece that comes (decision, 2026-12-24).

### Toolbar and menu

- **DEBUGRUN-010** (stage 1, or as in the table) — **Toolbar during a session**, right of the start controls (observed):

  | Control | Icon | Shortcut | Enabled | Stage |
  |---|---|---|---|---|
  | Break All | two upright bars | Ctrl+Alt+Break | running | 1 |
  | Stop Debugging | red square | Shift+F5 | starting, running, paused | 1 |
  | Restart | round arrow, blue | Ctrl+Shift+F5 | running, paused | 3 |
  | — | separator | | | |
  | Show Next Statement | thin arrow to the right, white | Alt+Num * | paused | 1 |
  | Step Into | blue arrow down to a blue dot | F11 | paused | 1 |
  | Step Over | blue arrow over a blue dot | F10 | paused | 1 |
  | Step Out | blue arrow up from a blue dot | Shift+F11 | paused | 1 |
  | — | separator | | | |
  | Show Threads in Source | two threads | | paused | 3 |

  The controls are on the toolbar from the moment a session begins until it has ended, also while it is starting,
  when only Stop Debugging is enabled (decision, DEBUGRUN-075). Break All, Stop Debugging and the three steps run the
  commands of DEBUGRUN-075; Restart is `debug.restart`, Show Next Statement `debug.show-next-statement` and Show
  Threads in Source `debug.show-threads-in-source` (decision). The tooltip of each control is its label with the
  shortcut in parentheses, such as "Step Into (F11)", and the label alone where there is no shortcut (operator's
  capture, 2026-12-24). The dots of the steps and the thin arrow are from the same captures.

- **DEBUGRUN-011** (stage 3) — **A second row** holds Process, Thread and Stack Frame, each a label and a list that
  shows and changes the current one, and buttons that flag threads (observed). An entry reads "[16116] Shop.App.exe" or
  "[32004] Main Thread" (observed). DEBUGRUN-168 says how they work.
- **DEBUGRUN-012** (stage 1) — **The Continue button's list** has (observed): Continue; then the launch profiles,
  dimmed; then the project's debug properties and Configure Startup Projects.... The configuration and platform boxes
  are dimmed during a session (observed), and so are the startup item and Start Without Debugging (STARTBAR-006).
  The row of the debug properties is the one of the Debug menu (DEBUGRUN-013) and is in the list only during a
  session (decision: the list at rest was captured without it, STARTBAR-021). Until Rustide knows launch profiles the
  list has none (decision).
- **DEBUGRUN-013** (stage 1, commands of later stages in the not-implemented red) — **The Debug menu** (observed; the
  ids are a decision). "—" before a row marks a separator before it. A session is there from the moment it begins
  until it has ended (DEBUGRUN-076):

  | Row | Command | Shortcut | When |
  |---|---|---|---|
  | Windows ▸ (DEBUGRUN-014) | | | |
  | — New Profile ▸ | | | |
  | Start Debugging; Continue while a program of the session is paused (DEBUGRUN-165) | `debug.start` | F5 | |
  | Start Without Debugging | `debug.start-without-debugging` | Ctrl+F5 | not during a session |
  | Break All | `debug.break-all` | Ctrl+Alt+Break | during a session |
  | Stop Debugging | `debug.stop-debugging` | Shift+F5 | during a session, and while its debugger is being started (DEBUGRUN-085) |
  | Detach All (DEBUGRUN-166) | `debug.detach-all` | | during a session |
  | Terminate All (DEBUGRUN-166) | `debug.terminate-all` | | during a session |
  | Restart | `debug.restart` | Ctrl+Shift+F5 | during a session |
  | Apply Code Changes (the Hot Reload command) | `debug.hot-reload` | Alt+F10 | |
  | Performance Profiler... | `debug.performance-profiler` | Alt+F2 | |
  | Relaunch Performance Profiler | `debug.relaunch-performance-profiler` | Shift+Alt+F2 | |
  | Attach to Process... | `debug.attach-to-process` | Ctrl+Alt+P | |
  | Reattach to Process | `debug.reattach-to-process` | Shift+Alt+P | not during a session |
  | Debug Dump File | `debug.debug-dump-file` | | |
  | Other Debug Targets ▸, with the row Debug Installed App Package... | `debug.debug-installed-app-package` | | |
  | — Step Into | `debug.step-into` | F11 | |
  | Step Over | `debug.step-over` | F10 | |
  | Step Out | `debug.step-out` | Shift+F11 | during a session |
  | — Quick Watch... (VARIABLES-040) | `debug.quick-watch` | Ctrl+D, Q | during a session |
  | — Toggle Breakpoint | `debug.toggle-breakpoint` | F9 | |
  | New Breakpoint ▸, with the rows Breakpoint Group..., Function Breakpoint... and Data Breakpoint... | `debug.new-breakpoint-group`, `debug.new-function-breakpoint`, `debug.new-data-breakpoint` | Ctrl+K, B for the second | the last one, once it does something, is dimmed without a session |
  | Delete All Breakpoints | `debug.delete-all-breakpoints` | Ctrl+Shift+F9 | dimmed without any |
  | Disable All Breakpoints | `debug.disable-all-breakpoints` | | shown with any |
  | — Clear All Data Tips, Export Data Tips..., Import Data Tips... | `debug.clear-all-data-tips`, `debug.export-data-tips`, `debug.import-data-tips` | | |
  | — Save Dump As... | `debug.save-dump-as` | | during a session |
  | — Options... | `debug.options` | | |
  | the startup project's name and "Debug Properties" | `debug.debug-properties` | | |

  The row of `debug.start` reads "Start Debugging" without a session and "Continue" while the session is paused (operator's
  captures, 2026-12-24). While the program starts or runs, the row is dimmed and reads "Start Debugging" (decision; not
  captured). Only this row has the longer name: the command is called Start everywhere else, as on the toolbar and in its
  list (STARTBAR-001, STARTBAR-021).
  The last row reads "Debug Properties" alone while there is no startup project (decision). Ctrl+D begins the shortcuts of
  the debugger, here and in DEBUGRUN-014, wherever the focus is. By itself it does nothing: it waits for the second key and
  changes no text (decision of the operator, open question 13).

  **Compared with the operator's captures of 2026-12-24**, without a session and while paused:
  - New Profile ▸ and the rows of the submenus Other Debug Targets ▸ and New Breakpoint ▸ come from them. What New Profile ▸
    holds was not captured (open question 14). Rows for products of one vendor are left out (decision).
  - **Icons** (observed; the drawings are ours): New Profile ▸ and Options... a gear; Detach All a red cross; the two rows of
    the profiler a chart with a green triangle; Attach to Process... and Reattach to Process two gears; Debug Dump File two
    sheets; Quick Watch... glasses; Delete All Breakpoints two dots with a red cross; Disable All Breakpoints two rings; the
    others that have one on the toolbar that one. The other rows, and those that open the other submenus, have none. The
    icon of New Profile ▸ is that of a row that opens a submenu (MENUBAR-056).
  - Step Over is enabled there without a session (DEBUGRUN-021), and the row of the debug properties is in neither; it
    stays (open question 15).

- **DEBUGRUN-014** (stage 1, as above) — **Windows ▸** during a session holds (observed): Breakpoints (Ctrl+D, B),
  Exception Settings (Ctrl+Alt+E), Output, Show Diagnostic Tools (Ctrl+Alt+F2); Tasks (Ctrl+Shift+D, K), Parallel Stacks
  (Ctrl+D, S), Parallel Watch ▸; Watch ▸, Autos (Ctrl+D, A), Locals (Ctrl+D, L), Immediate (Ctrl+D, I); Call Stack
  (Ctrl+D, C), Threads (Ctrl+D, T), Modules (Ctrl+D, M), Processes (Ctrl+D, P); Memory ▸, Disassembly (Ctrl+Alt+D),
  Registers (Ctrl+D, R). Rows for single frameworks and for graphics processors are left out (decision). The rows run
  the commands that show these windows, which are named after them, such as `view.breakpoints`, `view.call-stack` and
  `view.locals`; Output runs `view.output`, and Show Diagnostic Tools `view.diagnostic-tools` (decision). Diagnostic
  Analysis (Ctrl+Shift+Alt+D), `view.diagnostic-analysis`, follows Processes (operator's capture, 2026-12-24).
  - **Without a session** the submenu holds only Breakpoints, Exception Settings, Output and Show Diagnostic Tools, and after
    a separator Immediate (operator's capture, 2026-12-24).
  - **Icons** (operator's captures, 2026-12-24; the drawings are ours): every row has one but Parallel Watch ▸, Watch ▸ and
    Memory ▸.

### Starting and stopping

- **DEBUGRUN-020** (stage 1) — **Start Debugging** builds what is out of date, as STARTBAR-020 says, and starts the
  program under the debugger. If the build fails, the program is not started (inferred).
- **DEBUGRUN-150** (stage 1) — **The program's file is not there** (decision, 2026-12-26). When the build has succeeded and
  the file that the debugger would start does not exist, neither the debugger nor a console window (DEBUGRUN-140) is
  started. The start is `notStarted`, and the user is told where DEBUGRUN-026 says, in our own words and with the whole path
  of the file, so that it can be seen where Rustide looked.
  - The file is the `command` of the start target (STARTBAR-015), or, when that is the .NET host, the library file that the
    host is to run. Only a whole path is looked for, on Windows only one with an extension, since the system tries one of
    its own otherwise. Whether any other command is there shows only when it is started, and then the reason is the
    debugger's.
  - The file is looked for in the background (AGENTS.md rule 24). When the system cannot say whether it is there, the
    debugger is started as always.
  - **Start Without Debugging** (STARTBAR-022) looks for the file in the same way before it starts anything, and says the
    same sentence in the status bar. It writes nothing to the Output source "Debug", which belongs to sessions.
  - An agent reads the same reason in `debug.starts`. The path is told as that of the project is there.
- **DEBUGRUN-151** (stage 1) — **What the debugger is never given to evaluate** (decision, 2026-12-28; measured with the
  pinned debugger on Windows). Some texts end the debugger, and the user's program with it, before anything of them has
  run. Every text that the debugger would evaluate, whoever typed it and wherever it was kept, is therefore looked at
  where it leaves for the debugger. That holds for the Immediate window, conditions and messages of breakpoints, agents,
  and whatever has something evaluated later, such as watches and new values of variables. It is not sent, and the user
  is told why in our own words, without the text, when it has one of these:
  - a character beyond U+FFFF, such as an emoji, outside of texts, character literals and comments, where it is harmless;
  - an escape for half of such a character, `"\ud83d"`, without the other half beside it;
  - more than 100 brackets (round, square or curly) open at once, or more than 500 names, numbers, texts and signs in
    all. The debugger ended from about 550 levels of the worst kind and 1,100 round brackets on, and refused by itself, in
    most forms, what has more than 300 to 500 parts. Signs in a documentation comment count too, since it reads what is in them;
  - more than 65,536 characters, the most that the Immediate window takes. It ended at a name of 1,000,000 letters;
  - a text with `$` in front, or a line that begins with `#`. The debugger evaluates no text with `$`, but looks for
    expressions in it, and nobody needs a directive in an expression;
  - a line break inside of a text or a character literal that is not verbatim: what follows it is no text any more;
  - the character NUL, at which the debugger stops reading: it would answer for a part as if that were all.

  Everything else goes to the debugger as it was typed, also what it will refuse. What a value holds cannot be seen
  beforehand: a method that returns half of an emoji still ends the debugger. The names of
  the types of exceptions to pause at are not evaluated, so they are not looked at.
- **DEBUGRUN-021** (stage 1) — **Step Into without a session** starts it and pauses at the program's first statement
  (observed). **Step Over without a session** does the same (decision, 2026-12-24; the operator's capture shows its row
  enabled then): it builds, starts and pauses as Step Into does, under the same conditions, and an agent needs the same
  permission for it (DEBUGRUN-078). Step Out has nothing to step out of and stays disabled.
- **DEBUGRUN-022** (stage 1) — **Stop Debugging** ends the program at once and without a question (observed). **Detach
  All** lets it go on without the debugger (inferred), stage 3; it is not implemented yet (DEBUGRUN-161).
- **DEBUGRUN-085** (stage 1) — **Stop Debugging while the debugger is being started** and has not answered yet, when there is
  no session (DEBUGRUN-076), gives the start up (decision, answers open question 9: starting may take over a minute, and
  whoever started something can stop it). From the moment the debugger is being started, `debug.stop-debugging` is enabled,
  in the menu, by its shortcut and for automation. It returns at once, the debugger's process is ended with everything it
  started, also one that comes later, and the start is `notStarted` with the reason that it was stopped. That is no
  failure: no question, no error and no window tells of it. The next start can begin right away. The state `debug.session`
  stays as it was: `stopped`, and without a `lastEnd` of this start, which never had a session.
- **DEBUGRUN-124** (stage 3) — **Restart**, `debug.restart` (Ctrl+Shift+F5), ends the session as Stop Debugging does and starts
  the same project again as `debug.start` does, with the build before it (decision, 2026-12-25). It is enabled while the
  program runs or is paused. For the programs of a profile see DEBUGRUN-160.
  - **The same project** is the one of the session, also when another one is the startup item by now. When it cannot be
    started any more, the command fails and says why, and the session goes on.
  - The new session pauses at breakpoints as every start does, and not at the first statement, whichever command began the
    one before. A place of DEBUGRUN-120 is not run to again.
  - **When the build fails** nothing starts: the program stays ended, and the user is told as after `debug.start`.
  - **The files are saved first** (decision, 2026-12-25): what has unsaved changes is saved as before every start, with the
    question when another program has changed one of the files (BUILD-021, OUTSIDE-041). Only when all of it is saved the
    program is ended, and then the build begins. After Cancel, or when a file cannot be saved, the program runs on or stays
    paused where it was, nothing is built, and the start is `notStarted` with a reason that names the file. Until then the
    start is `saving` (STARTBAR-043). When the program ends by itself meanwhile, the start goes on once the files are saved.
  - **Pressed twice** it starts once: from then until the new session is there, the command is not enabled and fails.
  - It returns the number of the new start. An agent needs Run Programs for it, as for DEBUGRUN-078.
- **DEBUGRUN-180** (stage 1) — **The launch settings of a project** (public documentation: `dotnet run` and the public
  schema of the file) are in `Properties/launchSettings.json` in the project's folder. The object `profiles` holds named
  profiles. A start uses the first one, in the order of the file, whose `commandName` is exactly `Project`. Comments,
  commas after the last entry and a byte order mark are accepted, and fields that Rustide does not know are passed over.
  - Without the file, or without such a profile, the program starts as if there were no launch settings (STARTBAR-015).
  - They count for every start: with the debugger and without it (STARTBAR-022), of a project alone and as one of a launch
    profile of the solution (REFS-064), where each project has its own, and after Restart (DEBUGRUN-124).
  - The file is read in the background once the build has succeeded, so it counts as it is on the disk then (decision).
- **DEBUGRUN-181** (stage 1) — **Arguments.** `commandLineArgs` is split into arguments as Windows programs do it: at spaces
  and tabs outside of double quotes, with `\"` for a quote itself. This is so on every system, as in .NET. They come behind
  the arguments of the start target (public documentation).
  - In this text, in the working folder and in the values of variables, `%NAME%` stands for the environment variable `NAME`
    that Rustide has. A name that is not known stays as it is written (public documentation). `$NAME` is a plain text.
  - `$(NAME)` stands for a property of MSBuild, as in the product (public documentation). Rustide knows `ProjectDir`,
    `ProjectName`, `ProjectPath`, `ProjectFileName`, `SolutionDir`, `SolutionPath`, `MSBuildProjectDirectory`,
    `MSBuildProjectName`, `MSBuildProjectFile` and `MSBuildProjectFullPath`. With any other the program is not started, and
    the reason names the setting in which it stands, because the program would get a text that nobody meant (decision).
  - What is put in is not looked at again.
- **DEBUGRUN-182** (stage 1) — **Environment.** The variables of `environmentVariables` are added to those that the program
  gets anyway, and win over one of the same name, also over those of OPTDEBUG-023 (public documentation: over inherited and
  generated ones). On Windows names differ by more than letter case. A `DOTNET_STARTUP_HOOKS` of the profile runs behind the
  hook of DEBUGRUN-144, which stays (decision).
- **DEBUGRUN-183** (stage 1) — **Working folder.** `workingDirectory` replaces that of the start target. A relative one goes
  from the project's folder (public documentation). Missing or empty, that of the start target counts. When the folder is not
  there, the program is not started, and the reason says so (decision).
- **DEBUGRUN-184** (stage 1) — **A broken file is told** (decision). When the file is there but cannot be read, is larger
  than 1 MiB, is not valid, or has another kind of value in a setting that Rustide uses, the program is not started: the
  start is `notStarted`, and its reason and the status bar name the file, and the line and column or the setting. No value
  of the file is in the reason, since it can be secret. Rustide never writes the file.
- **DEBUGRUN-185** (stage 1) — **For agents** (decision; ADR 0006). What starts a program needs Run Programs as before
  (DEBUGRUN-078), whatever the launch settings say. A start in `debug.starts` that used launch settings has the field
  `launchSettings` with the name of the profile (`profile`), the names of its variables (`variableNames`), and
  `arguments`, `workingDirectory` and `environment` as the program got them from the profile. The last three can hold
  secrets: an agent without Read Program Output, which the values of variables need too (DEBUGRUN-082), gets the field
  `withheld` in their place, which names the permission.
- **DEBUGRUN-186** (stage 1) — **What is not followed yet** (decision): choosing another profile than the first, profiles
  with another `commandName`, `applicationUrl`, `launchBrowser` and the other settings of web projects, and an editor for the
  file. Nothing in Rustide says that they were followed.
- **DEBUGRUN-023** (stage 1) — **The program ends by itself**: the session ends, and the Output window says with which
  exit code (inferred).
- **DEBUGRUN-024** (stage 1) — **Break All** pauses the running program (public documentation); the next statement may
  then be in code without a source, which a page in a tab says instead of showing source (inferred).
- **DEBUGRUN-130** (stage 1) — **A program that stands still because of the debugger** (decision, 2026-12-25). When Break All
  meets something that the program reports at that moment, such as an exception, the pinned debugger can stop the program
  twice and let it go once (measured 2026-12-25). After the next Continue it says that the program runs, but the program
  stands still for good. Rustide notices that and says so.
  - **When it looks:** once the debugger was asked for a Break All, after each Continue and each step, also one that Rustide
    takes by itself at a breakpoint (BREAKPOINT-082). Every 200 ms it asks for the newest call of one thread. A program that
    runs has no calls that can be listed, so the first refusal shows that it runs. Then Rustide asks no more, until the next
    Break All. It looks no longer either when the program pauses or the session ends. Without a Break All it never asks.
  - **When it says so:** after 20 answers in a row, while the program has used no processor time and the debugger has reported
    nothing of it. With anything of the two the count begins anew. A program that waits, sleeps or is slow refuses, so it is
    never called stuck. When the processor time of the program is not known, Rustide does not ask and says nothing.
  - **What it says:** one sentence of our own in the status bar, and as a warning in the Output source "Debug"
    (DEBUGRUN-025). It names the project and the two ways out, Restart (DEBUGRUN-124) and Stop Debugging (DEBUGRUN-022),
    which work as always. Nothing is ended by itself. It is said once for each time that the program stands still.
  - **When it was wrong:** Rustide goes on looking. When the program turns out to run after all, both places say so.
  - The state `debug.session` tells it as `isStandingStill` (DEBUGRUN-076).
- **DEBUGRUN-025** (stage 1) — **Output** has a source "Debug" that gets what the debugger reports: loaded modules,
  ended threads, exceptions, messages of breakpoints (observed, except the messages). It is chosen when a session starts
  (observed). The source is there from the first session on: until then Rustide has no output of this name, and nothing
  of one in the state `output.text` (decision: an output belongs to what writes to it, and a Rustide in which nothing
  is debugged has nothing that does).
- **DEBUGRUN-026** (stage 1) — **The debugger breaks down or does not answer**: the session ends, the user is told, and
  the editor goes on working (decision). It broke down when its process ends, when it cannot be started, or when it
  sends something that is not a message of the Debug Adapter Protocol as Rustide knows it. It does not answer when one
  request stays without an answer for 20 seconds (decision: the pinned debugger gives up a request of its own accord
  after 15 seconds and says so). The debugger's process, and the program if the debugger started it, are ended then.
  - **A very long message** (decision, 2026-12-25): one of more than 16 MiB is not kept, but it is not breaking down
    either, because one long text in a variable of the program is enough for it. Up to an announced length of 1 GiB
    Rustide reads past it in pieces, so that it takes no more memory than a short one, and takes only `type`,
    `request_seq` and `event` from it. They count at the top level of the message alone, wherever they stand there; text
    inside of a string, or of something nested, is never one of them.
    - An answer fails its request, with the reason that the answer was too long, and everything else goes on. Locals and
      Autos give that reason in place of the rows (VARIABLES-062). An answer to a request that does not wait is dropped,
      as a short one is.
    - An event is left out, and the Output source "Debug" (DEBUGRUN-025) says once in a session that a message of the
      debugger was too long and was left out.
      That holds for an event without a name too.
    - **What the session takes from an event that is left out** (decision, 2026-12-25) is what its name alone tells, so
      that it believes nothing wrong:
      - `stopped`: the program has paused, and the debugger did not say why, nor in which thread. A debugger that writes
        the text of an exception there can make it that long; the pinned one names only the type and the module (measured
        2026-12-25). The frames are those of DEBUGRUN-056 for a pause without a thread. Continue, the
        steps and Stop Debugging work as at any other pause, and a place that the program was to run to is forgotten
        (DEBUGRUN-120).
      - `continued`: the program runs on. `terminated`: the session ends, as with a short one.
      - `exited`: the program has ended, and nobody knows its exit code. The end is told without one, never as 0.
      - An exit code of 0 that comes after a pause without a reason, with no other pause between them, is not told either:
        the pause may have been at an exception that nothing handles, after which the pinned debugger tells 0
        (DEBUGRUN-063).
      - Every other event changes nothing.
    - A message with a larger announced length, or one whose kind cannot be told, is the debugger breaking down. So is a
      request of the debugger that is too long, an answer without the number of its request, and a message that gives its
      kind or that number twice, or not as plain text and a plain number, or an event that gives its name twice. A stream
      that ends in the middle of a message is breaking down, as always.
    - What lies behind the kind and the number is not checked for being valid (decision, 2026-12-25).
    - While its bytes arrive the debugger counts as answering, so the 20 seconds of the requests that wait run anew from
      each piece. When the bytes stop before the message is whole, they run out as always.
  - **A message nested too deeply** (decision, 2026-12-25): one whose lists and objects lie more than 128 deep in each other
    is not breaking down either, because exceptions of the program that hold each other are enough for it. It is read past
    and taken as a very long one is, with the reason that the answer was nested too deeply. How deep it is, up to the
    length of 16 MiB, costs no more than its length.
  - **Where the user is told** (decision): in the status bar and in the Output source "Debug" (DEBUGRUN-025), with one
    line that names the project and gives the reason; in Output it is an error. An agent reads the same reason as the
    `reason` of `lastEnd` in `debug.session` (DEBUGRUN-076), or of the start in `debug.starts` when there was no session
    (DEBUGRUN-077). These are the places that tell every other end of a session, so a failure is not told elsewhere.
  - **What is not breaking down** (decision): a message of the protocol that Rustide has no use for. An answer to a
    request that does not wait, because Rustide never sent it, has its answer already or has cancelled it
    (DEBUGRUN-027), is dropped. An event that Rustide does not know is passed over: the protocol gets new ones, and
    debuggers add their own. What the debugger asks of Rustide is refused. Each time the session goes on, and a request
    that still waits keeps its 20 seconds: a debugger that only reports does not answer.
  - **From when the time counts** (decision): the 20 seconds of a request count from when the debugger's process runs
    and the request has been written to it, and anew from each answer to a request that was written before it, because
    a debugger works on one request after the other. Writing one message may take 20 seconds as well.
    - **Behind a cancelled request** (decision, 2026-12-25) it is the same: the first answer to a request that was
      cancelled is dropped, but the time of those that were written after it counts anew. The pinned debugger goes on
      with the properties that it is running when their request is cancelled, so without this, choosing another call
      while a slow property runs could end the session.
  - **How long a start may take** (decision): starting the debugger's process may take 60 seconds, so that a cold disk
    or a virus scanner does not end a healthy debugger. After that the start is given up like one that failed, with a
    reason of its own that says that the debugger did not start, and a process that still comes is ended at once.
- **DEBUGRUN-027** (stage 1) — **A request that is no longer wanted** is cancelled at the debugger, and an answer that
  comes all the same is dropped (decision; AGENTS.md rule 26 asks the same of the language host).
  - **What is no longer wanted** (decision): what Rustide asked about a pause that is over, which is the frames of the
    thread that paused, the exception, and the scopes and variables of a frame. The debugger's names for them hold only
    while the program stands still, so a late answer says nothing about the program as it is. A pause is over when the
    debugger says that the program runs on, or that it has paused anew.
  - **What stops being wanted earlier** (decision, 2026-12-25): the scopes and variables of a frame when another one is
    chosen, and all scopes and variables before Rustide asks for Continue or a step, so that what the user does next does
    not wait behind them. When the debugger refuses the Continue or the step, the program is still in the same pause, and
    what is still shown and was cancelled is asked for again. The members of open rows are asked for one row after the
    other (VARIABLES-061), because a debugger that works on one request after the other may not be able to give up the
    one that it is working on.
  - **What stays wanted** (decision): what a command asked for (running on, a step, pausing) and the breakpoints that
    the debugger was told. Their answers say what the session shows, so Rustide waits for them. When a session ends,
    nothing is cancelled: its debugger is ended with it (DEBUGRUN-029).
  - **How** (decision): Rustide sends the protocol's `cancel` with the number of the request, and waits for nothing. A
    cancelled request no longer waits, so the 20 seconds of DEBUGRUN-026 do not run for it any more, and they never run
    for the `cancel` itself. Rustide does not ask first whether the debugger can cancel: one that cannot refuses the
    `cancel`, or answers the request all the same, and either is dropped and changes nothing. A late answer is dropped
    by the number of its request, without a look at what it holds.
- **DEBUGRUN-028** (stage 1) — **Closing during a session** (inferred that the product asks; the words and the answers
  are a decision). File > Exit, closing the main window and File > Close Solution do not go on while there is a
  session. They ask first, with a question (QUESTION-050) of the kind `debug.stop-before-closing` before the solution
  closes and `debug.stop-before-exit` before Rustide exits: two kinds, as for unsaved changes (QUESTION-062), because
  an agent needs more for the second. Its title is "Rustide", it says that the program, which it names, is being
  debugged and that going on ends the session and the program, and its answers are Stop Debugging, the default, and
  Cancel, the way out. Stop Debugging ends the session as DEBUGRUN-022 does and then goes on with what was asked for,
  which may ask about unsaved changes next (EDITOR-121). Cancel leaves everything as it is. An agent may answer Stop
  Debugging only with Run Programs (DEBUGRUN-078), and with the permission for what follows as well: Open Solutions
  before the solution closes (RECENTSLN-012, QUESTION-062), and Exit Rustide before an exit (EXITING-020).
  Nothing is asked while a debugger is still being started and there is no session yet (DEBUGRUN-076), or when Rustide
  ends in a way that asks nothing (EXITING-014, EXITING-021), or when the solution of the session is closed in another
  way, which no command does (DEBUGRUN-080): then the debugger and the program are ended with what closes, as by Stop
  Debugging.
  - **The answers** (decision): their ids are `stop` and `cancel`, as the ids of other questions name what the answer
    does (QUESTION-050).
  - **While there is a session** (decision) is from the moment the session begins until it has ended (DEBUGRUN-076),
    so also while it is `starting`: the debugger has the program by then.
  - **As by Stop Debugging** (decision) says that nothing tells the two apart afterwards: `debug.session` has a
    `lastEnd` whose `how` is `stopped`, the Output says that debugging was stopped, and nothing is left of the debugger
    (DEBUGRUN-029). A debugger that was still being started is ended in the same way and leaves no `lastEnd`, because
    there was no session (open question 6).
  - **What giving the answer returns** (decision): what the answer to any question returns (QUESTION-061). After Stop
    Debugging that is the outcome of what goes on: the next question when one opens (QUESTION-064), and otherwise that
    it is done. `debug.session` tells that the session has ended, and the state of the solution or of the exit what
    became of the rest.
- **DEBUGRUN-029** (stage 1) — **Nothing is left of an ended session** (decision). However a session ends
  (DEBUGRUN-022, DEBUGRUN-023, DEBUGRUN-026, DEBUGRUN-028), Rustide ends the debugger's process by force, with
  everything the debugger started, and then waits until the debugger's process is gone. So no debugger runs on, and
  the operating system keeps nothing of an ended one for Rustide, as Linux and macOS do for a program that nobody
  waited for. The wait is not the user interface's, which never waits (AGENTS.md rule 24): the session ends at once,
  that its debugger is gone comes a moment later, and the session can say when. Rustide waits only for the debugger's
  own process; the program is ended by force with it and not waited for. A Rustide that exits does not wait either:
  the processes have been ended by then, and the operating system takes what is left of them.

### Stepping

- **DEBUGRUN-030** (stage 1) — **Step Into** goes to the next statement, into a called method if there is one, where it
  stops at the opening brace (observed). **Step Over** runs the call and stops after it; **Step Out** runs on until
  the method returns and stops in the caller, at the statement of the call (observed).
- **DEBUGRUN-031** (stage 1) — Braces count as places to stop: the opening brace of a body and the closing brace of a
  loop or a method (observed).
- **DEBUGRUN-032** (stage 1) — **Only the user's own code**: steps do not stop in code without symbols, such as the
  framework's (observed; the option "Enable My Code Only" is on, and OPTDEBUG-021 says what it changes).
- **DEBUGRUN-033** (stage 1) — A breakpoint that is reached during a step ends it there (inferred).
- **DEBUGRUN-034** (stage 2) — **Run to Cursor** (Ctrl+F10) runs until the line of the caret (public documentation;
  DEBUGRUN-120 to DEBUGRUN-123).
  **Set Next Statement** moves the next statement without running what is between (inferred). Both are in the editor's
  context menu.
  - **Set Next Statement cannot be done yet** (tried 2026-12-24 with the pinned debugger). The Debug Adapter Protocol has
    two requests for it, `gotoTargets` and `goto`. The debugger does not say that it knows them, and refuses both. So
    the command `debug.set-next-statement`, with `file` and `line`, counted from one, is registered as not implemented,
    the arrow in the margin cannot be dragged, and no text of Rustide says that it can (AGENTS.md rule 30; decision). For an
    agent the command needs Run Programs, because it changes what the program does.
- **DEBUGRUN-120** (stage 2) — **Run To Cursor**, `editor.run-to-cursor` (Ctrl+F10 in the editor), lets the program run until
  it comes to a place in the source (public documentation: it is like a breakpoint for one time; decision for the rest,
  2026-12-25).
  - **When**: while the program is paused it goes on. Without a session the startup item is built and started as by
    `debug.start`, under the same conditions, and pauses at the place. While the program starts or runs, the command is
    not enabled and fails as those of DEBUGRUN-075 do. It is not enabled either while no document with a caret is active.
  - **Where**: the statement at the caret, or the one that a breakpoint set there would get (BREAKPOINT-003,
    BREAKPOINT-016). With `file` and `line`, counted from one and given together, it is the statement of that line. The
    statement is looked up in the background; when there is none, the status bar says so and nothing runs. The line is
    the one that the statement has in the running program (BREAKPOINT-018). A place that is waited for during a build
    moves with the text until the program starts.
  - **On the way** everything pauses the program as always: breakpoints with their conditions, exceptions, Break All.
  - **The place is forgotten** when the program pauses, wherever and for whatever reason, when the session ends, and when
    the debugger refuses to let the program run on. So it counts once, and there is one place at most. When the program
    never comes there, it just runs on.
  - **It is no breakpoint of the user**: no dot, no row in the window Breakpoints, no state and no file has it, and no
    count of hits changes. The pause there has the reason `step` everywhere, also in Diagnostic Tools.
  - **A breakpoint of the user on the same line** does what it always does: it counts, writes its message, and when it
    pauses the program the reason is `breakpoint`. When its condition does not hold, or it only writes a message, the
    program pauses all the same, for the place.
- **DEBUGRUN-121** (stage 2) — **Force Run To Cursor**, `editor.force-run-to-cursor`, does the same, and neither breakpoints
  nor thrown exceptions pause the program on the way (public documentation). Breakpoints passed on the way are not
  counted and write no message (decision, 2026-12-25). Once the place is forgotten, all of them count again as the user
  has them then, also with what the user changed meanwhile. An exception that nothing handles pauses the program as always,
  because the program ends by it and never comes to the place; so do Break All and a pause that the program itself asks for
  (decision).
- **DEBUGRUN-122** (stage 2) — **The Run To Click button** (public documentation: a green arrow beside the statement under the
  pointer, while the program is paused; decision for the details, 2026-12-25). While the program is paused and the pointer
  is on a line where a statement begins, a green arrow stands directly left of the first statement that begins there, over
  the text and as large as the other icons of the editor. A click on it runs `editor.run-to-cursor` with this file and
  line; it moves no caret and selects nothing. Its tooltip says in our own words that the program runs to this line.
  - It goes when the pointer leaves the line or the text, while a mouse button is held for something else, and when the
    program runs. It is not there in a file whose language does not say where a program can pause.
  - Where the statements are is worked out in the background, once for each version of the text and only while the program
    is paused. A movement of the pointer reads no file and no text (AGENTS.md rule 24).
  - The setting `debug.show-run-to-click` switches it off (OPTDEBUG-030). A change counts at once.
  - The product's second button, which appears while Shift is held and forces the run, is not there yet.
- **DEBUGRUN-123** (stage 2) — **For an agent** (decision, 2026-12-25): both commands need Run Programs, named from
  registration, whether they start the program or let it go on. The file has to be one that the agent may use, by the rules
  for the breakpoints (BREAKPOINT-055); otherwise the command is refused in the words of MCPOPTIONS-059 and nothing runs.
  The commands return once the statement is being looked up; `debug.starts` and `debug.session` tell the rest.
- **DEBUGRUN-035** (stage 1) — While the program is paused the user may edit. Whether the change reaches the running
  program belongs to Hot Reload (STARTBAR-030). Marks move with the text (observed: a line inserted above the next
  statement moved it and the breakpoint).

### In the editor

- **DEBUGRUN-040** (stage 1) — **The next statement** has a yellow fill behind exactly its text, with black text, and a
  yellow arrow in the breakpoint margin, over the dot if there is a breakpoint (observed). The document comes to the
  front, with the caret at the statement, and scrolls only if it is not in view (observed). It gets the keyboard focus
  (inferred). The arrow is a thick one with a light border, a drawing of its own: that of Show Next Statement on the
  toolbar is thin and white (operator's captures, 2026-12-24; the color is in THEMEDARK-312).
- **DEBUGRUN-041** (stage 1) — **Another current frame**: its call has a gray-green fill and a bent green arrow in the
  margin (observed); its document is shown as above. Calls of the other frames on the stack have a gray fill, without an
  arrow (observed).
  - **The other calls** (decision, 2026-12-24) are marked in every open document that has any, as soon as it has loaded,
    and no document is opened for them. Frames at the same place make one mark, and calls that overlap have one
    together, so an endless recursion marks its call once. The marks lie under the next statement and under the matches
    of a search. Which frame is the current one changes only with the Call Stack (DEBUGRUN-052); until then it is the
    newest.
  - **The call of the current frame** (decision, 2026-12-25) has black text on its fill (observed) and lies over the gray
    marks and under the next statement. It gets its mark when it is chosen, and again when its document is closed and
    opened. Its fill stays when statements are not highlighted, as the gray one does (OPTDEBUG-026), and its file is not
    compared with the built one (OPTDEBUG-025). What keeps the file from being opened is told in the status bar.
- **DEBUGRUN-042** (stage 1) — **How long the last step took** stands after the next statement, small and gray, such as
  "≤ 2ms elapsed" (observed; option of OPTDEBUG-001; colors and sizes in THEMEDARK-620).
  - **What is measured** (decision, 2026-12-24): the time from the moment Rustide asks the debugger for a step, or to let the
    program run on, until the debugger's message that the program has paused has come to the session, whatever paused
    it. The debugger's own work is in it, so the program ran for that long at most, which the sign says. The time is
    rounded up to whole milliseconds, is at least 1, and is always told in milliseconds ("≤ 309ms elapsed", operator's
    capture, 2026-12-24).
  - **When there is none** (decision, 2026-12-24): at the first pause of a session, and at any other that comes without a
    step or Continue before it. A step that the debugger refuses leaves the time of the pause as it was.
  - **Where it stands** (decision, 2026-12-24): after the end of the line in which the statement ends, so that it covers
    neither a comment nor anything else behind the statement. It is no text of the document: it does not move, wrap or
    widen the line, cannot be selected, and the horizontal scroll bar does not count it. It moves with the line, and a line
    that is collapsed shows none. It comes and goes with the mark of the statement.
  - **The option** is the setting `debug.show-elapsed-time`, on by default. A change counts at once, also while the
    program is paused.
- **DEBUGRUN-043** (stage 1) — All marks go when the program runs on or the session ends (observed for the end).
- **DEBUGRUN-044** (stage 1) — **Where the next statement is** comes from the debugger (decision): it is the place of
  the newest frame of the thread that paused, with the file, and the line and the column at which the statement begins
  and ends. The debugger counts lines and columns from one, and columns in UTF-16 code units, as its protocol says
  (observed with netcoredbg 3.2.0, on a line with characters of two, three and four bytes before the statement). The
  mark is set once the debugger has listed the frames, on the text that the open document has then, and moves with
  edits from there on (DEBUGRUN-035). A statement whose end the debugger does not tell is marked from its beginning to
  the end of its line, and one whose beginning column it does not tell from the first character of its line that is
  not white space (decision). When the document is closed and opened again while the program is paused, it gets the
  mark again. Nothing is marked, and the status bar says why, when the newest frame has no source file (open
  question 2; the page of DEBUGRUN-024 comes with the Call Stack), when the debugger refuses to list the frames or
  lists none, when the file cannot be opened as text, or when the file has no such line. The status bar says so only
  as long as it is true: when the program runs on, the session ends, or the statement gets its mark after all, the
  sentence goes, unless the status bar shows something else by then (decision).
- **DEBUGRUN-045** (stage 1) — **The next statement for agents** (decision): the state `debug.next-statement`. While
  the program is paused and the debugger has told the place, it has `path` and `line`, `column` when the debugger
  told it, and `endLine` and `endColumn` when it told the end, all as the debugger counts them, from one; and
  `isMarked`, which says whether an open document shows the mark: it is false after the user has closed the document.
  While the program is paused and nothing can be marked, it has `reason`, the sentence of DEBUGRUN-044; a place that
  the debugger told and that cannot be marked has both, the place and the reason. In every other case, which includes
  the time until the debugger has listed the frames, it has no fields. While the program is paused it also has
  `elapsedMilliseconds`, the time of DEBUGRUN-042 as a number, whenever there is one and any other field: also when the
  setting hides it in the editor, and without a permission (decision, 2026-12-24).
- **DEBUGRUN-046** (stage 1) — **Show Next Statement** (Alt+Num *), `debug.show-next-statement`, brings the document of
  the next statement to the front, with the caret where the statement begins, and scrolls if the statement is not in view.
  A document that was closed is opened again and gets its mark (operator's request, 2026-12-24).
  - **When** (decision): it is enabled while the program is paused, and fails otherwise as the commands of DEBUGRUN-075 do.
    When no place of the statement is known, or the path alone says that its file is not opened, it fails with the reason of
    DEBUGRUN-044. The file is read in the background, so what only the disk tells, such as that it is gone, comes after the
    command has returned: in the status bar and as `reason` (DEBUGRUN-045).
  - **For whom** (decision): the file is opened for whoever runs the command, by the rules of DEBUGRUN-081. An agent
    needs no permission for it. When the file lies outside the folders that it may use, or is closed to it otherwise, the
    command fails with the refusal of MCPOPTIONS-059 and changes nothing, also when the file is open already. This refusal is the one
    exception of DEBUGRUN-117: it says that the place lies outside, and names neither the file nor the line (decision, 2026-12-25).
- **DEBUGRUN-047** (stage 1) — **The tooltip of the arrow** in the margin says in our own words that this statement runs
  next when the program goes on. The product's says also that the arrow can be dragged; Rustide's does not, as long as
  that cannot be done (DEBUGRUN-034; decision, 2026-12-24).

### Call Stack

- **DEBUGRUN-050** (stage 1) — **Call Stack** (Ctrl+D, C) lists the frames, the newest at the top, with the columns Name
  and Language (observed). A name reads `Shop.App.dll!Shop.App.Cart.Total() Line 22`, with the types and names of
  parameters (observed).
- **DEBUGRUN-051** (stage 1) — **At the left of a row** (observed): a yellow arrow at the newest frame, a bent green
  arrow at the current one if it is another, and a red dot where a breakpoint is at the call.
  - An arrow takes the place of the dot, and a breakpoint that is switched off has its hollow dot (decision, 2026-12-25).
    The breakpoint counts by the line that it has in the running program.
- **DEBUGRUN-052** (stage 1) — **A double click** on a frame, or Enter, makes it the current one (observed for the
  click): its source is shown, and Locals, Autos and Watch show its values (inferred). The caret goes to the start of the
  statement and the keyboard focus to the editor (observed, 2026-12-25).
- **DEBUGRUN-053** (stage 1) — **Code without a source** is one row "[External Code]" for each run of such frames, in the
  white of the other rows (observed); the button Show External Code shows these frames in its place, in gray, and stays
  pressed (observed). A row "[External Code]" that holds the newest frame has no arrow (observed).
- **DEBUGRUN-054** (stage 3) — The toolbar also has a search box with "previous" and "next", and "View all Threads"
  (observed).
- **DEBUGRUN-055** (stage 1) — While the program runs the window is empty (inferred).
- **DEBUGRUN-056** (stage 1) — **A very deep call stack**: Rustide asks the debugger for the newest 1,000 frames of the
  thread that paused and for no more, and the Call Stack says below them how many it does not list (decision: a
  message of the debugger of more than 16 MiB is not kept, DEBUGRUN-026, and a program that calls itself without end
  pauses with far more frames than fit into one). When the debugger refuses to list the frames, the Call Stack says so with
  the debugger's words instead of staying empty (decision; AGENTS.md rule 30).
  - **A debugger that lists what it was not asked for** (decision): of more than 1,000 frames Rustide keeps the newest
    1,000 and drops the rest, so that the bound holds whatever the debugger does. The total is the debugger's word, and
    Rustide does not correct it: the Call Stack says how many frames it does not list only when the total is larger
    than the number it lists, so a total that cannot be right says nothing. A total that is no count of frames, such as
    a negative one or one with a fraction, is no message of the protocol (DEBUGRUN-026).
  - **A debugger that lists no frame at all** (decision, 2026-12-25) for the thread that paused has told as little as one
    that refuses, so it is shown the same way, with words of our own.
  - **A pause without a thread** (decision, 2026-12-25): when the debugger does not say which thread paused and has told of
    none before, there is no thread whose frames could be asked for. That is shown the same way too: Call Stack, Locals and
    Autos say that the debugger did not say which thread paused, and nothing counts as being fetched. When the debugger
    tells of a thread during that pause, its frames are asked for, and they take the place of that sentence.
- **DEBUGRUN-110** (stage 1) — **The window** (decision, 2026-12-25) stands below the documents, before Breakpoints, and is
  open at the first session (DEBUGRUN-003). At the left of Name is a narrow column without a heading for the marks of
  DEBUGRUN-051 (observed), then come Name and Language. All three can be moved and resized
  ([../shell/list-columns.md](../shell/list-columns.md)), and the setting `debug.call-stack-columns` keeps that.
  Language is told by the ending of the source file: C#, F# or Visual Basic; it is empty for any other and for code
  without a source. The module stands before the name when the debugger has told of it. Every word of the debugger is
  told in one line (DEBUGRUN-083).
  A path of more than 4,096 characters counts as one that is not known, as for an ordinary file that Rustide cannot open; for an agent it lies outside (DEBUGRUN-117) (decision, 2026-12-25).
- **DEBUGRUN-111** (stage 1) — **The toolbar** (observed): the search box, previous and next; a line; View all Threads; a
  line; Show External Code. The first four are not implemented (DEBUGRUN-054) and are red. Show External Code is the
  setting `debug.show-external-code`, off by default, and a change counts at once (decision, 2026-12-25).
- **DEBUGRUN-112** (stage 1) — **One current frame** (decision, 2026-12-25): the debugging session has it, and every
  window that shows something of a frame follows that one. It is the newest one at each pause, but for an exception that
  code without a source threw (DEBUGRUN-126), and none while the program is not paused. Choosing the current one again shows its source again. The command fails and changes nothing without a
  pause, for a frame that is not listed, and for one without a source.
- **DEBUGRUN-113** (stage 1) — **External code opens nothing** (decision, 2026-12-25): a double click or Enter on such a
  row selects it (observed), and the status bar says that the debugger knows no source of it. The current frame stays.
- **DEBUGRUN-114** (stage 1) — **Selecting.** A single click only selects (observed). Ctrl adds and removes single rows, Shift selects up to a row, and
  Ctrl+A selects all, as in Locals (VARIABLES-067). A new pause selects none (decision, 2026-12-25) and shows the newest
  frame at the top, however far down the list was; within one pause the rows keep their place (decision, 2026-12-25). The row
  that says how many frames are not listed cannot be selected, by Ctrl+A or Shift neither. Within one pause the selected
  frames stay selected when Show External Code changes which rows there are; a row for several frames stands for its first.
- **DEBUGRUN-115** (stage 1) — **Commands** (decision, 2026-12-25). All work without a window, and only
  `call-stack.copy` needs a permission (DEBUGRUN-118): the others change only what is shown.

  | Id | Arguments | What it does |
  |---|---|---|
  | `view.call-stack` | | shows the window |
  | `debug.set-current-frame` | `frame` | makes the frame with this number the current one; the newest is 1 |
  | `call-stack.select-row` | `frame`, `selection` | selects the row that shows this frame; `selection` is `only`, `toggle` or `range`, and `only` when it is left out |
  | `call-stack.select-all` | | selects every row that can be selected |
  | `call-stack.copy` | | copies the selected rows (DEBUGRUN-118) |
  | `call-stack.switch-to-frame` | | makes the frame of the row that was selected last the current one, as Enter does |
  | `call-stack.show-external-code` | | shows the frames without a source, or one row for them again |
  | `call-stack.move-column`, `call-stack.set-column-width` | as LISTCOL-011 | arrange the columns |
  | `call-stack.search`, `call-stack.find-previous`, `call-stack.find-next`, `call-stack.view-all-threads` | | not implemented |

- **DEBUGRUN-118** (stage 1) — **Context menu** (observed for the names; decision for which of them, 2026-12-25): Copy (Ctrl+C), Select All (Ctrl+A); a
  separator; Switch To Frame; a separator; Show External Code, with a check mark while it is on. A right click on a row that is not selected
  selects it first. Copy puts a line for each selected row on the clipboard, in the order of the list, with name and language separated by a tab;
  it is disabled while nothing is selected. For an agent it needs what `variables.copy` needs, and it is refused when one of the selected rows is one that the
  agent is not told of (DEBUGRUN-117), in the words that it has when nothing is selected. Switch To Frame is disabled without a selected row, and
  for external code it does what DEBUGRUN-113 says. For an agent it is refused in the same way as Copy when that row is one that the agent is not
  told of. The menu can be opened with the keys that open other context menus, Shift+F10 and the menu key.
- **DEBUGRUN-119** (stage 1) — **While the program runs** the list is empty (observed; this confirms DEBUGRUN-055) and the headings of the columns are
  dimmed; Show External Code and the search box are not (observed). View all Threads stays red while it is not implemented. Locals and Autos dim their
  headings by the same means (VARIABLES-089).
- **DEBUGRUN-116** (stage 1) — **States** (decision, 2026-12-25). `debug.call-stack` has, while the program is paused and
  the debugger has answered, `frames`, or `reason` when it refused. A frame has `frame` (its number), `name` as the window
  shows it, `language`, `isExternal`, `isNewest`, `isCurrent` and `hasBreakpoint`, and with a source `path` and `line`.
  `notListedCount` is there when frames are not listed. `call-stack.window` tells what the window shows: the toolbar,
  whether external code is shown, the columns with their widths, whether their headings are dimmed (`areHeadingsDimmed`),
  the rows on the screen, the text in place of rows, and the `contextMenu` with `isContextMenuOpen`.
  `debug.call-stack` is a long state with the list `frames` (LONGSTATE-001; decision, 2026-12-25), read in parts by the place in what the agent is told.
  Its count is `frameCount` and the place of the first one `firstFrame`, both of the frames that this agent is told, so that they give no hint of one that is left out. While the program runs neither is there.
- **DEBUGRUN-117** (stage 1) — **What an agent gets** (decision, 2026-12-25). A frame whose source lies outside the folders
  that the agent may use is left out of both states, with its name, its line and that it is the current one. As long as
  Rustide has not found out where the path leads, and for a path that is not that of an ordinary file on this computer
  (DEBUGRUN-081), it counts as outside. When any frame is left out, `notListedCount` is left out too, and so is the row
  for it. The numbers of the others stay. `debug.set-current-frame` and `call-stack.select-row` refuse such a frame in the
  same words as one that is not there, before anything happens. The frames of external code are told: they name no file.
  - This holds for everything that an agent can read or is answered, not for the two states alone (decision, 2026-12-25). When the newest frame is left out, `debug.next-statement`
    has no fields but `elapsedMilliseconds`, which stays there when there is such a time, as if the debugger had not listed the frames yet. When the text of the status bar names the file of such a frame, an agent
    gets the text that stood there before.
  - Where a path leads is found out again at each pause, before an agent is told anything of its frames, because the program can have turned a link meanwhile
    (decision, 2026-12-25). Until that is known of a frame, this one is left out, and the others are told.
  - The variables of a frame that is left out are told to an agent with Read Program Output: they are what the program holds, and name no place (decision, 2026-12-25).

### Exceptions

- **DEBUGRUN-060** (stage 1) — **An unhandled exception** pauses the program at the statement that threw it (observed).
  The next statement mark is there, followed by a round red mark with a white cross, and a small window points at it
  with a tip (observed). The same holds for every other pause at an exception (observed for one that is checked,
  DEBUGRUN-065).
  - **The red mark** stands behind the end of the line, before the elapsed time (observed), and moves with the text. A click
    on it opens the window again (inferred). It is there only where the statement or the call is
    marked: not in a file that was changed after the build (OPTDEBUG-025) nor in a collapsed region. The state
    `debug.exception` tells the exception in those cases too.
  - Both go when the program runs on and when the session ends.
- **DEBUGRUN-061** (stage 1) — **The exception window** holds (observed): the heading, at the right buttons to pin and
  close it; the type in bold with the message in quotation marks; and the links Show Call Stack, View Details
  (VARIABLES-040 with `$exception`) and Copy Details. It can be made larger at its corner. Esc closes it, and the red
  mark opens it again (inferred). A link to an assistant is left out (decision).
  - **The heading** is "Exception Unhandled" when nothing handles the exception and "Exception Thrown" when it is only
    thrown (observed), "Exception Unhandled in User Code" for DEBUGRUN-067, and "Exception Thrown" as long as the debugger
    does not say which (decisions, 2026-12-25).
  - **When it opens**: by itself at each such pause, once the debugger has told of the exception or has refused to, unless
    OPTDEBUG-031 is off (decision, 2026-12-25). The keyboard focus stays in the text.
  - **Where**: below the line, or above it when there is no room below, over the pane that has the focus. Scrolled out of
    view, the line takes the window with it. **Pinned**, it stays in view at the edge of the text then. A pin holds for one
    pause, and Esc closes a pinned window too (decisions, 2026-12-25).
  - **Esc** in the text first closes what else is open there, such as the completion list, and then this window. In other
    windows it does what it does there (decision, 2026-12-25).
  - **Its size** is kept until Rustide ends. Its height follows what it holds until it was changed (decision, 2026-12-25).
  - **View Details** is marked as not implemented as long as there is no window of VARIABLES-040.
  - **Left out** (decision, 2026-12-25): the button with the clock and the green triangle, because what they do is not known
    (open question 3); and the heading "Exception Caught" with the first call stack, because the pinned debugger does not
    say at a step that it has come to a `catch`.
- **DEBUGRUN-062** (stage 2) — **Exception Settings** in that window is a part that can be folded, closed at first
  (observed) and open at first when the program is paused because the type is checked (observed).
  - **Break when this exception type is thrown** (observed) is the check box of the type in the window of DEBUGRUN-064. When
    the type is not in that list, it shows the box of the types not in the list, and switching it on adds the type and checks
    it (DEBUGRUN-066); while that box is on, it cannot be switched off here, and the status bar says where it can
    (decision, 2026-12-25).
  - **Except when thrown from** names the module that threw the exception (observed). The debugger cannot limit a pause to
    modules (DEBUGRUN-065), so its check box is marked as not implemented.
  - The links **Open Exception Settings** and **Edit Conditions** (observed); the second is not implemented (DEBUGRUN-065).
  - The part is not there as long as the debugger has not told the type (decision, 2026-12-25).
- **DEBUGRUN-125** (stage 1) — **The text of an exception** (decision, 2026-12-25; no capture shows an exception with an inner
  one). The window says the full name of the type, a colon and the message. For each inner exception follows a line that
  begins with "Inner exception:" and says the same. When an exception holds several, such as one that gathers what several
  tasks threw, all of them are told in their order, each with those inside it before the next one.
  - Line breaks are kept. Other control characters are shown as spaces, and marks that change the direction of the text are
    left out, so that no text can pose as something else (DEBUGRUN-083). For the same reason every line of a message but
    its first begins with four spaces more, and so does every line of a stack trace, also in what is copied: only a line that
    Rustide writes begins with "Inner exception:", "Module:" or "Stack trace:" at the edge.
  - A long text scrolls in its place. It is shown in parts of at most 4,096 characters: below it stand which part it is and
    links to the previous and the next one, so that all of it can be read, as far as the debugger told it.
  - **Copy Details** copies all of it, with the module and the stack trace of each exception, whatever part is shown.
  - **When the debugger did not tell**: the window says that the text of the exception is too long to show, when the answer was
    longer than what Rustide takes (DEBUGRUN-026), or that the debugger did not tell the exception, with its reason; and below
    it what the debugger said of the pause, if anything, in one line, cut off as the reason is when it is long. An answer that
    was nested too deeply (DEBUGRUN-026) has the sentence that too many exceptions are inside each other to show them.
    Output "Debug" says it too. Copy Details copies what is shown then.
- **DEBUGRUN-126** (stage 1) — **An exception that code without a source threw**, such as the framework's: the newest frame with
  a source becomes the current one at the pause, with the green fill and the bent green arrow at its call, and the red mark
  stands behind that line (observed). This happens once in each such pause. When the user makes another frame current, the
  red mark and the window go until this one is chosen again. When no frame has a source, there is no place for the mark and the window; the
  state and Output tell the exception (decisions, 2026-12-25). An agent that let the program run gets no file opened that it may not
  use (DEBUGRUN-081).
- **DEBUGRUN-129** (stage 1) (decision, 2026-12-25): **The calls at an exception are those of the stopped program**, with their
  arguments and local variables. When the newest call has no line, the pinned debugger answers with calls that it reads out of
  the text of the exception, which have no variables, or those of another call.
  - Such an answer shows itself: each of its calls has a source and neither a module nor a column. Only then, and only at an
    exception, the debugger is asked again from the second call on, from the third, and so on, until it lists calls of another
    kind, at most 32 times. A pause without such an answer costs no second request, and until the calls are known they
    count as being fetched.
  - The two newest calls are those with which the runtime throws, and belong to no code that anybody wrote: they are left out,
    and so are calls of the runtime's exception handling that are listed behind them. They do not count as calls that are not
    listed (DEBUGRUN-056). A statement of the program that throws is therefore the next statement (DEBUGRUN-060).
  - Every other call that the debugger passes over in this way has no source. It is external code without a name
    of its own: "[External Code]", also while external code is shown. DEBUGRUN-126 holds then.
  - When the debugger refuses one of the further requests, or lists no other call with a source, the calls of the first answer
    stay. An exception that comes out of an awaited method is such a case: where it was thrown is known then, and the
    variables there are gone.
  - Of a call stack of more than 1,000 calls no call beyond the newest 1,000 is asked for (DEBUGRUN-056).
- **DEBUGRUN-127** (stage 1) — **Commands** (decision, 2026-12-25). All work without a window. Those with a mark need Read
  Program Output, because they give away what the program holds: the clipboard, how long the text is, whether the debugger
  told a type, which alone has settings, or, for the check box, the name of the type in `debug.exception-settings`. A type
  that a person has switched on there is the person's own choice and is told to everybody (DEBUGRUN-069).

  | Id | Arguments | Permission | What it does |
  |---|---|---|---|
  | `exception-window.show` | | | opens the window: the red mark |
  | `exception-window.close` | | | closes it: Esc and the cross |
  | `exception-window.toggle-pin` | | | pins it, or no longer |
  | `exception-window.show-part` | `part` | yes | shows this part of the text in the open window; the first is 1 |
  | `exception-window.copy-details` | | yes | Copy Details |
  | `exception-window.view-details` | | yes, and Run Programs | not implemented |
  | `exception-window.set-size` | `width`, `height` | | its size in pixels |
  | `exception-window.toggle-settings` | | yes | folds or unfolds the part of DEBUGRUN-062 |
  | `exception-window.toggle-break-when-thrown` | | yes | switches the check box of the type |
  | `exception-window.toggle-module` | | | not implemented |

  Without a pause at an exception they are disabled, and those that need the window to be open fail while it is closed.
- **DEBUGRUN-128** (stage 1) — **The state `debug.exception`** (decision, 2026-12-25) has no fields without a pause at an
  exception. With one it has `isWindowOpen`, `isPinned` and, once it was changed, `size`; and, with Read Program Output,
  `heading`, `text` (the part that is shown), `part`, `partCount`, and either `type`, `module`, `breaksWhenThrown` and
  `areSettingsOpen`, or `reason` when the debugger did not tell. Without the permission `withheld` stands in place of these,
  of `areSettingsOpen` too, because at first it follows the kind of the exception. Nothing here names a file or a line
  outside of what the program itself says. The status bar never says the type or the message.
- **DEBUGRUN-063** (stage 1) — **Continue** after an unhandled exception ends the program (inferred). An exception that
  the program handles does not pause it, unless the settings say so (inferred). One that nothing handles is reported in
  Output (observed).
  - **Handled exceptions are not reported** (decision, 2026-12-24): the pinned debugger tells of one only by pausing the
    program at it. Pausing at each and going on at once would slow a program down that throws many, and would show
    pauses that nobody asked for.
  - **How such a program ended** (decision, 2026-12-24; AGENTS.md rule 30): the pinned debugger tells the exit code 0 for a
    program that an unhandled exception ended, which would make a crash look like a success. When a session was paused at an
    unhandled exception and the program ends after Continue, a 0 is therefore not passed on: Output says that the program
    was ended by the unhandled exception, with its type, and `lastEnd` and the start in `debug.starts` have no `exitCode`.
    Any other code is told as always, beside the exception.
  - **Details of it** (decision, 2026-12-24): an exception of which the debugger did not tell what it is counts as
    unhandled, because it pauses at no other by itself; Output then says that an unhandled exception ended the program.
    The status bar says that too and leaves out the type, which stands in Output: an agent reads the status bar without
    Read Program Output (DEBUGRUN-082).
- **DEBUGRUN-064** (stage 2) — **The window Exception Settings** (Debug > Windows > Exception Settings, Ctrl+Alt+E) says at
  which exceptions the program pauses (operator's captures, 2026-12-24).
  - **The list** is a tree with the columns Break When Thrown, Conditions and Additional Actions, which can be resized and
    moved ([../shell/list-columns.md](../shell/list-columns.md)). Additional Actions is hidden at first. A group is one row
    with an arrow, a check box and its name, collapsed at first. Below it stands first a row for all types that are not in
    the list, then the types in alphabetical order, each with a check box and its full name (observed). The first is called
    `<All types that are not in this list>` (our own words). One row is selected at a time (decision).
  - **Groups**: only the one of the .NET runtime, called ".NET Runtime Exceptions", because the debugger knows no other
    (decision). Its types are the public ones that the documentation of the .NET class library lists, without the obsolete
    ones, those of a browser and those of one vendor's user interface frameworks (decision).
  - **The toolbar**, left to right (observed): show only what is checked; a line; add a type, delete the selected one, edit
    its conditions, put the defaults back; at the right the search box. Adding, deleting and the conditions are dimmed
    while no row is selected (observed). Deleting is dimmed too for a group and for the row of the types not in the list,
    which cannot be deleted (decision). The tooltips are in our own words.
  - **The search box** shows the types whose names contain the text, whatever its capitals, below their group,
    without the row of the types not in the list (decision). Beginning a
    search, and showing only what is checked, expands the groups, which can be collapsed again. When nothing is left the
    window says so. Esc empties the box (decision). Neither is kept over a restart (decision).
  - **The context menu** (observed): Add, Delete, Edit Conditions, Restore Defaults; a line; Continue When Unhandled in User
    Code, with a check mark when it is on for the row; a line; Show Columns with Additional Actions.
  - **Keys**: Space turns the check box of the selected row around, Del deletes the type, Right and Left expand and collapse
    a group, and Enter does so too (decision). Shift+F10 and the menu key open the context menu (CTXMENU-010).
- **DEBUGRUN-065** (stage 2) — **A checked type pauses the program where it is thrown**, whether or not something handles it
  (documentation). An unchecked one does not: then only DEBUGRUN-063 and DEBUGRUN-067 hold. At first nothing is checked
  (decision; the captures show one type of a vendor's framework checked, which Rustide does not list).
  - **Exact types**: only the type itself counts, not those derived from it (observed with the pinned debugger).
  - **The row of the types not in the list** stands for every other type, also those of the program and those that were
    deleted from the list.
  - **The box of a group** is checked when all below it are, empty when none is, and filled with a square otherwise
    (observed). A click checks all, or unchecks all when all are checked (decision). It counts the row of the types not in
    the list too, and all types, whatever a search shows (decision).
  - **During a session** a change holds at once, while the program runs and while it is paused (tried with the pinned
    debugger, 2026-12-24).
  - **An unhandled exception of a checked type** pauses the program twice: where it is thrown, and again as unhandled when it
    runs on (tried with the pinned debugger).
  - **Conditions** are not available (decision, 2026-12-24): the pinned debugger cannot limit a pause to modules. Rustide
    could do it only by pausing at each such exception and going on at once, which slows the program down (DEBUGRUN-063).
    The column stays empty, and Edit Conditions is marked as not implemented.
- **DEBUGRUN-066** (stage 2) — **Adding, deleting and the defaults.**
  - **Add** opens a line with a text box above the list; Enter adds the type and Esc closes the line (decision; no capture
    shows how the name is asked for). The new type stands in alphabetical order and is checked (documentation), its
    group is expanded and it is selected (decision). A type that is in the list already is checked. Rustide cannot tell
    whether a type exists (documentation).
  - **Names** are full names with their namespace. Spaces around one are dropped, and the plus sign before a nested type is
    written as a dot, as the debugger does. A name can have letters, digits, `_`, `.`, `+` and the backtick, begins with a
    letter or `_`, and is at most 512 characters long; any other is refused with the reason. At most 1,000 types can be
    added (decision).
  - **Generic types**: the pinned debugger does not pause at a name with a backtick, such as ``Shop.App.Wrapped`1`` (tried,
    2026-12-24). Such a name can be added (decision), and the status bar says that the program will not pause at it.
  - **Delete** takes a type out of the list without a question. It then counts as not in the list.
  - **Restore Defaults** brings back the deleted types, takes out the added ones, and unchecks everything, without a
    question. The columns stay as they are (decision).
- **DEBUGRUN-067** (stage 2) — **An exception that code of the user does not handle but other code does**, such as the
  framework's, pauses the program (documentation). **Continue When Unhandled in User Code** switches that off for a type,
  for the types not in the list, or for a whole group; the column Additional Actions says for which it is off
  (documentation). It holds only while the debugger is limited to the user's code (documentation; tried with the pinned
  debugger). An exception that an asynchronous method throws and code of the user catches does not pause it (tried).
- **DEBUGRUN-068** (stage 2) — **What is kept**: which types are checked, added, deleted and continued at, in the user's own
  settings as `debug.exceptions`, and the columns as `debug.exception-settings-columns`. Both hold for every solution and
  are never written into one (decision). The settings file holds only what differs from the defaults (decision). A name in it
  that makes no sense is left out, and all others stay (decision, 2026-12-25).
- **DEBUGRUN-069** (stage 2) — **Commands and states** (decision). All commands work without a window, and none needs a
  permission: they change what a program that the user starts is paused at, and can be undone. The states withhold nothing.

  | Id | Arguments | What it does |
  |---|---|---|
  | `view.exception-settings` | | shows the window |
  | `debug.set-exception-break` | `type` or `group`, `on` | checks or unchecks a type of the list, or a group. The type `*` is the row of the types not in the list. A type that is not in the list is refused |
  | `debug.set-exception-continue` | `type` or `group`, `on` | Continue When Unhandled in User Code, for the same |
  | `debug.add-exception` | `type` | adds a type and checks it |
  | `debug.delete-exception` | `type` | deletes a type |
  | `debug.restore-exception-defaults` | | Restore Defaults |
  | `exception-settings.select-row` | `type` or `group` | selects a row that is shown |
  | `exception-settings.toggle-group` | `group` | expands or collapses a group |
  | `exception-settings.search` | `text` | fills the search box |
  | `exception-settings.show-only-enabled` | | shows only what is checked, or everything again |
  | `exception-settings.add` | | opens the line for the name, or closes it |
  | `exception-settings.delete` | | deletes the selected type |
  | `exception-settings.edit-conditions` | | not implemented |
  | `exception-settings.continue-when-unhandled` | | turns Continue When Unhandled in User Code around for the selected row |
  | `exception-settings.toggle-column` | `column` | shows or hides Additional Actions |
  | `exception-settings.move-column`, `exception-settings.set-column-width` | as LISTCOL-011 | arrange the columns |

  The state `debug.exception-settings` has the `groups`, each with `group`, `name`, `breaks` (`all`, `some` or `none`) and
  its `types`: each with `type`, `breaks`, `continuesWhenUnhandled` and `isAdded`, the first one being `*`. The state
  `exception-settings.window` tells what the window shows: the toolbar, the text of the search box, whether only what is
  checked is shown, whether the line for a name is open, the columns with their widths, the rows on the screen, the text in
  place of rows, and the context menu.

### The console window of a debugged program

Decisions of 2026-12-25, except where marked. The way was tried with the pinned debugger on Windows 10 that day. **Host** is
Rustide's console host, `rustide-cli console`, which STARTBAR-023 uses too; **hook** is a small library of ours that the .NET
runtime runs in the program before any code of the program.

- **DEBUGRUN-140** (stage 1) — **When a window comes.** On Windows, every start under the debugger (`debug.start`, a step or a
  run to a place without a session, `debug.restart`) of a program whose start target says that it is a console program
  (STARTBAR-015) opens one console window, after the build has succeeded and before the debugger starts. No window comes
  - for a program with windows of its own;
  - for a run of tests, with the debugger or without;
  - when the build fails, or the start is given up before (STARTBAR-022, DEBUGRUN-085);
  - on Linux and macOS, where DEBUGRUN-006 holds. Nothing is said there, since nothing failed.
- **DEBUGRUN-141** (stage 1) — **What the window is.** Its title is at first the path of the program, as when the program is
  started by itself; the program may change it. When the program has ended and the window stays, the title
  becomes "Rustide Debug Console" at once, whatever it was (observed; our own words; decision, 2026-12-26). The program
  reads what is typed there, and its standard output and standard error show there and nowhere else.
  - **Output "Debug"** still gets everything that the debugger reports: modules, threads, exceptions, messages of
    breakpoints, and what the program writes for a debugger, such as with `Debug.WriteLine`. Rustide hides nothing that the
    debugger passes on: when code took its streams before the hook ran, what it writes comes there, as without a window.
  - **Ctrl+C** goes to the program, as in every console. It does not end the host.
  - **Closing the window by hand** ends the program, as Windows does it for every program in a console, and the session ends
    as in DEBUGRUN-023. The host goes a moment before the program then, which is no failure (DEBUGRUN-145).
- **DEBUGRUN-142** (stage 1) — **The end of the session**, however it ends. The window says below what the program wrote that the
  program has ended, with the number of its process and its exit code, the code in decimal and in hexadecimal digits, each as
  far as it is known (DEBUGRUN-063); then which option closes the window by itself (OPTDEBUG-033), and that any key closes it.
  Then it stays until a key is pressed. Keys that only change others do not count: Shift, Ctrl, Alt, the Windows key and the
  locks; Ctrl+C does. Neither does what was typed before those lines. With the option of OPTDEBUG-033 on the window closes at
  once instead. (observed; decision, 2026-12-25.)
- **DEBUGRUN-143** (stage 1) — **What is left behind.** A window lives no longer than the Rustide that opened it, and no program
  runs on in it:

  | What happens | The program | The window |
  |---|---|---|
  | The program ends, Stop Debugging, the debugger breaks down | is ended (DEBUGRUN-029) | as in DEBUGRUN-142 |
  | Restart | is ended | closes, also one that waits for a key; the new start opens a new one |
  | A start is given up, or fails, before the program runs | there is none | closes at once, also when it comes only later |
  | Rustide exits, or its solution closes with it | is ended | closes at once, also one that waits for a key |
  | Rustide crashes or is ended by force | is ended with the debugger | closes at once: the host sees that the connection is gone |
  | The host breaks down | goes on, and the session with it | stays as long as the program is in it, and closes with it |
  | The hook breaks down | goes on without the window | closes at once (DEBUGRUN-145) |

  Windows do not pile up: one that waits for a key does not hinder the next start, and closes when that start opens its own, so
  there are never two that Rustide has finished with. When the new one cannot be opened, the old one stays. (decision,
  2026-12-25: the old window is not emptied and used again.)
- **DEBUGRUN-144** (stage 1) — **How the program comes into the window.** The debugger starts the program as always. In the
  program's environment Rustide sets `DOTNET_STARTUP_HOOKS` to the hook, followed by what the user has there, and
  `RUSTIDE_CONSOLE_PIPE`, `RUSTIDE_CONSOLE_SECRET` and `RUSTIDE_CONSOLE_PROCESS`, the number of the host's process. The hook
  first takes its own four traces away, so that neither the program nor what it starts sees them and the user's own hooks run as
  always. Then it leaves the console that the program has, joins that of the host, and opens the three standard streams there.
  It loads no library into the program that would not be there without it.
- **DEBUGRUN-145** (stage 1) — **Whatever fails, the program runs**, as DEBUGRUN-006 says, and one line in the Output "Debug"
  names the project and says that it runs without a console window, and why. No question comes, no start fails for it, and
  the breakpoints, the exit code and the end of the session are as always. It counts as failed when
  - the host or the hook is not where Rustide stands, or cannot be started;
  - the host has not greeted Rustide (DEBUGRUN-147) after 10 seconds. It is ended by force then;
  - the hook says that it could not move the program, or has said nothing 10 seconds after the debugger said that the program
    runs, such as in a program that was built without startup hooks. The window closes then;
  - either breaks the rules of DEBUGRUN-147 and DEBUGRUN-148.

  The hook lets no exception out, waits at most 5 seconds for the connection, and leaves the program's streams as they were
  unless all of them can be replaced. When the host goes later, the line says that Rustide cannot follow the window any more, or, when
  the program had not moved into it yet, that it runs without one, and the session goes on. That line comes once, and only when the
  program still runs or is paused 2 seconds later, because closing the window by hand ends both; one that ends within them leaves
  no line and no `reason` (DEBUGRUN-149; decision, 2026-12-25). The time in which the window opens counts as that in which the
  debugger is being started, so Stop Debugging gives the start up (DEBUGRUN-085).
- **DEBUGRUN-146** (stage 1) — **Who may connect.** Rustide listens at a named pipe for one window. Its name is drawn at random
  for each, it did not exist before, it takes no connection from another computer, and only the user has rights to it.
  - **Two secrets**, one for the host and one for the hook, each of 256 random bits of the operating system, written as 64
    small hexadecimal digits. They are handed over in the environment of the process alone, which no other user can read:
    never on a command line, in a file, a state, an Output or a log.
  - **Each counts once.** Whoever greets with the host's secret must also be the process that Rustide started as the host, as the
    operating system tells it. The hook's is worth nothing any more once the hook was given up or the session has ended.
  - **A stranger** gets no answer, and its connection is closed. It takes nothing away: the real host and hook still come
    through, also while strangers hold connections and say nothing. A connection that has not greeted after 10 seconds is closed.
- **DEBUGRUN-147** (stage 1) — **The messages**, version 1. Each is one line of JSON in UTF-8, ended by a line feed, as between
  Rustide and an attached `rustide-cli mcp`; an unknown field or `type` makes it invalid. The first of every connection is the
  greeting.

  | From | Message | When |
  |---|---|---|
  | host, hook | `{"type":"hello","version":1,"secret":"…"}` | first, once |
  | Rustide to the host | `{"type":"welcome","version":1,"title":"…"}` | after its greeting, once |
  | host | `{"type":"screen","lines":["…"]}` | when what the window shows has changed, at most 10 times a second, and once more at the end |
  | Rustide to the host | `{"type":"running","processId":4711}` | when the debugger has told the process of the program, once, before the end |
  | Rustide to the host | `{"type":"ended","exitCode":3,"closes":false}` | when the session has ended, once; `exitCode` is null when it is not known, and `closes` says whether the window closes at once |
  | hook | `{"type":"moved"}` | when all three streams are those of the window |
  | hook | `{"type":"notMoved","step":"joinConsole","systemError":5}` | otherwise; `step` is `leaveConsole`, `joinConsole`, `openStreams` or `other`, and `systemError` is the number of the operating system, or null |

  Rustide tells the host in this order: `welcome`, `running`, `ended`. `processId` is a whole number of 32 bits without a sign, just as
  the debugger has told it; the host only shows it, and does not ask whether there is such a process. When the debugger never tells
  one, `running` is left out, and the window names no process at the end (DEBUGRUN-142).

  The hook sends its two messages and closes the connection. Rustide never answers it. The host closes its window when the connection ends,
  whatever was said before.
- **DEBUGRUN-148** (stage 1) — **What is wrong with a message.** A connection that breaks one of these is closed, nothing of what
  was wrong is taken, and nothing after it is read: a greeting of more than 1,024 bytes; another message of more than 2 MiB; a line that is
  no message or not UTF-8; another version; a secret that is not known or was used; a message out of its order, a second one of
  those that come once, or one that belongs to the other side; and an end in the middle of a line.
  - **It holds for both sides.** The host closes its window when Rustide breaks one of these, and so does it when `welcome` is not the
    first that it is told, or when anything but the end of the connection follows `ended`.
  - **A program that writes without end** cannot fill Rustide: of screens that it has not looked at yet, Rustide keeps the newest
    and at most one that was already on its way. The host sends a screen, never what scrolled past.
  - **What a screen may hold**: the last 300 lines, and of each the first 1,000 characters; Rustide drops the rest. Control
    characters and the separators of lines and paragraphs of Unicode become spaces, and marks that change the direction of the text are left out (DEBUGRUN-125). Spaces at the end
    of a line and empty lines at the end of the screen are left out. In the window itself all shows as the console shows it.
- **DEBUGRUN-149** (stage 1) — **What an agent gets.** The state `debug.console`, which works without a window of Rustide too:

  | When | Fields |
  |---|---|
  | no window was opened yet, the last start needed none, or its window has closed | `isOpen`: false |
  | the last start should have had one, and something failed | `isOpen`: false, and `reason`, the words of DEBUGRUN-145 |
  | the window of the last start is there | `isOpen`: true, `startNumber`, `hasProgramEnded`, and `lines`: what the window shows |

  - **After a start of several programs** (DEBUGRUN-152) `programs` lists all of them in the order of their start, each with
    `startNumber`, `name` (its project) and the fields of the table for its own window. The fields beside `programs` stay
    those of the last start (decision, 2026-12-29).
  - **`lines` needs Read Program Output**, for it is what the program writes and what the user types (DEBUGRUN-082). Without the permission
    `withheld` stands in its place, with the words that every other state has for that. Nothing else changes with what the
    program writes: not the length, not that something came. It stays so after the program has ended. No other state, no answer of a
    command, no message in the status bar and no log holds any of it. A person reads all of it.
  - **`reason`** is told without a permission: Rustide's own words, and the number and the words of the operating system. It holds nothing that
    the program, the host or the hook wrote.
  - **Typing** into the window is not offered to agents, with whatever permission, because it is where a user types passwords:
    no command does it, and Rustide has no message for it. The description of the state says so.
  - **Run Programs** is what a start needs, as before (DEBUGRUN-078), and it is asked again when the build has ended (MCPOPTIONS-066). When the
    answer is no by then, no window opens and no debugger starts.

### Several programs

A launch profile can start two or more programs with the debugger (REFS-046). What was seen of that is in the open
questions 17 to 23, question 6 of [breakpoints.md](breakpoints.md) and question 9 of [variables.md](variables.md).

- **DEBUGRUN-152** (stage 3) — **One session over several programs** (observed; the rest is a decision). All programs
  that a profile starts with "Start" belong to one session. Each has a debugger of its own, so that one that hangs or
  breaks down takes only its own program with it. They are started in the order of the profile, the next one when the
  one before it was started. There is one Continue, one Break All, one Stop Debugging, one Restart. A program that the
  profile starts without the debugger does not belong to the session. With one program everything is as it was.
- **DEBUGRUN-153** (stage 3) — **The current program** (observed). One of the programs is the current one, at first the one
  that was started first. The state of the session, Call Stack, Locals, Autos, Watch, Immediate, the statement of the
  pause, the box about an exception and Diagnostic Tools are of it.
  - **A program that stops by itself** (at a breakpoint, an exception, the end of a step) while the current one runs
    becomes the current one.
  - **Choosing** another program (DEBUGRUN-163) makes it the current one. When it is paused, its place in the source is
    opened, as at a pause; when it runs, only the current program changes.
  - **When the current program ends**, the next is one that has stopped by itself and was not shown yet, or else the first
    that is paused, or else the first (decision).
  - **What belongs to a pause** ends with the choice of another program as it does when the program runs on: an
    expression that is still being evaluated is given up, and a late answer of a program that is not the current one any
    more is dropped (AGENTS.md rule 25; decision).
- **DEBUGRUN-154** (stage 3) — **All stop together** (observed). When a program stops, the others are paused too, also one
  that comes to run only then. The option "Break all processes when one process breaks" (OPTDEBUG-001),
  `debug.break-all-programs`, on by default, decides it. While it is off, only the program that stopped is paused
  (decision). **Break All** pauses all in both cases, and the program that was started first is the current one then
  (observed). A program that the debugger could not pause goes on running; the list says so, and Output says why.
- **DEBUGRUN-155** (stage 3) — **Going on** (observed). Continue lets all paused programs run. A step is taken by the
  current one, and the other paused ones run meanwhile; when it is done, all are paused again as DEBUGRUN-154 says. When
  another program stops first, the session stops there, that program is the current one, and nothing of the step is
  told. A program that is paused only when the user has let the session go on already runs on by itself (decision).
  **Running to a place** (DEBUGRUN-120) lets all run, and the place counts for every program; the first that comes to it
  is the current one, and the place is forgotten for all.
- **DEBUGRUN-156** (stage 3) — **Two programs that stop at the same moment** (observed: the session stops once for each;
  how is a decision). The first of which the debugger tells is the current one. The other waits, paused where it stands.
  The next Continue, step or run to a place lets nothing run, but makes the one that waits the current one, as if it had
  stopped now. So no stop is missed. A program that was only paused together with the others does not wait.
- **DEBUGRUN-157** (stage 3) — **Breakpoints and exceptions** (observed: one row for a breakpoint; decision for the rest).
  Every program is told every breakpoint and the exceptions to stop at, also one that is started later and every change
  meanwhile. A breakpoint counts as bound when it is bound in one program. Its hits in all programs are counted
  together for the user; its conditions, its hit count condition and the breakpoint that it waits for count in each
  program by itself.
- **DEBUGRUN-158** (stage 3) — **One program ends** by itself, breaks down with its debugger, is terminated or detached
  (observed): the others go on, paused or running as they are. The session ends with the last one, and `lastEnd` of
  `debug.session` is about that one.
- **DEBUGRUN-159** (stage 3) — **One cannot be started** (decision). When a program with the debugger cannot be started after
  the build has succeeded, a session with only some of the programs would mislead: the ones that were started with the
  debugger end, those that wait are not started, and the status bar says which program could not be started and why.
  Programs that were started without the debugger go on. **Stop Debugging** ends all debugged programs, also one whose
  debugger is still being started, and what waits of the profile is not started.
- **DEBUGRUN-160** (stage 3) — **Restart** ends the debugged programs and starts all of the profile anew that belong to the
  session, also one that has ended meanwhile (observed). A program without the debugger is started again only when its
  first copy has ended, so that there are never two (decision; the product starts a second copy). The same holds for one
  that was detached.
- **DEBUGRUN-161** (stage 3) — **Detach and terminate one program** (observed), whether it runs or is paused, without a
  question. A terminated one ends at once. A detached one runs on without the debugger, from its pause too; Rustide does not
  end it later. The debugger can refuse; the status bar says so then, and the program is debugged as before (decision). A
  console window that Rustide opened for it (DEBUGRUN-140) stays with it and closes with Rustide (DEBUGRUN-143).
  - **Detaching is not implemented yet** (decision, 2026-12-29). Tried with the debugger that Rustide ships: it says that it
    has let go of a program, but one that it has started itself ends then. Only one that it was attached to runs on. Rustide
    only starts programs, so a detached program would be dead while Rustide says that it runs on. The commands are
    therefore in the not-implemented red. Run by a key or an agent, they change nothing and say why: the debugger ends a program that it
    has started when it lets go of it. Detaching waits for attaching to a program (`debug.attach-to-process`), or for a
    debugger that can let go of one that it has started. What this requirement and others say of a detached program holds
    from then on.
- **DEBUGRUN-162** (stage 3) — **Output** has one text "Debug" for all (observed). What a program writes stands there as it
  comes, without a name. While a session has had two or more programs, each line that Rustide writes about one names its
  project, also the message of a breakpoint (BREAKPOINT-084; decision). Pieces of lines of two programs do not come into one line.
- **DEBUGRUN-163** (stage 3) — **The commands** (decision). Each takes the number of the process as `processId`, and fails
  when no debugged program has it.

  | Id | Label | Needs | What it does |
  |---|---|---|---|
  | `debug.choose-program` | Switch To Process | nothing, as Switch To Frame | makes the program the current one |
  | `debug.detach-program` | Detach Process | Run Programs | not implemented (DEBUGRUN-161) |
  | `debug.terminate-program` | Terminate Process | Run Programs | DEBUGRUN-161 |

- **DEBUGRUN-164** (stage 3) — **State `debug.programs`** (decision): `programs`, the debugged programs in the order of
  their start, empty without a session. Each has `startNumber`, `name` and `project` as `debug.session`, `path` (the file
  that was started), `state` (`starting`, `running` or `paused`), `isCurrent`, and, when known, `processId`, `processName`
  and, while paused, `pauseReason`. `hasUnseenStop` is there and true for one that waits as DEBUGRUN-156 says.
  - `debug.session` is about the current program, with the fields of DEBUGRUN-076. In a session of several, `pauseCount`
    grows also when another paused program becomes the current one. `how` of `lastEnd` can be `detached`.
  - In `debug.starts` the start of a detached program is `detached`.
- **DEBUGRUN-165** (stage 3) — **Continue while the current program runs** (decision, 2026-12-29). When "Break all processes
  when one process breaks" is off, or a debugger could not pause its program, the chosen program can run while another one is
  paused. Continue (F5) then lets every paused program run; the current one stays the current one. Start is called Continue
  then and does the same. A program that waits as DEBUGRUN-156 says is shown first. The steps, Run To Cursor and what else
  is of the current program stay disabled.
- **DEBUGRUN-166** (stage 3) — **Detach All and Terminate All** (labels observed; the rest is a decision, 2026-12-29), the rows
  of the menu Debug (DEBUGRUN-013), without a question. Both need Run Programs for an agent.
  - **Detach All** is not implemented yet, for the reason in DEBUGRUN-161: its row is there during a session, in the red.
    Once it is, it lets go of every program of the session as DEBUGRUN-161 says of one. The session ends with the last. A
    program whose debugger refuses stays debugged, and the status bar names it. While not every program of a start has been
    started, it is disabled and says so, because the debugger cannot let go of a program that it has not started.
  - **Terminate All** ends every program of the session at once. What a launch profile has not started yet is not started.
- **DEBUGRUN-167** (stage 3) — **The other look of the next statement** (observed; the words are ours). When a pause is shown whose
  program or thread is another one than that of the pause shown before it in the session, also after the choice of another
  program, the statement of DEBUGRUN-040 has a light brown fill in place of the yellow, and the arrow a small blue mark at its
  lower right (THEMEDARK-723). The tip of the arrow says that it is another program or thread. The first pause of a
  session, and the next pause in the same program and thread, have the ordinary look. While statements are not highlighted
  (OPTDEBUG-026) only the arrow differs. `debug.next-statement` has `isElsewhere`, true, for it.

- **DEBUGRUN-168** (stage 3) — **The boxes Process, Thread and Stack Frame** stand on the second row of the toolbar (MAINWIN-052)
  during a session, in this order (observed). They belong to the toolbar Debug (MENUBAR-054).
  - **Process** has the current program, the number of its process in brackets before the file name. Its list has the debugged
    programs in the order of their start (observed), with a check mark at the current one (decision). A choice does what
    DEBUGRUN-153 says.
  - **Stack Frame** has the method of the current call. Its list has the calls of the paused thread, the newest first, and a
    choice does what DEBUGRUN-112 says (decision).
  - **Thread** has the current thread: its number in brackets and its name, `[90944] Left Wing` (observed). A thread without
    a name has `<No Name>` in its place (observed), and until the debugger has told the threads, the number stands alone.
    - Its list opens below the box and is as wide as it, with rows of 19 px (observed). It has the threads of the current
      program in the order in which the debugger tells them, 1,000 at most (limit: decision).
    - The current thread has `> ` before its number. When that is not the thread in which the program stopped, the latter has
      `* `. A mark moves its row to the right; there is no column for it (observed).
    - The highlight begins at the current thread. Up and Down move it alone, Enter and a click choose, and Esc closes the
      list and changes nothing (observed but for Enter).
    - **A choice makes that thread the current one** until the program runs on: Stack Frame, Call Stack and everything about
      variables follow it. Its newest call with a source becomes the current call, whose file opens (observed). A step is
      then taken by the current thread (decision). The state `debug.session` goes on telling the pause: its `pauseCount` and
      its `pausedThread` stay (decision). While the calls of a thread are being listed, no other thread can be chosen.
    - `debug.choose-thread` chooses the thread with the number `thread`. The state `debug.threads` lists them: `id`, `name`
      when the thread has one, `isCurrent` and `isStopped`, the last for the thread in which the program stopped.
    - A name is a word of the program. An agent gets it with the permission of DEBUGRUN-082 alone; without it the state has
      `withheld` in place of the names, and the box and its rows have the numbers alone (decision).
  - While the current program runs, Thread and Stack Frame are empty and dimmed (observed). A list that is open then closes.
  - `debug.process-list`, `debug.thread-list` and `debug.stack-frame-list` open the lists and close them again. The row is the state
    `shell.second-toolbar`. An agent that may not be told of the current call (DEBUGRUN-117) gets no text for it.
  - **Three buttons** stand between Thread and Stack Frame (observed): one flags the current thread, one shows only flagged
    threads, and one shows only the threads of the current program. None of them does anything yet, so they are in the
    not-implemented red, and their tips name no shortcut (decision).
  - The box for lifecycle events is left out (decision).

### Settings and automation

- **DEBUGRUN-070** (stage 1) — The options of [../options/pages/debugging.md](../options/pages/debugging.md) that a
  stage can honor are part of it (AGENTS.md rule 57).
- **DEBUGRUN-071** (stage 1) — All commands work headless and through MCP (AGENTS.md rules 22, 61 and 62). An agent can
  wait for the next pause or the end of the session, with a limit of time.
- **DEBUGRUN-072** (stage 1) — **State**: stopped, starting, running or paused with the reason (step, breakpoint,
  exception, break, entry); process, threads, frames with document, line and statement; the exception with type and
  message. DEBUGRUN-076 says how the state `debug.session` tells the first of these.
- **DEBUGRUN-073** (stage 1) — **Permissions for agents**: starting, attaching, continuing, stepping and evaluating need
  **Run Programs** (BUILDBASE-054). Reading the state needs none. Stopping a session the user started also needs Run
  Programs (decision).
- **DEBUGRUN-074** (stage 1) — The debugger is reached only as AGENTS.md rule 27 says. What it cannot do is shown as not
  available, never as done (rule 30).
- **DEBUGRUN-075** (stage 1) — **The commands of a session, by their ids** (decision). A command that is not enabled
  fails, says in which state the session is, and changes nothing. Its message names the state by the word that
  `debug.session` has for it (`stopped`, `starting`, `running` or `paused`), and says nothing of a permission, which a
  person does not need. Each of the commands returns as soon as the debugger was asked; the state `debug.session`
  tells what came of it (DEBUGRUN-079).

  | Id | Label | Shortcut | Enabled | What it does |
  |---|---|---|---|---|
  | `debug.start` | Start; Continue while a session is paused | F5 | without a session: when Start Without Debugging is (STARTBAR-006); paused: yes; starting or running: no | without a session: builds and starts the startup item under the debugger, as STARTBAR-022 says step by step for a start without it, and returns the number of the start; paused: lets the program run on |
  | `debug.continue` | Continue | none of its own | paused | lets the program run on |
  | `debug.stop-debugging` | Stop Debugging | Shift+F5 | starting, running or paused, and while the debugger is being started (DEBUGRUN-085) | ends the program and the session at once (DEBUGRUN-022), or gives the start up (DEBUGRUN-085) |
  | `debug.break-all` | Break All | Ctrl+Alt+Break | running | pauses the program (DEBUGRUN-024) |
  | `debug.step-into` | Step Into | F11 | paused; without a session as `debug.start` | DEBUGRUN-030; without a session DEBUGRUN-021 |
  | `debug.step-over` | Step Over | F10 | paused; without a session as `debug.start` | DEBUGRUN-030; without a session DEBUGRUN-021 |
  | `debug.step-out` | Step Out | Shift+F11 | paused | DEBUGRUN-030 |

  `debug.start` and `debug.step-into` take `project`, the path of a project file of the solution, and then start that project
  instead of the startup item, which stays as it is. With it they always start something, so they fail while a session goes on
  (decision, 2026-12-29; SECTX-045).

- **DEBUGRUN-076** (stage 1) — **State `debug.session`** (decision; part of DEBUGRUN-072, whose threads, frames and
  exception come with the windows that show them). `state` is `stopped`, `starting`, `running` or `paused`. A session
  begins when its debugger has been started and has answered for the first time: it gets the program then (open
  question 6 for a debugger that cannot be started, open question 9 for the time until it has answered). It is
  `starting` until the debugger says that the program runs: it tells the program's process, or it has answered that
  nothing more is to be set before the program starts, whichever comes first. The state has
  these fields and no others:

  | When | Fields |
  |---|---|
  | no session, and none before | `state` |
  | no session, after one | `state`, `lastEnd` |
  | `starting` or `running` | `state`, `startNumber`, `project`, `name`, `pauseCount`, and once the debugger told them `processId` and `processName`; `isStandingStill`, which is true, only while the program runs in the words of the debugger and stands still (DEBUGRUN-130) |
  | `paused` | those of `running` without `isStandingStill`, and `pauseReason`, `pausedThread` when the debugger named the thread, `pauseText` when the debugger says more |

  `startNumber` is the number of the session's start in `debug.starts`, `project` the path of the project file that
  was started, and `name` the project's name. `pauseCount` says how often this session has paused so far: it is there
  from the start of the session, 0 until the first pause, and it keeps its count while the program runs on.
  `pauseReason` is one of `step`, `breakpoint`, `exception`, `break` (the user or an agent asked; the debugger calls
  this `pause`), `entry` (the first statement) and `unknown` (what the debugger said was too long to be read,
  DEBUGRUN-026). `pausedThread` is the debugger's number of the thread that paused.
  `lastEnd` tells how the last session ended, and is there only while there is no session: its `startNumber`; `how`,
  one of `exited` (the program ended by itself), `stopped` (Stop Debugging, in whatever state the session was) and
  `debuggerFailed` (DEBUGRUN-026); the `exitCode` only for `exited`, when the debugger told it; and the `reason`, as a
  sentence, only for `debuggerFailed`. No state says `running` or `paused` before the debugger said so (AGENTS.md
  rule 30): when the debugger refuses what a command asked, the state stays as it was. A debugger can say that the program runs and refuse the command
  all the same: the state is then the pause of before again, with the same `pauseReason`, `pausedThread` and `pauseCount`, and the calls are asked for
  anew. The refusal is told as any other, and the pause belongs again to the one it belonged to (DEBUGRUN-081). When the program has paused anew by
  then, that pause stays (decision, 2026-12-25). The debugger tells the exit code
  in its event that the program has exited. When it says that debugging is over without that event, the session ended
  as `exited` without an `exitCode`. An event that the program has exited which holds no exit code is no message of
  the protocol, which requires the code there (decision; DEBUGRUN-026).
- **DEBUGRUN-077** (stage 1) — **A start under the debugger in `debug.starts`** (STARTBAR-043): `withDebugger` is true.
  It is `starting` until the debugger says that the program runs, `running` while the session runs or is paused, and
  `ended` with the session, with the `exitCode` when the program ended by itself. When the debugger cannot be started
  or breaks down before the program runs, or the session is stopped before then, the start is `notStarted` with the
  reason. The `processId` is that of the debugged program.
- **DEBUGRUN-078** (stage 1) — **What an agent may do, command by command** (decision; says DEBUGRUN-073 for the ids of
  DEBUGRUN-075). `debug.start`, `debug.continue`, `debug.stop-debugging`, `debug.break-all`, `debug.step-into`,
  `debug.step-over` and `debug.step-out` each need Run Programs, and each names it from the moment it is registered.
  Stopping and pausing need it too, because they reach into a program that the user may be working in. Without the
  permission each of them is refused before anything happens: no build starts, no program and no debugger is
  started, a session that exists is in the same state as before, `debug.starts` has no new start, and the refusal
  names the permission (ADR 0006). The states `debug.session` and `debug.starts` are read without a permission.
  Nothing that an agent can run turns the permission on.
- **DEBUGRUN-080** (stage 1) — **No other solution during a session** (observed 2026-12-23: the product dims these
  commands; decision for the rest). While there is a session, every command that would put another solution in the
  place of the open one is not enabled: opening a project, solution or folder, the entries of the recent ones, and
  creating a new project as a new solution. Cloning a repository counts too as soon as it opens what it cloned; the
  start window may show, and its entries run these commands. Run all the same, by a person or an agent, with whatever arguments and
  permissions, each fails with a message that says that a program is being debugged; nothing is opened or created, the
  open solution stays open, and the session goes on as it was. Closing the solution asks (DEBUGRUN-028). So no command
  ends a session but those that say so, and an agent ends one only with Run Programs (DEBUGRUN-078).
- **DEBUGRUN-081** (stage 1) — **Where a debugger may lead** (decision, 2026-12-23). The path of a frame's source is a
  word of another program. Rustide opens it only when it is an ordinary file on this computer. A path that names a
  device, a pipe or a folder, a relative path, and a path on another computer, in every spelling of one, are not opened
  and not asked about: no file and no computer behind them is touched. The place then counts as one without a source
  file (DEBUGRUN-044), and the status bar says so.
  - **A solution on another computer** (decision, 2026-12-24). When the folder of the open solution is on another
    computer, a path that lies inside that folder by its name, with `.` and `..` resolved in the text, is opened as a
    local one would be. No other folder of that computer is.
  - **For an agent.** When an agent started the program or let it run on to this pause, in a session that no person
    started, opening the file counts as done by that agent (MCPOPTIONS-055): a file outside its folders or in a folder
    closed to agents (MCPOPTIONS-054, MCPOPTIONS-059) is not opened. The pause itself and the state `debug.session` are
    the same as without that. In a session that a person started, the file is opened for the person. In one that an agent
    started, whoever let the program run last counts: after a person's Continue or step it is opened for the person.
- **DEBUGRUN-082** (stage 1) — **What a program writes is sensitive** (decision, 2026-12-23; ADR 0006, point 6). The
  output "Debug" holds what the debugged program writes and the paths of its modules, which can hold secrets. An agent
  gets its text only while the permission **Read Program Output** (MCPOPTIONS-022), in the group of the permission Run
  Programs, is on; it is off by default. While it is off, no state, command result, search or copy gives an agent any of that text or its length;
  what it gets instead says that the text is withheld and names the permission. The one line that tells the end of a
  session (DEBUGRUN-026) is in `debug.session` without the permission. A person is never affected. Text of
  that output that a person's selection puts into a search box is withheld from an agent there as well, also as the last
  search, until the person types something else (decision, 2026-12-24). A changed form of it is not something else: a
  text of two or more characters stays withheld when its first or last character is that of the withheld one, or when it
  has three characters in a row in common with it, compared without regard to capitals. Every change
  is compared with the text that came from the output, not with the one just before, until the person has typed something
  else. After that a text is withheld again when it is, whatever its capitals, one that was withheld in a box before, so
  that Undo opens nothing. A search for anything else is an ordinary one and is remembered (decision, 2026-12-24).
  - **What comes back.** When a text that is withheld again in this way has no three characters in a row in common with
    the text from the output, such as the two letters that were left while the person deleted it, the next change of it
    is compared for three characters in a row only. A word that the person types letter by letter is then an ordinary
    one, although it begins like the withheld text (decision, 2026-12-24).
  - **How much is known.** Rustide knows the last 1,000 such texts, in memory only and until it ends, and of the texts
    that came from the output no more than 1 MiB together; the one used last is known in any case. A text that comes
    from the output stays known longer than its changed forms (decision, 2026-12-24).
  - **Two outputs.** A text that is known from two outputs, or is like the text of one and known from another, needs the
    permissions of both (decision, 2026-12-24).
  - **Copying.** An agent cannot copy or cut out of a box that holds such a text: the command is refused and names the
    permission. It cannot undo or redo in a box either while one of the steps there can bring such a text back, and is
    not told how many steps there are (decision, 2026-12-24).
  - **Changing.** An agent cannot change a box that holds such a text either: Delete, Paste, Cut and every other command
    that changes a text field are refused in the same words. In the boxes of Quick Find and of the window Find in Files an
    agent changes nothing even with the permission, whatever is in them: those boxes are the user's (QUICKFIND-044,
    FINDFILES-064). A person is refused nothing (decision, 2026-12-24).
  - **Why a command failed** is told to a person in full, also when the reason repeats some of such a text or tells
    something of the output. An agent gets the words that name the permission instead, and the status bar gives it
    nothing of the reason. A log has only that the command failed (decision, 2026-12-24).
  - **Whether the text is an expression** is not told to an agent. Where the status bar shows a person how many matches
    there are, or nothing because the text is no expression, an agent gets the words that name the permission in both
    cases. The buttons that search in the window Find in Files count as enabled for an agent unless something else than
    the text is wrong (decision, 2026-12-24).
  - **Incremental search** compares what is typed as the search boxes do. While its text is withheld, an agent does not
    learn whether it is found. A text that goes from the box of Quick Find to the window Find in Files is not compared
    with what the window showed before (decision, 2026-12-24).
  - **What a person moves on purpose** is open: text that a person copies from the output and pastes elsewhere, also into
    a search box, is treated like typed text, and so is the selection in a document that has the same words (decision).
  - **The permission switched off in another Rustide** counts here before the next state is read, as before the next
    command (MCPOPTIONS-044).
  - **Searches.** Such a text is never remembered among the earlier searches, in no state and in no settings file, so
    that nothing has to be withheld later. What a search found in a withheld output, that it found nothing and that it
    began again at the start, is withheld in the status bar and in every state, also after another output was chosen.
    Whether there are results is not told either: a command that goes to a result fails for an agent with the words that
    name the permission, whether the result exists or not, and whether such a command is enabled says nothing about them
    (decision, 2026-12-24).
  - **Why the program paused.** `pauseText` of `debug.session` can hold the message of an exception, which the program
    wrote. It is withheld in the same way; `pauseReason` is always told (decision, 2026-12-24).
- **DEBUGRUN-083** (stage 1) — **The reason of a failed session is one short line** (decision, 2026-12-23). The words of
  a debugger go into it with every line break (a carriage return with a line feed is one) and other control character
  replaced by a space, and are cut after 4,096 characters. This holds for the status bar, the output "Debug",
  `debug.session` and `debug.starts` alike. The words with which a debugger refuses a step, a pause or to go on are
  cleaned and cut in the same way wherever they are told, and so is every other word of a debugger that Rustide tells in
  one line: why it lists no frames, scopes or variables, what it says of a breakpoint, and the name of the process
  (decision, 2026-12-24).
- **DEBUGRUN-084** (stage 1) — The commands of DEBUGRUN-013 that are not implemented yet and will start, stop, pause or
  move a program name Run Programs from the moment they are registered (decision, 2026-12-23; ADR 0006).
- **DEBUGRUN-079** (stage 1) — **Waiting, for an agent** (decision, until open question 5 is answered): an agent waits
  for the next pause or the end of a session by reading `debug.session` again; a `pauseCount` that grew, or a `state`
  that changed, tells it. Rustide never holds a command back until the program pauses.

## Measurements

Sizes are screen pixels at 100%, measured on captures. Colors are in [../theme/dark.md](../theme/dark.md),
THEMEDARK-308 to THEMEDARK-312.

| Item | Value | How measured |
|---|---|---|
| Second toolbar row | 26 px tall; lists 200, 200 and 240 px wide | capture |
| Arrow in the margin | 14 × 13 px, in the 16 px margin left of the line numbers | capture |
| Fill of the next statement | the statement's text, 15 px tall | capture |
| Elapsed time | 18 px after the statement, 12 px text, #969696 | operator's capture, 2026-12-24 |
| Exception window | 414 × 110 px, 180 px with its settings open; its tip is 12 px, its left edge 11 px left of the round mark | capture |
| Exception window with the heading "Exception Thrown" | 373 × 176 px with its settings open | capture 2026-12-23-23-10-58.png |
| Rows of Exception Settings | 17 px, without lines between them; the box of a row is 12 px | operator's capture, 2026-12-24 |
| Rows of Call Stack | 17 px, separated by lines of 1 px | row pitch |
| Toolbar of Call Stack | search box 222 px wide, at the left | capture 2026-12-23-23-07-57.png |
| Column of the marks in Call Stack | 17 px wide | capture 2026-12-23-23-07-57.png |

## Edge cases

- **The source changed after the build**: the product asks for the right file (OPTDEBUG-001). In stage 1 Rustide says
  so and shows the file it has (decision), without a mark on the statement (OPTDEBUG-025).
- **Closing Rustide or the solution during a session** asks whether to stop it (inferred; DEBUGRUN-028).
- **Building during a session** is not possible; the commands are dimmed (inferred). One that is run all the same
  fails, says that a program is being debugged, and builds nothing (decision).
- **Several threads**: the frames shown are those of the thread that paused, until another one is chosen (DEBUGRUN-168).

## Out of scope

- Diagnostic tools, which have a spec of their own ([diagnostic-tools.md](diagnostic-tools.md)).
- Profiling, memory dumps, disassembly, registers and memory.
- Debugging on another computer or in a container.
- Parallel stacks and tasks.

## Open questions

The answers marked **Observed 2026-12-23** were seen in Visual Studio 2022 on Windows, in a window of 1920 × 1040 px
(maximized) at 100% display scale, dark theme, with a console program of our own for .NET 8 started with F5. The
arrangement of windows during the session was the operator's. The captures named are kept in
`plan/inspiration/observer-2026-12-23/`; the magenta parts of them were painted over before they were saved.

1. How do title, status bar and toolbar look while the program runs and is not paused? The console window was in
   front then, so it was not captured.
   **Observed 2026-12-23** (the program slept in a call of `Thread.Sleep`; capture 2026-12-23-23-06-53.png):
   - **Title** of the window: "Harbor (Running) - Program.cs - Microsoft Visual Studio", with the active document's
     name after the state. While paused it read "Harbor (Debugging) - Program.cs - ...". This matches the words that
     DEBUGRUN-002 infers. The box with the solution's name in the title bar showed "Harbor" alone in both.
   - **Status bar:** #861B2D over its whole height of 24 px, the same while running and while paused; its text said
     "Ready". This matches DEBUGRUN-002.
   - **Toolbar while running:** dimmed are New Project, the configuration and platform boxes, Continue with its arrow,
     Show Next Statement and the three steps. Enabled are Hot Reload, Break All, Stop Debugging and Restart. The start
     button already reads "Continue". Start Without Debugging is not there. While paused, Continue and the steps are
     enabled and Break All is dimmed (2026-12-23-23-07-05.png). This matches DEBUGRUN-010.
   - **Second row while running:** Process names the program ("[44340] Harbor.App.exe") and is enabled; Lifecycle Events,
     Thread and Stack Frame are dimmed, and the last two are empty.
2. What does the product show for a frame without a source?
   **Observed 2026-12-23**, with Break All while the program slept inside the framework:
   - **At the pause no page opens.** The product goes to the newest frame that has a source: Program.cs came forward
     with the green fill and the bent green arrow at the call of `Thread.Sleep`, and that frame was the current one
     (2026-12-23-23-07-05.png). *Differs from DEBUGRUN-024*, where a page says that there is no source, *and from
     DEBUGRUN-044*, where nothing is marked when the newest frame has no source file.
   - **Call Stack** showed one row "[External Code]", in the same white as the others, above the row of our own code, and
     no yellow arrow. A double click on that row only selected it (2026-12-23-23-07-42.png, 2026-12-23-23-07-54.png).
     Show External Code is a button that stays pressed: the row then gave way to the framework's frame
     `System.Private.CoreLib.dll!System.Threading.Thread.Sleep(int millisecondsTimeout)`, in gray, with the yellow arrow
     (2026-12-23-23-07-57.png). *Differs from DEBUGRUN-053* in the color of the row only.
   - **A double click on that frame** opened source that the product had made from the compiled code, in a tab
     "Thread.cs" with a padlock, the yellow arrow and fill at the closing brace of the method, and a bar above the text
     that says so, with a button "More Options..." and a cross (2026-12-23-23-08-11.png).
   - **"More Options..."** opened a page in a tab "No Symbols Loaded": a large heading that says that loading the symbols
     was skipped, one sentence with the module and the reason (the option for one's own code only), and three parts
     750 px wide that fold: "Options", open, with two rows, one to look for the symbol file by hand (button "Browse") and
     one to see the disassembly (button "View"); "Additional options" and "More information", both folded. Capture
     2026-12-23-23-08-23.png. What the page says for a module that cannot be turned back into source was not seen.
3. Is the exception window also shown for an exception the program handles later, and with which heading?
   **Observed 2026-12-23**, with `int.Parse("not a number")` in a `try` whose `catch` names the type:
   - **With the settings as they were** (the box of the type `System.FormatException` not checked in the window Exception
     Settings) the program did not pause and no window showed. The Output had one line in red with the type and the
     module that threw it (2026-12-23-23-09-56.png). This matches DEBUGRUN-063, whose report in Output was observed for
     an unhandled exception only.
   - **With that box checked** the program paused at the statement and the exception window showed with the heading
     "Exception Thrown", at the same place and with the same parts as for an unhandled one: the type in bold, the
     message in quotation marks, the links, and the part Exception Settings. That part was open here, with its first box
     checked. At the right of the heading there were four buttons: a clock with an arrow running back around it, a green
     triangle, the pin and the cross; DEBUGRUN-061 names the last two. What the first two do was not tried. The window
     was 373 × 176 px. Capture 2026-12-23-23-10-58.png.
   - **Step Over from there** went to the line of the `catch` (yellow fill and arrow, the round red mark after it), and the
     window showed again with the heading "Exception Caught" and one part more, between the message and the links: a frame
     that lists the call stack at which the exception was thrown first, with a link to our file. Capture
     2026-12-23-23-12-11.png. This was with the box unchecked again.
   - The exception came from the framework, so the mark at the statement was the green fill with the bent green arrow,
     followed by the round red mark, and not the yellow one (compare answer 2; DEBUGRUN-060 speaks of the next
     statement's mark for an exception that our own code throws).
4. Where does a console program get its console under the debugger (DEBUGRUN-005)? The pinned debugger starts the
   program itself, with its standard streams led to the debugger, so the program has no window and no keyboard.
   DEBUGRUN-006 says what Rustide does until this is answered. Ways that were looked at: starting the program in the
   console host and attaching the debugger to it afterwards, which misses breakpoints in what runs first; a debugger
   that can start the program in a console that the IDE gives it, which the pinned one cannot.
   *Answered (tried 2026-12-25 with the pinned debugger):* on Windows the program moves into the window by itself, before
   any of its own code runs (DEBUGRUN-144). On Linux and macOS it stays open, together with question 5 of
   [../build/start-toolbar.md](../build/start-toolbar.md).
5. How does an agent wait for the next pause or the end of a session with a limit of time (DEBUGRUN-071)? Nothing in
   Rustide lets an agent wait for a state to change yet; a build is followed by reading its state again, too.
   DEBUGRUN-079 says what an agent does until then.
6. Was there a session when the debugger could not be started? DEBUGRUN-026 counts that as breaking down, which ends
   a session and would leave a `lastEnd` (DEBUGRUN-076), while DEBUGRUN-077 says that the start is `notStarted`.
   Default, which Rustide follows: there was none. A session begins when its debugger has been started and has
   answered for the first time. When it cannot be started, or goes before it has answered, `debug.session` stays as
   it was, without a new `lastEnd`; the start is `notStarted` with the reason; and the user is told as DEBUGRUN-026
   says.
7. Should the Debug menu's first command row read "Start Debugging", as in the product, while the toolbar's button
   reads "Start"? *Answered (operator's captures, 2026-12-24):* yes (DEBUGRUN-013).
8. Should the Debug menu list the rows of what is out of scope here (profiling, dumps, diagnostic tools, memory,
   disassembly, registers)? Default: yes, in the not-implemented red, as DEBUGRUN-013 and DEBUGRUN-014 list them.
9. Can a start be given up while its debugger is being started and has not answered yet? *Answered (decision,
   2026-12-24):* yes, by Stop Debugging (DEBUGRUN-085). Until then the start is `starting` and no other start begins.
   Closing the solution or Rustide ends it as well (DEBUGRUN-028).
10. Is the Output source "Debug" emptied when a session begins (DEBUGRUN-025)? Default: no, the sessions follow
    each other in it.
    **Observed 2026-12-23:** It is emptied. In the second session its first line was the first module that this session
    loaded; nothing of the first session was left, neither its modules nor the lines about its threads. The end of it is
    in capture 2026-12-23-23-09-56.png. *Differs from the default here.* Whether it is emptied at the start of the build
    or of the program was not looked at.
11. What does the option "Highlight current statement and statements with breakpoints" (OPTDEBUG-001) change? The
    public documentation gives it the sentence of the option for whole lines, and the captures, taken with the option
    on, show the fill behind the statement only (DEBUGRUN-040). Default: Rustide has no such setting until this is
    answered, and marks the next statement always. A guess to decide on: without it there is no fill and the text
    keeps its colors, while the arrow in the margin stays.
    **Observed 2026-12-23:** The guess is right, and it holds for breakpoints too. With the option switched off (and on
    again afterwards) in a paused session, the yellow fill behind the next statement and the red fill behind the
    statement of a breakpoint went at once, and both texts had their usual colors again. The yellow arrow and the red
    dot stayed in the margin, and so did the round red mark of the exception, the time after the statement and the
    exception window. Captures 2026-12-23-23-12-11.png (on) and 2026-12-23-23-13-29.png (off). What it does to the
    green and gray fills of other frames was not looked at.
    *Decided (2026-12-24):* Rustide has the setting (OPTDEBUG-026).
12. Should opening another solution during a session ask as closing does (DEBUGRUN-028)? Default: no; the session
    ends with the solution that it belongs to.
    **Observed 2026-12-23**, what the product does: it does not come to that. While the program was paused, the rows
    "Project/Solution..." and "Folder..." of File > Open were dimmed; "Workspace..." and "File..." were not
    (2026-12-23-23-17-02.png). The lists of recent projects and the start window, which the menu still offers, were not
    opened. *Differs from the default here*, in which another solution can be opened and ends the session.
    File > Close Solution was enabled and asked first, in a small dialog of 247 × 132 px: the product's name as the
    title, a yellow warning triangle, one short question whether debugging is to be stopped, and the buttons Yes, which
    is the default, and No. No left the session as it was. Capture 2026-12-23-23-16-46.png. This matches DEBUGRUN-028,
    which has other words for the answers and says more.
    *Decided (2026-12-23):* neither of the two; no other solution is opened during a session (DEBUGRUN-080).
13. Which keys do Quick Watch... (DEBUGRUN-013) and the ten windows of DEBUGRUN-014 get whose captured shortcuts
    begin with Ctrl+D (Breakpoints, Parallel Stacks, Autos, Locals, Immediate, Call Stack, Threads, Modules, Processes,
    Registers)? In Rustide Ctrl+D by itself is Duplicate (EDITOR-106, with Ctrl+E, V as the shortcut that the menu
    shows, MENUBAR-029). A key that is a whole shortcut and also begins a longer one cannot do both at once: either it
    waits for the next key, and Duplicate comes late, or it acts, and the longer shortcut is never reached. The
    captures show Ctrl+E, V for Duplicate, so in the product that was captured Ctrl+D seems to begin shortcuts only,
    as Ctrl+B does (BUILD-002). *Decided (operator, 2026-12-24):* Ctrl+D begins shortcuts only. The eleven commands get
    their captured keys, and Duplicate keeps Ctrl+E, V only (EDITOR-106, MENUBAR-029).
    **Observed 2026-12-23**, what the product does (which keys Rustide gives is a decision): in the operator's keyboard
    profile Ctrl+D only begins a shortcut. Pressed in the editor during a paused session it changed nothing in the text;
    the text "Ready" of the status bar went away (2026-12-23-23-11-43.png). L pressed 1.5 s later opened Locals and gave
    it the focus (2026-12-23-23-11-49.png). This confirms the reading above that Ctrl+D is not Duplicate there.
14. What does New Profile ▸ in the Debug menu hold (DEBUGRUN-013)? Default: the row is there, red and without rows, until a
    capture shows the submenu.
    **Observed 2026-12-29**: the submenu has the rows of the box beside the start button: the launch profiles, the one
    in use with a check mark, a line, and the projects that can be started (2026-12-29-13-00-08.png). The row of the
    menu Debug has the name of the profile in use, here "New Profile", which is the name of the first profile and no
    command.
15. Two differences between DEBUGRUN-013 and the operator's captures of 2026-12-24: Step Over is enabled there without a
    session, while DEBUGRUN-075 enabled it only while the program is paused; and the row of the debug properties, which
    was observed on 2026-12-19, is in neither capture. *Decided (2026-12-24):* Step Over follows the capture and starts
    debugging as Step Into does (DEBUGRUN-021, DEBUGRUN-075); the row of the debug properties stays.
16. What does the Call Stack show and do beyond DEBUGRUN-050 to 053: a single click, Enter, the focus, the other windows, the
    context menu, and the time while the program runs?
    **Observed 2026-12-25**, paused at a breakpoint in a method that the main method had called:
    - **A single click** on a frame only selects its row (2026-12-25-03-18-29.png). **Enter** on the selected row makes it
      the current frame as the double click does (2026-12-25-03-18-31.png). Both confirm DEBUGRUN-052.
    - **Then** the call has the green fill and the bent green arrow, in the editor's margin and at the frame's row; the
      caret is at the start of that statement and **the keyboard focus goes to the editor**. The yellow fill and arrow stay
      at the statement of the newest frame, and in the margin and in the list the yellow arrow stands on the red dot of
      the breakpoint. *Not in DEBUGRUN-052:* the focus.
    - **Locals and Watch** show the values of the chosen frame (2026-12-25-03-18-33.png, 2026-12-25-03-18-35.png), and so
      does the box Stack Frame of the toolbar. This confirms what DEBUGRUN-052 only inferred.
    - **While the program runs** the list is empty, its column headings and View all Threads are dimmed, Show External Code
      and the search box are not (2026-12-25-03-19-00.png). This confirms DEBUGRUN-055.
    - **Context menu** (2026-12-25-03-18-40.png; "—" marks a separator): Copy (Ctrl+C), Copy With Source Paths, Select All
      (Ctrl+A) — Switch To Frame, Go To Source Code, Go To Disassembly (Ctrl+K, G), Go To Module, Run To Cursor (Ctrl+F10),
      Force Run To Cursor, Unwind Exception to This Frame (the last three dimmed on the newest frame) — Breakpoint ▸ —
      Hexadecimal Display, Show External Code, Show Frame Status, Include Calls To/From Other Threads (checked) — Show
      Module Names, Show Parameter Types, Show Parameter Names (all checked), Show Parameter Values, Show Line Numbers
      and Show Byte Offsets (both checked). **Decided 2026-12-25:** Rustide's menu has Copy, Select All, Switch To
      Frame and Show External Code, with a separator before each of the last two; the others are left out.
17. How does a session look in which several programs are debugged (REFS-046)?
    **Observed 2026-12-29**, with a profile of three console programs: North and South with "Start", West with "Start
    without debugging".
    - **Order:** the programs started in the order of the table, one after the other, the one without the debugger in
      its place among them.
    - **Toolbar:** one start button, dimmed with "Continue", and one each of Break All, Stop and Restart for all. The
      box Process shows the program that was started first, as its process number in brackets and its file name; its
      list has the debugged programs in the order of their start and **not** the one without the debugger
      (2026-12-29-12-58-17.png). While all run, the boxes Thread and Stack Frame are empty and dimmed.
    - **Status bar** in the color of a session, with the ordinary text; no program is named there or in the title bar.
    - **Output** has one text "Debug" for all, with the lines of the programs mixed as they come. The lines about loaded
      modules begin with the program's file name; what a program writes as debug text stands there without any name
      (2026-12-29-12-58-21.png, 2026-12-29-12-58-31.png).
    - **The menu Debug** has "Detach All" and "Terminate All" (2026-12-29-12-58-44.png).
    - **The window Processes** (Debug > Windows) has a row for each debugged program, with the columns Name, ID, Path,
      Title, State, Debugging and two about the connection; State says "Running". Three buttons stand above the list.
    - **Choosing another program in the box Process while all run** changes only the box
      (2026-12-29-12-58-59.png).
18. What does the window Diagnostic Tools show with several debugged programs?
    **Observed 2026-12-29:** only the program that was started first, also after another one was chosen in the box
    Process. From that choice on, and also from the first stop in another program on, a yellow-brown bar above the
    window's toolbar says so and names the program with its number; it has a cross (2026-12-29-12-58-59.png). *Differs
    from the edge case "Several programs in one session" of `diagnostic-tools.md`*, where the data follows the box
    Process.
19. What changes when another program is chosen while the session is paused?
    **Observed 2026-12-29:**
    - **In the box Process** the choice makes that program the current one: Thread and Stack Frame, Call Stack, Locals,
      Autos and the Immediate window are of it, and **its place in the source is opened**, the file too when it was not
      open. A program that was stopped in the middle of a call of the framework shows the nearest frame with source,
      with the bent arrow in the Call Stack and "[External Code]" above it (2026-12-29-13-01-43.png,
      2026-12-29-13-01-50.png).
    - **In the window Processes** a double click on a row does the same; a single click only selects the row. A white
      arrow with an empty middle at the left of a row marks the current program (2026-12-29-13-04-47.png,
      2026-12-29-13-04-52.png).
    - **Thread** lists the threads of the current program only (2026-12-29-13-01-26.png). The window Threads has those
      of all programs, grouped by the process number with the count of threads (2026-12-29-13-04-32.png).
    - The Call Stack shows one program's stack and names no program, except in the module name of its frames.
20. What do the commands do that let a program run, when several are paused?
    **Observed 2026-12-29:**
    - **Continue** lets all programs run.
    - **Step Over** lets all programs run until the step of the current one is done, and then all are paused again. When
      another program comes to a breakpoint in the meantime, the session stops there and that program becomes the
      current one: a step at the end of a method in North ended at the breakpoint in South, and the next Step Over
      stepped in South (2026-12-29-13-06-36.png, 2026-12-29-13-06-39.png, 2026-12-29-13-06-43.png). The interrupted step
      may still be carried out: after such a step in South, and with the breakpoint removed, Continue stopped again
      where that step ended, once (2026-12-29-13-07-26.png). In North the interrupted step was not seen again.
    - **Run To Cursor** in South's source while North was the current program let all run, and stopped with South as the
      current program at that line (2026-12-29-13-08-19.png, 2026-12-29-13-08-26.png).
    - **Break All** pauses all programs. The current one is then the program that was started first, also when the other
      one was chosen in the box Process while they ran (tried twice; 2026-12-29-13-08-11.png, 2026-12-29-13-08-16.png).
21. What ends, and what goes on, when one of several programs ends or the session is stopped?
    **Observed 2026-12-29:**
    - **One program ends by itself:** the session goes on with the other. Output has the line about the end with the
      program's number, file name and exit code, and the row in the window Processes goes away (2026-12-29-13-09-02.png,
      2026-12-29-13-09-11.png). The box Process still showed the ended program at first and the remaining one some
      seconds later.
    - **Stop Debugging** ends the debugged programs. The program that was started without the debugger **goes on
      running**.
    - **Restart**, also after one of the two had ended, starts the whole profile anew: both debugged programs, and one
      more copy of the program without the debugger, while the copy of the first start went on running.
    - **Detach or terminate one program:** in the window Processes, by the first two buttons of its toolbar ("Detach
      Process", "Terminate Process") for the selected row, or in the menu of the row: Copy, Select All — Detach Process,
      Terminate Process — Detach when debugging stopped — Attach to Process... (2026-12-29-13-00-12.png,
      2026-12-29-13-10-58.png, 2026-12-29-13-11-00.png). South, detached, went on running, the session stayed with
      North, and Stop then ended North only (2026-12-29-13-11-08.png). North, terminated while both were paused, ended
      at once and without a question; South stayed paused (2026-12-29-13-25-00.png).
22. What does an exception in one of several programs do to the others?
    **Observed 2026-12-29**, with South throwing an exception that nothing catches:
    - **All debugged programs are paused**, and South becomes the current one, with the yellow statement, the red mark
      behind it and the box about the exception (2026-12-29-13-12-51.png). The box does not say in which program it
      happened.
    - **Choosing North** hides mark and box and shows where North stands; choosing South again shows both again
      (2026-12-29-13-13-05.png, 2026-12-29-13-13-11.png).
    - **Continue** lets South end from its exception, and North goes on in the session (2026-12-29-13-13-20.png,
      2026-12-29-13-13-24.png).
23. How is a profile built and started without the debugger, and what do code changes do in such a session (REFS-046)?
    **Observed 2026-12-29:**
    - **A failed build starts none of the programs**, with no question asked: with an error in the library, and also
      with an error in South alone, while North and West could be built. The Error List comes into view
      (2026-12-29-13-16-39.png, 2026-12-29-13-17-31.png). This confirms the decision in REFS-046. Whether a question
      appears elsewhere may depend on the operator's options.
    - **Start Without Debugging** (Ctrl+F5) starts all programs of the profile in their order, all without the debugger.
      There is no session: the toolbar and the status bar stay as they are (2026-12-29-13-18-38.png).
    - **Apply Code Changes** is one button with a flame for the whole session. The text "Hot Reload" of the Output window
      has a line for the start of each program, with its project's name, also for the one without the debugger. After a
      change in the library it had red lines under the name of West, about directives in generated files, and then one
      line, without a name, that the changes were applied (2026-12-29-13-14-51.png, 2026-12-29-13-15-10.png). Whether
      each program ran the new code was not checked.
24. How do the boxes Thread and Stack Frame of the toolbar look when open, and what are the buttons beside them
    (DEBUGRUN-011, DEBUGRUN-168)?
    **Observed 2026-12-29** (dark theme, 100%; captures in `plan/inspiration/observer-2026-12-29/`), with a program
    paused in its main thread and three threads of its own, two of them with names:
    - **The list of threads** opens directly below its box, as wide as it, 200 px, with rows of 19 px in the order in
      which the program reported them, it seems, neither by number nor by name. All managed threads are in it, also
      those of the runtime, 13 here (2026-12-29-18-18-45.png).
    - **A row** has the number in brackets and the name: "[90944] Left Wing". One without a name has `<No Name>` in its
      place. The box shows the current thread in the same way.
    - **Marks:** the current thread has ">" before its number. When another one is chosen, that one has it, and the
      thread in which the program stopped has "*" (2026-12-29-18-19-23.png). The rows are moved to the right by the
      mark; it has no column of its own.
    - **Choosing a thread** makes it the current one: the box Stack Frame has its first call with source, the file of
      that call opens and the editor shows it (2026-12-29-18-19-21.png). Esc closes the list and changes nothing.
    - **Stack Frame:** the box has the name of the method with its namespace and type only. The rows of its list say
      more: the file of the program, "!", the full name with the types and names of the parameters, and the line, as in
      the window Call Stack; the calls without source are one row for code from outside. The list is as wide as its
      longest row and may be wider than the box (2026-12-29-18-19-25.png).
    - **There are three buttons** between the two boxes, not two. A flag: marks the current thread or takes the mark
      away; it gets a frame while the thread is marked (Ctrl+8, 2026-12-29-18-18-50.png, 2026-12-29-18-18-52.png). Two
      flags: shows only marked threads (Ctrl+9); it is dimmed until a thread is marked, and has a frame while it is on;
      the list of threads then has the marked ones alone (2026-12-29-18-18-54.png, 2026-12-29-18-19-09.png). The third
      is for showing the current program only; it was dimmed with one program (2026-12-29-18-18-56.png).
    - A marked thread has no sign of it in the list of the box (2026-12-29-18-18-57.png).
    - Moving in the open list with Down moved only the frame; Enter was not tried.
