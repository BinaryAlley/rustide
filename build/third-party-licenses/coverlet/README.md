# Licenses of the collector of code coverage that is shipped with Rustide

Rustide ships Coverlet's collector, which the test platform of the user's .NET SDK loads into the processes of a test run,
in the folder `coverlet` beside its executables. That folder holds libraries of several projects. This folder holds their
license texts, byte for byte as each project publishes them. `build/build-rustide.ps1` and
`build/linux/build-in-container.sh` copy this folder into the shipped one as `coverlet/licenses`.

The versions are those of the package `coverlet.collector` 10.1.1, which `build/install-tools.ps1` pins, as its
`coverlet.collector.deps.json` lists them. When that pin changes, every row below is checked again.

| Shipped files | Project and version | License | Text in this folder | Where the text comes from |
|---|---|---|---|---|
| `coverlet.collector.dll`, `coverlet.core.dll` | Coverlet 10.1.1 | MIT | `coverlet-LICENSE.txt` | `LICENSE` at the commit `a84a5a9ab1dda0fc0aa223542d1b4398c34559f4`, which the package names, of <https://github.com/coverlet-coverage/coverlet> |
| `Mono.Cecil*.dll` | Mono.Cecil 0.11.6 | MIT | `mono-cecil-LICENSE.txt` | `LICENSE.txt` at the tag `0.11.6` of <https://github.com/jbevain/cecil> |
| `NuGet.*.dll` | NuGet 7.9.0 | Apache-2.0 | `nuget-LICENSE.txt`, and the license it names in `apache-LICENSE-2.0.txt` | `LICENSE.txt` at the branch `dev` of <https://github.com/NuGet/NuGet.Client>, as the repository has no such branch or tag for this version; the full text is that of `LICENSE-APACHE` in our own repository |
| `Microsoft.TestPlatform.*.dll`, `Microsoft.VisualStudio.TestPlatform.ObjectModel.dll` | The .NET test platform 18.11.0 | MIT | `vstest-LICENSE.txt` | `LICENSE` at the tag `v18.11.0` of <https://github.com/microsoft/vstest> |
| `Microsoft.Bcl.*.dll`, `Microsoft.Extensions.*.dll`, `System.*.dll` | The .NET runtime and its libraries, most of them 10.0.14 | MIT | `dotnet-runtime-LICENSE.TXT`, `dotnet-runtime-THIRD-PARTY-NOTICES.TXT` | the files of these names at the tag `v10.0.0` of <https://github.com/dotnet/runtime> |
