# Rustide language host

The language host is the .NET side of Rustide: a console program that the Rust frontend starts and keeps running, and that does the work only .NET can do. It evaluates MSBuild projects, so that Solution Explorer can show their files, references and kind, and it runs Roslyn's language services over the open solution and the documents the frontend mirrors to it: for now, coloring C# by meaning.

The frontend and the host talk over the host's standard input and output, one JSON message per line. The protocol is defined in the Rust crate `crates/rustide-host-protocol`; this program follows that definition exactly. Standard output carries protocol messages only. Diagnostics go to standard error.

MSBuild is not shipped with the host. On the first request, the host locates the .NET SDK that the `dotnet` command would choose in the solution's folder, honoring a `global.json` there or above, and loads that SDK's MSBuild.

Roslyn internals used: none

## Layout

- `Rustide.Host/` is the program. `Protocol/` holds the messages and their JSON framing, `Evaluation/` holds everything that touches MSBuild, and `Languages/` holds the language services: the Roslyn workspace with the mirrored documents, the mapping of Roslyn's classification names to Rustide's, and the coloring of regular expressions and JSON in strings, which Roslyn's public classifier does not do.
- `Rustide.Host.Tests/` holds the xUnit tests: the exact wire format, hostile input, and end-to-end evaluation of projects written into a temporary folder.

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
