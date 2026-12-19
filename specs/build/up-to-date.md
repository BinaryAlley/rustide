# Projects without changes are not built

Observed in: not operated for this spec; the operator compared the product with Rustide on their own solution
Observer: agent session, 2026-12-19
Sources: https://github.com/dotnet/project-system/blob/main/docs/up-to-date-check.md and build-acceleration.md beside it
(documentation of an MIT-licensed project; only the documentation was read, not the code);
https://learn.microsoft.com/en-us/visualstudio/msbuild/incremental-builds;
https://learn.microsoft.com/en-us/visualstudio/msbuild/customize-by-directory;
https://learn.microsoft.com/en-us/dotnet/core/compatibility/sdk/8.0/source-link;
https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-restore

## Summary

Asking MSBuild whether a project has something to do takes a moment for every project, even if the answer is no. So
Rustide looks first whether anything changed since the last successful build, and does not start the projects for which
that is not so. A second build of an unchanged solution then ends almost at once (operator, 2026-12-19: in the product
it does, in Rustide it did not). This spec is the detail of BUILD-012. What a build does otherwise is in
[building.md](building.md).

Stages and marks of sources are those of [shared-behavior.md](shared-behavior.md). Everything here belongs to stage 1
(operator, 2026-12-19) and is a **decision**, unless marked otherwise. What it says about Rebuild, Clean, building one
project and choosing a configuration comes with those commands.

## Words

- **Record**: what Rustide wrote down about a project after its last good build: which files it read and wrote, and how
  they looked then.
- **In doubt**: it is not certain that nothing changed.
- **Up to date**: proven to have nothing to do, and so not started. "Skipped" keeps its meaning of BUILD-017 and
  BUILD-018.

## Requirements

### The rule above all others

- **UPTODATE-001** — **Leaving out a project that had something to do is the worst error**: the user then runs old code
  and looks for a mistake that is not there. Building one for nothing costs only time, since MSBuild looks again itself
  and compiles nothing. So a project counts as up to date **only if everything that this spec lists is proven to be
  unchanged**. In any doubt it is started (public documentation: the product follows the same principle).
- **UPTODATE-002** — **Rustide compares with its record, not times with each other.** A file is unchanged if its size
  and its time of last change are exactly those in the record. Another size means: changed. If only the time is another
  one, newer or older, the content decides (UPTODATE-006). The product mainly asks whether an input is newer than the outputs (public documentation); that misses a file
  replaced by an older one, and depends on clocks.
- **UPTODATE-005** — **An older file that came back.** MSBuild compiles nothing when an output is as old as the input
  or newer (public documentation). So if a source file is replaced by an older one, starting the project would not be
  enough: nothing would be compiled, and the record would call the old code good from then on. If a file that the
  project reads is different, the project is therefore built from scratch, as by Rebuild, but only that one, unless the
  file is later than every output that the project wrote itself, wherever it wrote it. For this the void record of
  UPTODATE-011 is kept, marked as void: it proves nothing, but still tells which files are different. When nothing tells
  what was compiled last, because Rustide's own build of the project ended without a report, for example in a crash, it
  is built from scratch too. After a build by another program UPTODATE-060 holds instead.
  What cleaning leaves behind of the project's outputs is deleted before such a build, but only files that meet all of
  this: Rustide's record names them as written by this project, they are in its output or intermediate folder, no link
  leads there, and no project reads them as a source. Rustide itself
  deletes nothing else; what MSBuild's own cleaning deletes is as in a terminal. If such a file cannot be deleted, for
  example because a running program holds it, the project fails with an error that names the file, since the old file
  would otherwise count as the new one.
- **UPTODATE-006** — **The content decides when the time does not** (idea of the operator, 2026-12-19). For every file a
  project reads, except those of the SDK and of packages, the record also holds a checksum of the content. If size and
  checksum are the same, the file is unchanged, whatever its time says, and the record takes over the new time. So
  saving a file without a change, or going to another branch and back, builds nothing.
  - The checksum covers the **whole file, never samples** of it: one changed letter between two samples would go
    unnoticed (UPTODATE-001). It is of a kind with which two different contents practically never agree, with at least
    128 bits.
  - It is compared only when the time differs, and in the cases of UPTODATE-013, because reading every file at every
    build takes longer than asking for its size and time (measured, 2026-12-19, 1,024 source files, already in the
    system's memory: 0.20 against 0.08 seconds).
  - It belongs to the state that UPTODATE-012 means: if the file's size or time is another one after it was read, the
    checksum is worthless.
  - Files that the project writes have none; for them another time means: changed.
- **UPTODATE-003** — **Only the disk decides.** What file watchers reported, what is in memory and what Rustide did
  itself may make the check faster by naming what has changed. They never prove that something has not.
- **UPTODATE-004** — **Without a record a project is started.** That holds however new its outputs look (public
  documentation: the product does this too, since a file removed earlier would leave no trace).

### The record

- **UPTODATE-010** — **When it is written**: after a project has been built successfully, with or without warnings, and
  also after MSBuild was started for it and found nothing to do (BUILDBASE-058). Rebuild writes it too.
- **UPTODATE-011** — **When it is void**: it is marked so before the project is started, by Rebuild and by Clean. So after
  a failure, a cancelled build, a crash or a power cut there is none, and the project is started next time, as are those
  that were not reached because of it. After a failure or a cancelled build the void record also tells what the project
  read and wrote until then, as far as it is known.
- **UPTODATE-012** — **How files are taken in.** The state of what a project reads is taken before the project is
  started, that of what it writes after it ended. If something it read looks different at the end, it was changed while
  the build ran; then no record is written. The next build is right at the latest then. What the evaluation of the
  project names is known before the start. What shows up only during the build, as in the first one, is taken at the end
  and counts only if it was certainly not touched since the start; otherwise there is no record until the next build.
  Certain are a file of the SDK or of a package, a file that this build wrote itself, and one whose size and time are
  exactly those in the project's last record, also if that is void. The checksum of UPTODATE-006 does not help here: a
  file that was changed during the build and changed back has the right content at the end, and another one was compiled.
  When only this keeps a record from being written after a good build, the void record gets the states just taken, so
  that the next build can be certain. A file that may have been changed while the build ran is marked in it as
  uncertain, and counts as different next time (UPTODATE-005); otherwise the next build would join the new file to the
  old result.
  The states of what the evaluation, the choice of the SDK and the restore read are taken before each of these begins,
  not only before the project is started. So a `Directory.Packages.props` that is saved while a build runs is never
  joined to the packages of the version before.
  The same holds for a file that the last record names and the project no longer reads, whether it was deleted or only
  taken out of the project file, and for an old file that was added by name: the project is built from scratch the next
  time, since its output may still hold what is gone. Files of packages, of the SDK and of the repository, and files the
  project generates itself, do not count here.
- **UPTODATE-013** — **Files changed just before.** File systems keep times only to a certain precision, up to two
  seconds. For a file that was changed less than two seconds before its state was taken, the record also holds a
  checksum of the content, and the check compares that too. Files that the build saved itself (BUILD-020) are often
  among them. The same is done for a file whose time lies in the future, and for one whose time is before 1990, which
  archives and some tools give to all files.
- **UPTODATE-014** — **One for each way of building**: project, configuration, platform, and every other setting that
  Rustide gives to MSBuild. Building Release does not void the record for Debug. If both write the same file, the
  outputs no longer match the record, and the project is started. A value that Rustide makes anew for every build and
  that does not change the result, such as the name under which a build finds its compiler server, is not a setting in
  this sense; the host's README lists them with the reason.
- **UPTODATE-015** — **Where it is kept**: in the hidden folder `.rt` beside the solution (operator, 2026-12-19;
  SOLSTATE-001), so that it survives closing the solution and restarting Rustide. Everything in it can be made again, so
  deleting it costs one slower build and nothing else. It is believed only if this user's Rustide on this computer wrote
  it (SOLSTATE-005): a solution from elsewhere must not be able to claim that it is up to date. A record that is damaged, incomplete, from
  another version of Rustide, or for a solution at another path counts as none.

### What a project reads

- **UPTODATE-020** — The check covers all of this:

  | What | For example | Note |
  |---|---|---|
  | the project file and everything it imports | `Directory.Build.props`, `Directory.Build.targets`, `Directory.Packages.props`, files from packages and from the SDK, the project's user file | at every level of imports |
  | places where such a file would be found if it existed | `Directory.Build.props` in a folder nearer to the project | that nothing is there is part of the record; so are `Directory.Build.rsp`, `global.json`, NuGet's configuration files and `.editorconfig` in all folders above |
  | source files | `.cs`, `.vb`, `.fs`, `.razor`, `.resx` | also linked ones from outside the project's folder |
  | every other file named by the project's items that a build step uses | embedded resources, additional files, `.editorconfig` and other analyzer settings, analyzers and source generators | any kind of item, also kinds that are not known, except as below |
  | files named by settings | icon, manifest, key file, rule set | every property whose value is the path of a file that exists, except outputs |
  | libraries it refers to | from packages, from a path, from other projects | UPTODATE-050 |
  | files it copies to its output | items with "copy always" or "copy if newer" | each with its copy, UPTODATE-030 |
  | files that a step of the project's own declares | `Inputs` and `Outputs` of a target | of any kind, so also those of UPTODATE-021 |
  | files the project names for this check itself | the items `UpToDateCheckInput`, `UpToDateCheckOutput`, `UpToDateCheckBuilt` | public documentation; honored as documented. With sets, each file still has to match the record |
  | the .NET SDK and its workloads | another SDK was installed, or `global.json` chooses another | path and version; also which versions are installed, if the choice depends on it |
  | environment variables | `Version`, `CI` | MSBuild turns them into properties. All that the build gets count, except those that only name the window or session Rustide was started from; that list is in the host's README. One of these counts too when a project asks for it |
  | the commit that is checked out | `1.0.0+4f2a91c` in the assembly's version | with the .NET SDK 8 and later every project takes it in by default (public documentation). It does not count for a project that has switched this off or is in no repository. The address of the repository's server counts with it, since it goes into the symbols |

- **UPTODATE-021** — **Not covered**: items of the kind `None` that are not copied and that no step reads, such as a
  readme (public documentation: the product leaves them out too). Changing one starts nothing. Items of the kind
  `Content` count even when they are not copied, because web projects write lists of them. An item of a kind that nobody
  knows counts as well.
- **UPTODATE-023** — **The items for this check** (`UpToDateCheckInput` and the others) count with every `Kind`. A project
  that changes the targets in which they are collected is in doubt.
- **UPTODATE-022** — **Files added and removed** (public documentation: the product compares the set of items too). The
  record holds which files matched the project's patterns, such as all `.cs` files below its folder. A file more or less
  means: changed, also if all times are old, for example after a file was moved there or restored from the recycle bin.
  This needs looking into the folders, not only at the known files. It holds for imports with a pattern too, such as
  `rules\*.props`.

### What a project writes

- **UPTODATE-030** — All files it wrote are in the record: the assembly, its symbols and documentation, the reference
  assembly, the program file, the runtime's settings files, everything copied, including the libraries of other projects
  and of packages, and in the intermediate folder the compiled assembly and the files that steer the next build.
- **UPTODATE-031** — If one is **missing or different**, the project is started. That is so after `dotnet clean`, after
  `bin` or `obj` was deleted, and after another program wrote there.
- **UPTODATE-032** — **A program that changes its own copied files** when it runs, such as a database in the output
  folder, makes the project be started once. MSBuild then decides what to copy, and the record gets the new state, so it
  is not started again without a reason.

### Packages

- **UPTODATE-040** — **The restore before a build** (BUILD-023) **is left out only if it is proven to have nothing to
  do, for all projects of the build together.** For every project:
  - its record, and the project files and imports in it, are valid;
  - `global.json`, all NuGet configuration files, the lock file and the files with central versions are unchanged;
  - the last restore succeeded, and the files it wrote in the intermediate folder are unchanged;
  - the folder of every package that these files name is there and the package in it is complete, and so is every file
    of a package that the records name, so that emptying the package folder is noticed, in part too;
  - no version is a floating one, such as `1.*`, whose newest match may be another one today.
- **UPTODATE-041** — If one point fails for one project, the restore runs for all, as before. The projects are checked
  after it, with what it wrote. If it changed nothing for a project, that project can still be up to date; a floating
  version alone therefore costs only the restore.
- **UPTODATE-043** — A range such as `[1.0, 2.0)` counts as a fixed version, as the last restore chose it. That a server
  has a lower fitting version meanwhile is noticed at the next restore.
- **UPTODATE-042** — Packages are never looked up on a server only to find out whether something is up to date.

### Other projects

- **UPTODATE-050** — A project is decided **only after all projects it needs are**, directly or through others
  (BUILD-016). It reads from them: their project files with imports, the libraries it refers to, their reference
  assemblies, and what it copies from them. All that is in its record.
- **UPTODATE-051** — So if a needed project was built, those that need it are started if one of these files is different
  now.
  - If it was compiled but looks the same from outside, its reference assembly is the same, but its library is not.
    Those that copy it are started, and MSBuild only copies (public documentation for the idea of reference assemblies).
  - If MSBuild was started and wrote nothing, nothing is different, and those above it can be up to date.
- **UPTODATE-052** — A project that needs one that **failed** or was skipped is not decided at all; BUILD-017 holds.
- **UPTODATE-053** — Building one project (BUILD-015) checks it and those it needs in the same way. **Rebuild and
  Clean** ask nothing and do their work.

### Other programs, the terminal, clocks

- **UPTODATE-060** — **A build in a terminal** or in another program: if it wrote something, the outputs do not match
  the record, and the next build in Rustide starts MSBuild once, which finds nothing to do, and writes a new record.
  It is started normally and not from scratch (UPTODATE-005), since a terminal is used beside Rustide every day, and it
  would cost minutes each time. Rustide then believes MSBuild, as in the first build of UPTODATE-063, and the limit
  named there holds.
- **UPTODATE-064** — **Two Rustides building the same solution at once**: a record is written only by the one that marked
  it as void last. If another one did so meanwhile, there is none until the next build.
- **UPTODATE-061** — **Changes while the check runs** are like changes during a build: they count for the next one, and
  UPTODATE-012 makes sure that it notices them.
- **UPTODATE-062** — **Clocks** do not matter, since only equality counts (UPTODATE-002). A time in the future, a
  computer whose clock was set back, a change to summer time, files from an archive or another computer: a file is the
  same or it is not. The time zone does not count either.
- **UPTODATE-063** — **What cannot be noticed**: a file whose content was changed while its size and time were set back
  on purpose, and two files of the same size and time that exchanged their names. MSBuild does not notice it either.
  Nor can an older file be noticed that came back before Rustide had any record of the project, for example while it
  was only built in a terminal, or after the record was damaged or had an older format: the first build in Rustide then
  believes MSBuild, as every other program does. Building every solution from scratch when it is first opened would
  cost minutes for something that is rare. Rebuild helps. The same holds for
  - a file that a tool opens without saying so: a source generator or an analyzer that reads on its own, or a step that
    reads more than its `Inputs` name;
  - an SDK whose files were changed without a new version;
  - a build in a terminal that runs at the same time as one in Rustide, or an older file that came back just before one;
  - an output that a step writes outside the project's output and intermediate folders, if cleaning leaves it and the file
    it was made from is older;
  - a power cut right after a build, which can leave an output with the right size and time but damaged content;
  - Git's own settings and `.gitignore`, which can decide which sources are put into the symbols, but not what the
    program does.

  The manual names these limits, with Rebuild as the remedy.

### Generated files and steps of one's own

- **UPTODATE-070** — **Files that the build generates** in the intermediate folder belong to what it writes. They do not
  count as added files.
- **UPTODATE-071** — **A build that generates files among the sources**: they are read and written in the same build, so
  UPTODATE-012 prevents a record at first. If the next build writes nothing new, there is one. If every build writes
  them anew, the project is started every time, as it must be.
- **UPTODATE-072** — **Steps of the project's own.** If the last build of a project ran a step that does not say what it
  reads and writes (a target without `Inputs` and `Outputs` that runs a program or a task which Rustide does not know to
  be harmless), nobody can prove that it has nothing to do. Such a project is always started, unless it names its files
  with the items for this check (UPTODATE-020). **This differs from the product**, which leaves such a step out when the
  files it knows are unchanged (inferred from the public documentation, which asks authors to name the files of such
  builds).
- **UPTODATE-074** — **Packages are treated like the project's own files** in UPTODATE-072 and UPTODATE-073. Some work out
  the version from Git's tags, for example, which a check of files does not see. So that ordinary projects do not become
  doubtful through common packages, the host has a list of packages whose steps were examined and are harmless, each with
  the versions it holds for and the reason. A package that is not on it and has such a step makes the project doubtful.
- **UPTODATE-073** — **Project files that ask for more than files**: the time, a random number, a new identifier, the
  registry, or the content of a file or folder, with a function in the project or an import that belongs to the
  solution. They count as in doubt, always. Asking whether a file exists does not, if its path is known; the answer is
  then part of the record. Imports from the SDK are known and checked with it.

### Always in doubt

- **UPTODATE-080** — A project is started, without further looking, if
  - it has no valid record (UPTODATE-004, UPTODATE-011, UPTODATE-015);
  - it is of a kind for which this check is not built: at first everything but C#, Visual Basic and F# projects in the
    SDK's format;
  - it switches the check off with the property `DisableFastUpToDateCheck` (public documentation);
  - UPTODATE-072 or UPTODATE-073 applies;
  - a file or folder cannot be read, or an answer takes longer than 5 seconds, for example from a network drive;
  - anything goes wrong in the check itself (public documentation: so does the product).
- **UPTODATE-081** — Nothing on this list is an error for the user. The build goes on as it did before there was a
  check.

### What the user sees

- **UPTODATE-090** — **Output**: a project found up to date has the line of BUILD-045, with the same words whether
  Rustide or MSBuild found it out. If nothing at all is started, the output holds the first line, one line per project,
  and the last line with the counts.
- **UPTODATE-091** — **Status bar**: the texts of BUILD-053. The projects found up to date count as ended, so "Building
  98 of 100" may be the first number to be seen, and the bar begins there. With nothing to do the result is "Build
  succeeded, everything is up to date".
- **UPTODATE-092** — **Error List**: old warnings of a project that is up to date stay (ERRORLIST-031). After a restart
  the list is empty although the warnings still hold. So the record keeps the warnings of the last build, and they are
  shown again when the project is found up to date. They do not count for the result in the status bar, which names what
  this build reported.
- **UPTODATE-093** — **Why a project was built** can be seen, so that a project that is always started can be put right.
  The setting `build.up-to-date-log-level` adds to the output:

  | Value (names as in the options catalog, OPTPROJ-007) | What is added |
  |---|---|
  | None (default) | nothing |
  | Minimal | for each project that was started, one line with the first reason: `3> Shop.Web is not up to date: Cart.cs was changed` |
  | Info | all reasons for it, at most 20, the number of the others, and how long the check took |
  | Verbose | also, for each reason, what the record holds and what was found |

  The reasons are written in our own words, with paths below the solution's folder where possible. "Changed" never
  claims more than was compared: size, time or content. Values of environment variables are not written, only their
  names (AGENTS.md rule 56).
- **UPTODATE-094** — **State**: in `build.projects` each project has the reason for which it was started, or that it was
  up to date and who found it out, whatever the setting says (AGENTS.md rule 61). The kinds of reasons are: no record,
  requested (Rebuild), input changed, input missing, files added or removed, output missing, output changed, packages,
  needed project, SDK, environment, commit, unknown step, project asks for more than files, check switched off, kind
  not supported, not readable.

### Settings

- **UPTODATE-100** — **`build.skip-up-to-date-projects`** (OPTPROJ-007, "Don't call MSBuild if a project appears to be
  up to date."): on by default. Off starts all projects and the restore, as before this spec; records are still written,
  so that switching it on again is of use at once. A change counts from the next build on.
- **UPTODATE-101** — Both settings come with this work (AGENTS.md rule 57). Neither protects the user from an agent: an
  agent may change them like other settings.

### Speed

- **UPTODATE-110** — The check runs in the background and can be cancelled like the rest of the build (BUILD-040). Each
  file is looked at once per build, however many projects read it, and again only after a project was built that wrote
  it, and after one that was in doubt, failed or gave no report, since it may have written files without saying so.
  Independent projects are checked at the same time.
  Contents are read several at a time on a solid state drive, and one after the other on a mechanical one, which is
  faster there (idea of the operator, 2026-12-19). When the kind of drive is not known, it counts as mechanical once
  reading several at a time has turned out to be slower.
- **UPTODATE-111** — **If nothing has to be started, nothing is**: no MSBuild, no building process, no evaluation of
  projects, no restore. If some have to be started, only they and the process for them are.
- **UPTODATE-112** — Projects that are in doubt are started while others are still being checked, in the order of
  BUILD-016.
- **UPTODATE-113** — **Targets** for `perf/budgets.toml`, proposed by this spec; none was measured on the product.
  Measured from the command to the result in the status bar, on the computer named in `perf/budgets.toml` with a local
  disk, at the 95th percentile:

  | Solution without changes | Target |
  |---|---|
  | 100 projects with 10,000 files of their own, after the first build in the session | 1 second |
  | the same, the first build after opening the solution, with records from before | 3 seconds |
  | 1,000 projects with 100,000 files of their own, after the first build in the session | 5 seconds |
  | 100 projects, one without others above it changed: until its building process starts | 1 second |

  A check that cannot keep these is made faster by its design, never by comparing less.

## Measurements

None. There is nothing of its own to see.

## Edge cases

- **The whole solution folder was moved or copied**: records belong to a path, so everything is started once.
- **Another branch is checked out and then the first one again**, without a build in between: the files have new times
  but the same content, so nothing is started (UPTODATE-006). After a build of the other branch the content differs from
  the record, and the projects are started.
- **A commit without a change in files**: every project with the commit in its version is started and compiled, as in a
  terminal (UPTODATE-020). Switching that off in the solution is the author's choice.
- **Only the time of a file changed**, such as after saving it unchanged: not changed (UPTODATE-006).
- **A project for several target frameworks** is one project: if something changed for one framework, it is started as a
  whole.
- **The last build's files are in use by a running program**: checking only reads, so nothing fails.
- **Two windows of Rustide, or Rustide and its command-line program, build the same solution**: each compares with the
  last record. What the other wrote makes the outputs match or not; a record is replaced only as a whole.
- **A project is added to the solution** or takes part again: it has no record for this configuration, or one that is
  checked like any other. The others may be started once too, if what Rustide tells MSBuild about the solution names all
  projects (UPTODATE-014).
- **An empty solution, or only projects without code**: UPTODATE-001 holds for them too; a project that writes nothing
  has an empty list of outputs.

## Out of scope

- Copying the changed files of needed projects without MSBuild, which the product calls build acceleration.
- A shared cache of build results for several computers.
- The check for C++ and for projects in the old format.
- Starting only what a run needs (STARTBAR-020).

## Open questions

1. For the operator: should a step of a project's own without declared files (UPTODATE-072) keep a project from being
   left out? Default: yes, since leaving out wrongly is the worst error. The product leaves them out, so it can be
   faster there.
2. For the operator: should a new commit alone start the projects that carry it in their version (UPTODATE-020)?
   Default: yes, the result is then the same as in a terminal. No would be faster after each commit, with an old commit
   in the version until the next change.
3. For a session that may use the product, on our own sample solution: which of the two does it do? What does its output
   say for an unchanged solution?
