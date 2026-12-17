# System context

C4 level 1: Rustide, the people who use it, and the systems it relies on.

```mermaid
C4Context
    Person(developer, "Developer", "Writes, builds and debugs .NET code.")
    Person(agent, "AI agent", "An MCP client that does what a developer can do, and reads what a developer can see.")

    System(rustide, "Rustide", "A cross-platform IDE for .NET, for Windows, Linux and macOS.")

    System_Ext(dotnet_sdk, ".NET SDK", "MSBuild, the compilers, project and item templates.")
    System_Ext(nuget_feeds, "NuGet feeds", "Package sources that restore downloads from.")
    System_Ext(netcoredbg, "netcoredbg", "A .NET debugger that speaks the Debug Adapter Protocol.")
    System_Ext(file_system, "File system", "Solution and project files, source files, settings.")

    Rel(developer, rustide, "Uses", "desktop window")
    Rel(agent, rustide, "Uses", "MCP")
    Rel(rustide, dotnet_sdk, "Evaluates projects, builds, creates items with")
    Rel(rustide, nuget_feeds, "Restores packages from", "through the .NET SDK")
    Rel(rustide, netcoredbg, "Debugs programs through", "Debug Adapter Protocol")
    Rel(rustide, file_system, "Reads, writes and watches")
```

The .NET SDK is installed on the developer's machine, not shipped with Rustide. Rustide needs it to load projects and
to build.
