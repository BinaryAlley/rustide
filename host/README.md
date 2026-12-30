# Rustide language host

The language host is the .NET side of Rustide: a console program that the Rust frontend starts and keeps running, and that does the work only .NET can do. It evaluates MSBuild projects, so that Solution Explorer can show their files, references and kind and knows which new files a project takes by its patterns, and it runs Roslyn's language services over the open solution and the documents the frontend mirrors to it: for now, coloring C# by meaning.

The frontend and the host talk over the host's standard input and output, one JSON message per line. The protocol is defined in the Rust crate `crates/rustide-host-protocol`; this program follows that definition exactly. Standard output carries protocol messages only. Diagnostics go to standard error.

MSBuild is not shipped with the host. On the first request, the host locates the .NET SDK that the `dotnet` command would choose in the solution's folder, honoring a `global.json` there or above, and loads that SDK's MSBuild (`MSBuildRegistration`). When a `global.json` applies, a second, short process of the host looks for the SDK (`SdkLocator`), because the .NET runtime writes to standard output when the SDK that is asked for is missing. This holds for every mode of the host. When there is no SDK, the user reads which version is missing and which file asks for it (`RequestedSdk`).

The frontend names the configuration and platform of the solution only. Which ones each project has in them stands in the solution file, and one place reads it for building, evaluating and the language services: `SolutionPairs`. It reads the file once for each state of it, not once for each request. Roslyn loads everything in one pair, so projects with different ones are loaded pair by pair and then joined (`SolutionLoader`); for each part, Roslyn reads a filter file (`.slnf`) that is written to the temporary folder and deleted at once.

When Rustide adds files to a project, the frontend names them with a `sourceFilesAddedNotification`, so that the language services have them at once, and then asks for the project to be evaluated again, whose answer replaces what was expected. An evaluation also lists the project's item patterns, in the order in which MSBuild applies them, and the empty folders that the project does not leave out.

When Rustide has written, made, replaced or deleted files that are not open, the frontend names them with a `sourceFilesChangedNotification` (DIAG-015 to DIAG-017 and DIAG-044 in `specs/editor/diagnostics.md`), so that the language services go by the files as they are now. Files that no project of the solution has, project files among them, are ignored.

Finding all references (`SymbolReferences`) tells what it finds in batches while Roslyn searches, of which only a few are on their way until the frontend says that it took some. Roslyn's public search cannot be made to wait: while the host holds back it describes and sends nothing, but the search itself goes on, and what it finds waits as bare places, never more than the 100,000 that are told at most. The search runs at a lower priority, so that the host's other requests go on beside it.

Quick actions (`specs/editor/quick-actions.md`) come from the code fix and refactoring providers that Roslyn exports. One container (`RoslynServices`) holds them and gives every workspace its services; the providers are looked up when quick actions are first asked for. `QuickActionFinder` finds the actions of a place, `QuickActionList` numbers them and keeps them until the document or the solution changes, and `QuickActionChanges` works out the edits of the chosen one; the host applies nothing and writes no file. Actions that need a dialog, make, move or rename files, or change a project are left out. `QuickActionProviders` names the providers whose actions may do so, and a test notices when a new version of Roslyn names them differently. This work gives way to every other request.

Removing and sorting using directives (`specs/editor/sort-usings.md`) lets Roslyn do both: `UnnecessaryUsings` removes by the quick action for it, and Roslyn's `Formatter` sorts. Both also put white space elsewhere in order, so `UsingsOrganizer` takes over only what changed in the lines of a `UsingsPlace`, and a line that stays keeps its text.

Renaming (`specs/editor/rename.md`) uses Roslyn's public `Renamer`, which gives a changed solution and says nothing about what can be renamed, how many places there are or what goes wrong. `RenameTarget` decides what the name at a position stands for and whether it can be renamed, `RenameUses` counts the uses first, `SymbolRename` lets Roslyn rename and merges what the projects of one file change, `RenameEdits` splits that into one edit for each name, and `RenameConflicts` compares the solution before and after. The places are those of a rename to a name that stands nowhere. `ChangedFile` says which text of a file edits are for, here and for quick actions. This work gives way as quick actions do.

Expressions for the debugger (`specs/debugger/reading-expressions.md`) are read by `ExpressionReader` in a copy of the paused document, put there by `PausedPlace`. The compilation of the copy takes everything else from that of the project, so no generator or analyzer runs. `ExpressionFacts` says what an expression is, `HiddenMembers` finds the members that the debugger would mistake for others, and `EvaluationPlanner` turns each kind of operation into what the debugger is asked: a kind that it does not know cannot be evaluated. `EvaluationPlanner` is one class in several files, one for each kind of operation: choices, calculations and conversions, texts, calls, and settings. `EvaluationForm` keeps the order in which C# runs things, since the steps in a text run before the text. It keeps a nullable value as whether there is one and which one, so that both can be asked for without running anything twice. `ProgramFramework` offers a method of .NET for a form only when the framework of the program has it. A value that is to be set is read as an assignment to the expression, so that the compiler converts it. Roslyn has no public way to get errors without regard to accessibility, so errors of access are left out afterwards; behind one, the compiler does not name what else is wrong with the same member.

Roslyn internals used: none

## Building a solution

Started with the argument `build`, the same program builds one solution instead and does nothing else, so that a build that hangs or crashes never touches the language services. The frontend starts a new process for each build:

1. The host announces itself and waits for one `buildSolutionRequest`. It ignores any other request, with a line on standard error.
2. It reads the solution file and evaluates its projects, and those they reference outside the solution, to learn what each one needs (`BuildPlan`). The solution decides which projects take part, and in which configuration and platform.
3. It restores the packages of all projects together. A project that cannot be read, or that needs itself through others, is left out, because it would end the restore for all.
4. It builds each project with its default targets as soon as the ones it needs are built (`BuildOrder`), up to the number the request allows at the same time. When one fails, those that need it are skipped and the others go on.
5. It sends the response, which is the last message, and exits with code 0 when its input is closed. If the input is closed during the build, it ends the build first.

All work runs in MSBuild's worker processes, never in the host itself, so no task can write into the protocol, read from it, or hold a file open in the host. The worker processes and the shared compiler process belong to this build only. The operating system keeps everything the host starts together (`StartedPrograms`), and whatever is left when the build ends is ended by force. After a cancellation, MSBuild has five seconds to end by itself; when that is not enough, a line on standard error says so.

MSBuild sends every event of a worker process to the host by itself, which is slow. A logger of ours inside each worker process (`WorkerLogger`) therefore lets only through what the frontend gets to see, and joins plain lines.

Output goes to the frontend in batches (`BuildMessageSender`), of which only as many are on their way as the request allows until the frontend says that it took some. Meanwhile output waits in the host; when there is no more room, plain lines are left out and counted, but never an error, a warning, a message or a result.

A project is up to date when only tasks ran that write nothing, or nothing new (`QuietTasks`). Besides MSBuild's documented interface, the build relies on three things that its and the .NET SDK's targets define: the property `CurrentSolutionConfigurationContents`, which names the configuration of referenced projects; the items `RestoreGraphProjectInputItems` of `NuGet.targets`; and the property `SharedCompilationId` of the compiler's targets.

## Finding and running tests

Started with the argument `test`, the same program finds or runs the tests of one solution and does nothing else, so that a test program that hangs or crashes never touches the language services or a build. The frontend starts a new process each time:

1. The host announces itself and waits for one `discoverTestsRequest` or one `runTestsRequest`. It ignores a second one and any other request, with a line on standard error.
2. It reads the solution as a build does (`BuildPlan`) and takes the projects that say in their evaluation that they hold tests, with the property `IsTestProject`. For each of their target frameworks it asks MSBuild for the file the project builds (`TestTargets`). It never builds or restores: a project without that file is named in the response, and a project whose packages were never restored does not say yet that it holds tests.
3. It starts the test platform of the located .NET SDK, `vstest.console.dll`, as a program of its own and talks to it through the platform's client library (`TestPlatform`). The platform starts the test programs in turn.
4. It finds the tests of each built file and names them to the frontend. For a run it then runs the chosen tests, one built file after the other, and passes on each start and each result as the platform reports it (`TestTargetRun`). A test that has no result when its file is done counts as ended with its process.
5. It sends the response, which is the last message, and exits with code 0 when its input is closed.

The operating system keeps everything the host starts together (`StartedPrograms`), and whatever is left when the request is answered is ended by force, so no test program keeps a built file open. After a cancellation the test platform has one second to stop by itself, because the frontend waits two for the response.

The built files are looked through and run one after the other. A project that runs its tests with Microsoft.Testing.Platform only is named in the output as not supported. A test whose cases are only known when it runs reports a result for each case, under the name of that case, and gets one result made of all of them: the worst outcome, the sum of the durations, and the messages, stack traces and written texts one after another. The test platform does not say which case is the last of a test, so this result is sent when the tests of the built file are done, and not at all when the run is cancelled before. A test that ended under its own name has its result at once; if a test framework lets such a test end once more, that is a line in the output.

## Listing kinds of projects and creating a project

Started with the argument `projects`, the same program lists the kinds of projects that `dotnet new` knows, or creates one project, and does nothing else (NEWPROJ-080 to NEWPROJ-088 in `specs/shell/new-project.md`). The frontend starts a new process each time:

1. The host announces itself and waits for one `listProjectKindsRequest` or one `createProjectRequest`. It ignores a second one and any other request, with a line on standard error.
2. It checks the names and folders of the request (`ProjectPlaceRule`) and finds the .NET SDK for the folder.
3. It loads the template engine of that SDK, the library behind `dotnet new` (`ProjectKindEngine`). Like MSBuild, the engine is not shipped with the host: the host is compiled against the engine of the oldest SDK we support.
4. For a list it describes each kind with its editions and options (`ProjectKindReader`). The condition of an option is told as the combinations of values for which the engine says that it holds (`OptionCondition`).
5. For a creation the engine makes the project and the empty solution in memory (`ProducedFiles`). The host checks every place (`CreationPlan`), sends the plan, and only then writes (`CreationWriter`), looking at each place once more: it never writes over a file and never follows a link inside the project's folder.
6. It sends the response, which is the last message, and exits with code 0 when its input is closed. If the input is closed before, it stops first.

The engine sees the disk through `KindFileSystem`, which lets it write to its cache only and ends each call after a cancellation. The settings of `dotnet new` are only read. A file of the cache is replaced in one step, so several hosts can share a cache, and a damaged one is built again. No code and no script of a kind runs: the steps that a kind asks for after its files are there are named in the response.

The host relies on four things that the kinds of the .NET SDK define: the option `Framework`, the option `skipRestore`, the short name `sln` of the kind that makes a solution, and the identifiers of the steps for restoring, adding to a solution and opening a file.

## Asking for packages

Started with the argument `packages`, the host answers the questions of the NuGet windows (NUGET-045 in `specs/packages/nuget-window.md`). It takes many requests, works on up to eight at the same time (`PackagesSession`), and is ended by closing its input. It asks a source only when a request names it, or when a change is tried out.

NuGet is not shipped with the host: it is the one of the .NET SDK, like MSBuild (`FolderSdk`). `PackageWork` is the last class that runs before the SDK is known, so it names no type of NuGet itself.

- **What is configured** (`PackageConfiguration`): the configuration files are read for each request, because the user may have changed them. Sources get the names here that the frontend knows, and everything that NuGet says about a failure passes through here, so that it holds no address, account or password.
- **Asking a source** (`AskedSource`): the host gives up when the time of a request is over, whatever NuGet still waits for. Of NuGet's own parts, those that start plug-ins are left out, and those that speak with a server are replaced: `FreshHttpSource` keeps no answer on the disk, `SourceConnections` signs in only with the account of the configuration files and only at the source itself, and `SourceHandler` decides about redirections, gives up a server that cannot be reached, and ends an answer that is too long.
- **Texts and pictures** (`PackageContentReader`): they come from the unpacked package on this computer, else from the source. The address of a README is in the index of a server. That of a license or a picture is not: nuget.org has them beside the package, under `license` and `icon`, which its documentation does not promise. A server without them has none.
- **What a project has** (`InstalledPackageReader`): what the last restore wrote is read with NuGet, and no project is evaluated.
- **Trying out a change** (`PackageChanger`): the notes of the last restore (`ProjectNotes`) say whether the change is a simple case, and NuGet then restores the plan in `<project file>.nuget.dgspec.json` with the change in it, but its result is only compared (`ChangeSummary`), never written. Packages are downloaded into the package folder as by any restore. `RestoreSources` finds the sources that a restore would ask now, and gives NuGet the same connections as for a search, so that the rules for accounts, redirections and addresses hold here too. The credential providers of the user (`CredentialPrograms`) are looked for only once a source has refused, and are ended with the change. What NuGet says goes to the frontend like the output of a build (`BuildMessageSender`).

An encrypted password in a configuration file can only be read on Windows, by the user who wrote it. Everywhere else, asking that source fails with a message that says so.

## Reading the dump of a program

Started with the argument `dump`, the host reads the dump of one .NET program (MEMPROF-113 and MEMPROF-114 in `specs/debugger/memory-profiler.md`), so that a broken dump harms nothing else:

1. The host announces itself and waits for one `readDumpRequest`. It ignores a second one and any other request, with a line on standard error.
2. It opens the dump with ClrMD and checks that it is from a computer like this one (`DumpWork`).
3. It looks for the part of the runtime that explains its memory (`RuntimePart`), but only where runtimes are installed on this computer, because that part is native code: never at a path that the dump names, and never on the net (`NoFileLocator`). When none belongs to the runtime, the answer names the version.
4. It goes through the heap once (`HeapTelling`) and writes three new files that only the user can read (`NewFile`): the types, objects, references and roots in blocks like those of the events of a runtime (`HeapRecords`), the bytes of the objects (`ObjectContents`), and where the fields of each type are in them (`TypeLayouts`).
5. It sends the response, which is the last message, and exits with code 0 when its input is closed. If the input is closed before, it stops first.

A dump can hold every secret of a program. So no answer and no diagnostics quote it, not even in what went wrong. The frontend believes nothing in the three files either, and ends a host that hangs.

## The .NET SDK that the host uses

The .NET runtime looks for SDKs in the places that a `global.json` names, and takes the file that counts for the current folder of the process. All modes therefore run in the folder of the host, and `EndOfSdkSearch.json` lies there under the name `global.json`: it is empty, and the search ends at the nearest file. When it is missing and another one above the host counts, `RequestedSdk` finds that out and no SDK is looked for.

## Layout

- `Rustide.Host/` is the program. `Protocol/` holds the messages and their JSON framing, `Evaluation/` holds the evaluation of projects with MSBuild and finds their empty folders, `Building/` holds the build mode, `Testing/` holds the test mode, `Projects/` holds the mode for listing kinds of projects and creating a project, `Packages/` holds the mode for packages, `Dumps/` holds the mode for dumps, and `Languages/` holds the language services: the Roslyn workspace with the mirrored documents, the mapping of Roslyn's classification names to Rustide's, and the coloring of regular expressions and JSON in strings, which Roslyn's public classifier does not do.
- `Rustide.ConsoleHook/` is no part of the host, but is built and published beside it. The .NET runtime of a debugged console program loads it before any code of the program, and it moves the program into the console window that Rustide has opened. It must never keep a program from running, so it needs only what every program needs, `System.Runtime` in the version of .NET Core 3.0, which is the first that runs startup hooks. That is why it calls Windows for what .NET could do as well.
- `Rustide.Host.WorkerLogging/` is the only code of ours that MSBuild loads into its worker processes, so it targets the oldest .NET version and the oldest MSBuild whose SDKs we support. It includes `QuietTasks`, the list of tasks that do not count as work. A new task of the .NET SDK that runs in a build with nothing to do has to be added there, or every project counts as built.
- `Rustide.Host.Tests/` holds the xUnit tests: the exact wire format, hostile input, end-to-end evaluation of projects written into a temporary folder, builds of such projects with the real program, finding and running the tests of a built sample solution with it, listing kinds of projects and creating projects with it, and asking a small package source of its own on this computer.

## Building and testing

Run these from the repository root, in a PowerShell window where `build/environment.ps1` has been dot-sourced, so the .NET SDK in `tools/` is used:

```powershell
dotnet build host -warnaserror
dotnet test host
```

To publish the host to `bin/<platform>/<configuration>/host/`, where the frontend finds it:

```powershell
.\build\build-host.ps1 -Configuration Release
```

To try it by hand, write a request to its standard input:

```powershell
'{"type":"evaluateProjectsRequest","body":{"requestId":1,"solutionFolder":"C:/MySolution","projectPaths":["C:/MySolution/App/App.csproj"]}}' |
    dotnet bin/windows-x64/release/host/Rustide.Host.dll
```

A build needs its input open until it has ended:

```powershell
& { '{"type":"buildSolutionRequest","body":{"requestId":1,"solutionPath":"C:/MySolution/MySolution.slnx","configuration":null,"platform":null,"maximumParallelProjectCount":8,"maximumPendingBatchCount":1000}}'; Start-Sleep 60 } |
    dotnet bin/windows-x64/release/host/Rustide.Host.dll build
```

Finding tests works the same way, with the argument `test`:

```powershell
& { '{"type":"discoverTestsRequest","body":{"requestId":1,"solutionPath":"C:/MySolution/MySolution.slnx","configuration":null,"platform":null,"projectPaths":null}}'; Start-Sleep 60 } |
    dotnet bin/windows-x64/release/host/Rustide.Host.dll test
```
