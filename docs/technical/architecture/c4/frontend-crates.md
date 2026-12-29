# Frontend crates

C4 level 3: the crates inside the desktop app and the command-line app, by layer (AGENTS.md rule 21). A crate depends
only on crates in its own layer or a lower one; `cargo xtask layers` checks this. Arrows point from a crate to the
crates it uses.

```mermaid
flowchart TB
    subgraph applications["Apps"]
        rustide["rustide<br/><i>desktop app; the shared workbench library</i>"]
        rustide_cli["rustide-cli<br/><i>headless CLI, MCP server</i>"]
    end
    subgraph features["Features"]
        solution_explorer["rustide-solution-explorer<br/><i>Solution Explorer tool window</i>"]
        error_list_window["rustide-error-list-window<br/><i>Error List tool window</i>"]
        call_stack_window["rustide-call-stack-window<br/><i>Call Stack tool window</i>"]
        processes_window["rustide-processes-window<br/><i>Processes tool window</i>"]
        exception_settings_window["rustide-exception-settings-window<br/><i>Exception Settings tool window</i>"]
        variables_window["rustide-variables-window<br/><i>Locals and Autos tool windows</i>"]
        immediate_window["rustide-immediate-window<br/><i>Immediate tool window</i>"]
        diagnostic_tools_window["rustide-diagnostic-tools-window<br/><i>Diagnostic Tools tool window</i>"]
        memory_profiler_window["rustide-memory-profiler-window<br/><i>Memory Profiler document</i>"]
        new_project["rustide-new-project<br/><i>getting projects into the solution</i>"]
        output_window["rustide-output-window<br/><i>Output tool window</i>"]
        project_properties["rustide-project-properties<br/><i>page with the properties of a project</i>"]
        csharp["rustide-csharp<br/><i>C# language: grammar, coloring, language service</i>"]
    end
    subgraph layer_four["L4"]
        user_interface["rustide-user-interface<br/><i>gpui shell, docking, tool windows, editor view</i>"]
        automation["rustide-automation<br/><i>commands and state, headless</i>"]
        editor_view["rustide-editor-view<br/><i>text editor view, language registrations</i>"]
    end
    subgraph layer_three["L3"]
        workspace["rustide-workspace<br/><i>the session: solution, documents, host and debugger clients</i>"]
    end
    subgraph layer_two["L2"]
        editor["rustide-editor<br/><i>editor model, no drawing</i>"]
        commands["rustide-commands<br/><i>command registry, keybindings</i>"]
        theme["rustide-theme<br/><i>theme tokens</i>"]
    end
    subgraph layer_one["L1"]
        syntax["rustide-syntax<br/><i>tree-sitter, coloring by syntax</i>"]
        language["rustide-language<br/><i>language service contracts</i>"]
        host_protocol["rustide-host-protocol<br/><i>language host messages</i>"]
        debug_adapter["rustide-debug-adapter<br/><i>Debug Adapter Protocol client</i>"]
        process_diagnostics["rustide-process-diagnostics<br/><i>numbers and exceptions of a running .NET program</i>"]
        heap_snapshot["rustide-heap-snapshot<br/><i>dominators, retained sizes and paths of a memory snapshot</i>"]
        platform["rustide-platform<br/><i>operating system calls</i>"]
    end
    subgraph layer_zero["L0"]
        text["rustide-text<br/><i>ropes, snapshots, edits</i>"]
    end

    rustide --> user_interface
    rustide --> solution_explorer
    solution_explorer --> user_interface
    solution_explorer --> workspace
    solution_explorer --> commands
    rustide --> error_list_window
    error_list_window --> user_interface
    error_list_window --> workspace
    error_list_window --> commands
    error_list_window --> theme
    rustide --> call_stack_window
    rustide --> processes_window
    processes_window --> user_interface
    processes_window --> workspace
    processes_window --> commands
    processes_window --> theme
    call_stack_window --> user_interface
    call_stack_window --> workspace
    call_stack_window --> commands
    call_stack_window --> theme
    call_stack_window --> debug_adapter
    call_stack_window --> platform
    rustide --> exception_settings_window
    exception_settings_window --> user_interface
    exception_settings_window --> commands
    exception_settings_window --> theme
    exception_settings_window --> debug_adapter
    rustide --> variables_window
    variables_window --> user_interface
    variables_window --> workspace
    variables_window --> commands
    variables_window --> theme
    variables_window --> debug_adapter
    variables_window --> text
    rustide --> immediate_window
    immediate_window --> user_interface
    immediate_window --> workspace
    immediate_window --> editor
    immediate_window --> commands
    immediate_window --> theme
    immediate_window --> text
    rustide --> diagnostic_tools_window
    diagnostic_tools_window --> user_interface
    diagnostic_tools_window --> workspace
    diagnostic_tools_window --> commands
    diagnostic_tools_window --> theme
    diagnostic_tools_window --> debug_adapter
    diagnostic_tools_window --> process_diagnostics
    diagnostic_tools_window --> platform
    rustide --> memory_profiler_window
    memory_profiler_window --> user_interface
    memory_profiler_window --> workspace
    memory_profiler_window --> commands
    memory_profiler_window --> theme
    memory_profiler_window --> process_diagnostics
    memory_profiler_window --> heap_snapshot
    memory_profiler_window --> editor
    memory_profiler_window --> platform
    rustide --> new_project
    new_project --> user_interface
    new_project --> workspace
    new_project --> commands
    new_project --> platform
    new_project --> text
    rustide --> project_properties
    project_properties --> user_interface
    project_properties --> workspace
    project_properties --> commands
    project_properties --> theme
    project_properties --> host_protocol
    project_properties --> platform
    rustide --> output_window
    output_window --> user_interface
    output_window --> workspace
    output_window --> editor
    output_window --> commands
    output_window --> theme
    rustide --> editor_view
    rustide --> csharp
    csharp --> editor_view
    csharp --> language
    csharp --> workspace
    editor_view --> user_interface
    editor_view --> editor
    editor_view --> language
    rustide --> automation
    rustide_cli --> rustide
    rustide_cli --> automation
    automation --> user_interface
    user_interface --> workspace
    user_interface --> editor
    user_interface --> theme
    user_interface --> commands
    workspace --> editor
    workspace --> commands
    workspace --> host_protocol
    workspace --> debug_adapter
    workspace --> platform
    process_diagnostics --> platform
    editor --> syntax
    editor --> text
    syntax --> text
    language --> syntax
```

A feature crate never depends on another feature crate (rule 60); it plugs into the shell through the extension
points of [ADR 0001](../architecture-knowledge-management/architecture-decision-log/architecture-decision-record-0001.md)
and [ADR 0002](../architecture-knowledge-management/architecture-decision-log/architecture-decision-record-0002.md).
`rustide-automation` knows no feature: it answers from the shell's command dispatcher and state registry. The desktop
app and `rustide-cli` build the same workbench from the `rustide` library crate.

Not shown: `rustide-testkit`, which crates use only in tests, and `xtask`, the build tooling.
