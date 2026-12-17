# Containers

C4 level 2: the processes Rustide runs as, and how they talk to each other.

```mermaid
C4Container
    Person(developer, "Developer")
    Person(agent, "AI agent", "MCP client")

    System_Boundary(rustide, "Rustide") {
        Container(desktop_app, "Desktop app", "Rust, gpui", "apps/rustide. The window: menu strip, docking layout, tool windows, editors. Owns the session.")
        Container(command_line_app, "Command-line app", "Rust", "apps/rustide-cli. Runs the MCP server, headless with its own session or attached to a running desktop app.")
        Container(language_host, "Language host", "C#, .NET, Roslyn, MSBuild", "host/. Evaluates projects, edits project files, and provides language services.")
        ContainerDb(settings_store, "Settings store", "Files in the user's configuration folder", "Window layout, per-solution state, the project evaluation cache.")
    }

    System_Ext(dotnet_sdk, ".NET SDK", "MSBuild and templates")
    System_Ext(netcoredbg, "netcoredbg", "Debug adapter")
    System_Ext(file_system, "File system", "The solution folder")

    Rel(developer, desktop_app, "Uses")
    Rel(agent, command_line_app, "Calls tools", "MCP over standard input and output")
    Rel(command_line_app, desktop_app, "Runs commands and reads state in", "when attached")
    Rel(desktop_app, language_host, "Sends requests, receives responses and notifications", "host protocol, versioned and cancellable")
    Rel(command_line_app, language_host, "Same protocol", "when headless")
    Rel(language_host, dotnet_sdk, "Loads MSBuild from")
    Rel(desktop_app, netcoredbg, "Debugs through", "Debug Adapter Protocol")
    Rel(desktop_app, file_system, "Reads solution files, watches for changes")
    Rel(language_host, file_system, "Reads and edits project files")
    Rel(desktop_app, settings_store, "Reads and writes")
```

Rules this view follows:

- The language host is a separate process so that the frontend survives it crashing or hanging, and restarts it
  (AGENTS.md rule 26). Roslyn and MSBuild types never cross the host protocol.
- The frontend owns the solution file; the language host owns project evaluation and project file edits. Nothing
  else reads or writes them.
- Every user action is a command (AGENTS.md rule 22), so the developer through the window and the agent through MCP
  reach the session the same way.
