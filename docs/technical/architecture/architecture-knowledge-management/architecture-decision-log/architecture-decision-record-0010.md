# ADR 0010: Coverlet collects code coverage

- **Status:** accepted
- **Date:** 2026-12-30

## Context

Coverage is taken in the test run that the user started, without a package in the project (COVERAGE-002, COVERAGE-010), and the build output has to be as it was
afterwards, also when the run is cancelled or the computer stops in between (COVERAGE-011). The specification recommends Coverlet (MIT) and asks to try first
whether it can do that. It was tried on 2026-12-30 with version 10.1.1, the .NET SDK 11.0.101 and a small solution of our own:

| What was tried | Outcome |
|---|---|
| `coverlet.collector` joins a run of the older test host (VSTest) through run settings alone: its folder as a folder of adapters, a data collector, and its part inside the test program with the path of its file. Tests with xunit 2 for `net11.0` | works; coverage of the test project and of the project under test |
| the same for tests with xunit.v3, which run in a program that the test host starts | works |
| the same for `net472`, with the build of the collector for .NET Standard 2.0 | works |
| the build output after a run that ended by itself | every file has the content and the time that it had |
| the build output after all programs of the run were ended by force | the assemblies and symbol files **stay changed**; the originals are left in the folder for temporary files, under names that only the collector knew. The next build with MSBuild replaced them |
| `coverlet.console` around a test program for the newer way (Microsoft.Testing.Platform), without a package in the project | works, and puts the build output back |
| `coverlet.MTP`, the extension for the newer way | is built into the test program by its package, so it needs one in the project |

Rustide does not run tests the newer way yet (TESTEXP-011).

## Decision

1. Rustide brings `coverlet.collector` along, unchanged, in the folder `coverlet` beside the executables: its build for .NET 8, which also runs on every later
   version, and the one for .NET Standard 2.0, for tests of the .NET Framework. `build/install-tools.ps1` pins the version and the checksum.
2. It joins a run through run settings that the language host puts together in memory from what a feature asks for. The host knows no collector: a feature names
   the folder, the name and the settings, and gets the files that the collector left and what it said (TESTEXP-100).
3. **Rustide does not rely on the collector to put the build output back.** Before the tests of a project run, the host copies the assemblies that a feature
   names, with their symbol files, into a folder of Rustide's own, and writes down beside them where each belongs. When every program of the run is gone, the
   feature compares and puts back what differs. A list that is still there when Rustide starts, or when the next run begins, is from a run that nobody finished,
   and is worked through in the same way; there, an assembly that was built again since is left alone. It is told from a changed one by the names that the
   collector writes into every assembly that it changes.
4. The results are read in Coverlet's own JSON format, which has assembly, file, class, method, lines and branches. Cobertura, for COVERAGE-080, is written by
   Rustide from the combined results, not by the collector for each project.
5. Projects that can only run their tests the newer way have no coverage until Test Explorer can run them. `coverlet.console` is the way that was shown to work
   for them.

## Consequences

- A run with coverage copies the assemblies of each test project once more. That costs time and space in proportion to the build output of one test project at a
  time.
- A new version of Coverlet can change the names that the third point looks for, so an update tries out a run that is ended by force again.
- Files that the collector itself keeps in the folder for temporary files stay there after a run that was ended by force.
