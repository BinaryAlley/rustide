# Licenses of the debugger that is shipped with Rustide

Rustide ships netcoredbg, the debugger it runs as a separate process, in the folder `netcoredbg` beside its executables.
That folder holds programs and libraries of several projects. This folder holds their license texts, byte for byte as
each project publishes them at the version that is shipped. `build/build-rustide.ps1` and
`build/linux/build-in-container.sh` copy this folder into the shipped one as `netcoredbg/licenses`, so that every copy
of the debugger goes out with them.

The versions are those of netcoredbg 3.2.0-1092, which `build/install-tools.ps1` pins. When that pin changes, every
row below is checked again and its text fetched again.

| Shipped file | Project and version | License | Text in this folder | Where the text comes from |
|---|---|---|---|---|
| `netcoredbg.exe` on Windows, `netcoredbg` on Linux; `ManagedPart.dll` | netcoredbg 3.2.0-1092, commit `9744e1f051866215611b8440c638042aa2aa2f72` | MIT | `netcoredbg-LICENSE.txt` | `LICENSE` at the tag `3.2.0-1092` of <https://github.com/Samsung/netcoredbg> |
| inside the netcoredbg program | JSON for Modern C++, as netcoredbg holds it in `third_party/json` | MIT | `nlohmann-json-LICENSE.MIT.txt` | `third_party/json/LICENSE.MIT` at the same tag of netcoredbg |
| inside the netcoredbg program | linenoise-ng, as netcoredbg holds it in `third_party/linenoise-ng` | BSD-3-Clause for linenoise; its files `wcwidth.cpp` (Markus Kuhn) and `ConvertUTF.cpp` (Unicode, Inc.) have notices of their own, which the same text holds | `linenoise-ng-LICENSE.txt` | `third_party/linenoise-ng/LICENSE` at the same tag of netcoredbg |
| inside the netcoredbg program | parts of the .NET runtime: the identifiers of its debugging interfaces, and on Linux `guid.c` and `random.c` of its `minipal` | MIT | `dotnet-runtime-LICENSE.TXT` | `LICENSE.TXT` at the tag `v10.0.0` of <https://github.com/dotnet/runtime>. netcoredbg's build takes these sources from the branch `release/10.0`, and the released program does not say from which commit; the text is the same at the tag and on the branch |
| `dbgshim.dll` on Windows, `libdbgshim.so` on Linux | the .NET diagnostics tools, version 9.0.13.11903, commit `d7b455b46332b31fd9ba3a3f3e020387984c511a` | MIT | `dotnet-diagnostics-LICENSE.TXT`, `dotnet-diagnostics-THIRD-PARTY-NOTICES.TXT` | `LICENSE.TXT` and `THIRD-PARTY-NOTICES.TXT` at that commit of <https://github.com/dotnet/diagnostics> |
| `Microsoft.CodeAnalysis.dll`, `Microsoft.CodeAnalysis.CSharp.dll`, `Microsoft.CodeAnalysis.Scripting.dll`, `Microsoft.CodeAnalysis.CSharp.Scripting.dll` | Roslyn 2.3.0-beta4-61908-01, commit `281ac90b8b5dd9fd923a353afd4af74f3246ca5c` | Apache-2.0 | `roslyn-License.txt`, `roslyn-ThirdPartyNotices.rtf` | `License.txt` and `build/NuGetAdditionalFiles/ThirdPartyNotices.rtf`, the notices that go into Roslyn's packages, at that commit of <https://github.com/dotnet/roslyn> |

## How the versions were found

- The libraries name their own: the version details of `dbgshim.dll` and of the four Roslyn libraries hold the version
  and the commit, and `libdbgshim.so` holds the same text as `dbgshim.dll`. The Roslyn libraries are the same files,
  byte for byte, in the archive for Windows and in the one for Linux.
- What is inside the netcoredbg program comes from its build files at the tag: it is linked with linenoise-ng and with
  the identifiers taken from the .NET runtime's sources, and its protocol code includes the JSON library.
- netcoredbg's sources also hold libelfin and Catch2. Neither is in what is shipped: libelfin belongs to the debugging
  of native code, which the released programs are built without, and Catch2 to netcoredbg's own tests.

## How to check a text

Each file here has the same bytes as the file it was taken from, so `git hash-object <file>` gives the identifier that
the file has in its own repository:

| Text in this folder | Identifier in its repository |
|---|---|
| `netcoredbg-LICENSE.txt` | `dcffde689c2e2192c7da3ecb34e7f4b9d754ecaa` |
| `nlohmann-json-LICENSE.MIT.txt` | `8b0f7002e40dd5015d793628b735bcd52a5579a0` |
| `linenoise-ng-LICENSE.txt` | `b7c58c445860233422a023d3de32e1ee0e4e632f` |
| `dotnet-runtime-LICENSE.TXT` | `984713a49622a96da110443c15477613bc12656b` |
| `dotnet-diagnostics-LICENSE.TXT` | `984713a49622a96da110443c15477613bc12656b` |
| `dotnet-diagnostics-THIRD-PARTY-NOTICES.TXT` | `3bf4c6fc0c1586a7df7093820bfa4c7ac34754cb` |
| `roslyn-License.txt` | `d645695673349e3947e8e5ae42332d0ac3164cd7` |
| `roslyn-ThirdPartyNotices.rtf` | `b74371f578a2811b7534aadcb93a0e43492df059` |
