# Rustide

A cross-platform IDE for .NET, written in Rust, that looks and works like Visual Studio 2022.

## Why

Visual Studio is Windows-only, and Visual Studio for Mac was retired in 2024. Developers who know Visual Studio's workflow (its docking windows, editor tabs, Solution Explorer, Peek-style inline editors, keyboard shortcuts) have no equivalent on macOS or Linux. Rustide aims to be that equivalent: open it, and it feels like the IDE you already know.

## What matters most

Three things matter most, in equal measure, and none of them outranks the others:

- **Performance.** Rustide must be fast: instant typing, smooth scrolling and quick startup, on large solutions as much as small ones.
- **Architecture.** Each kind of problem has one well-designed solution, reused everywhere it applies, instead of being solved again in every feature.
- **Extensibility and modularity.** Like Visual Studio, Rustide is a small core with everything else plugged in through extension points, and its own features use those same extension points.

Rustide is also an MCP server for AI agents, once you switch it on: an agent can then do what a human can do in the IDE, and see everything a human can see. Dangerous actions stay off until you allow them one by one.

## Approach

- **Recreate the IDE's look and behavior; reuse everything else.** The shell, editor, docking and tool windows are written from scratch in Rust. Language intelligence, builds and debugging come from existing open-source tools.
- **Clean room.** Behavior is learned only by using the product and reading public documentation, and written down as behavior specifications. No Microsoft code, assets or install files are read, decompiled or copied. See [AGENTS.md](AGENTS.md).
- **Core first.** A usable C# workflow comes first. Nice-to-haves come later, if ever.

## Stack

| Part | Built on |
|---|---|
| UI shell, docking, editor | Rust, [gpui](https://github.com/zed-industries/gpui) |
| Instant syntax highlighting | tree-sitter |
| C# language services | Roslyn, in a .NET language host process |
| Solutions, projects, builds | MSBuild, NuGet |
| Debugging | netcoredbg over the Debug Adapter Protocol |

## Contributing

See [CONTRIBUTING.md](docs/CONTRIBUTING.md). Agents working in this repository follow [AGENTS.md](AGENTS.md).

## License

`MIT OR Apache-2.0`. See [LICENSE.md](LICENSE.md).

Rustide is not affiliated with, endorsed by or sponsored by Microsoft. Visual Studio is a trademark of Microsoft Corporation.
