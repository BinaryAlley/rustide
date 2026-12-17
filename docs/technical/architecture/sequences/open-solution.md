# Opening a solution

What happens between the developer choosing **File > Open > Project/Solution...** and every project's contents showing
in the Solution Explorer. An agent starts the same flow by running the same command through MCP.

The UI thread never waits (AGENTS.md rule 24): the dialog, reading files and project evaluation all run elsewhere, and
each result reaches the UI as a new, versioned snapshot of the solution model (rule 25).

```mermaid
sequenceDiagram
    autonumber
    actor developer as Developer
    participant menu as Menu strip
    participant registry as Command registry
    participant platform as rustide-platform
    participant workspace as rustide-workspace
    participant cache as Settings store
    participant host as Language host
    participant explorer as Solution Explorer

    developer->>menu: File > Open > Project/Solution...
    menu->>registry: run the open solution command
    registry->>platform: show the file open dialog
    platform-->>registry: chosen path (later, on the UI thread)
    registry->>workspace: open the solution at the path
    activate workspace
    Note over workspace: Background task
    workspace->>workspace: read and parse the .sln or .slnx file
    workspace-->>explorer: snapshot: solution, folders and projects, each project loading
    workspace->>cache: read the cached evaluation of each project
    cache-->>workspace: cached contents, where file times still match
    workspace-->>explorer: snapshot: cached projects shown with their contents
    workspace->>host: evaluate projects (cancellable request)
    deactivate workspace
    loop one notification per project, as each evaluation finishes
        host-->>workspace: project evaluated: items, dependencies, or the failure
        workspace->>cache: store the evaluation
        workspace-->>explorer: snapshot: that project's contents
    end
    explorer->>explorer: redraw the rows that changed
```

If the developer closes the solution or opens another one before evaluation finishes, the workspace cancels the
request, and any late notification is dropped. If the language host crashes, the projects it had not finished show a
failed state, and the workspace restarts the host.
