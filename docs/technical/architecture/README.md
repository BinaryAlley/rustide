# Rustide architecture

This folder describes how Rustide is built. It holds three kinds of document:

| Folder | Holds |
|---|---|
| [`c4/`](c4/) | [C4 model](https://c4model.com) views: the system and the people and systems around it, the processes it runs as, and the crates inside the frontend. |
| [`sequences/`](sequences/) | Sequence diagrams for the flows that cross a process, thread or crate boundary. |
| `architecture-knowledge-management/architecture-decision-log/` | Architecture decision records: each decision, the options weighed and why one was chosen. |

The views show the design as decided. A decision record explains why; a view shows what. When a change alters what a view
or a sequence shows, it updates that view or sequence in the same change.

## Notation

Diagrams are [Mermaid](https://mermaid.js.org) blocks inside Markdown, so they are plain text, reviewed as diffs, and
drawn by GitHub and most editors. Names in diagrams are Rustide's own names: crates, processes and domain terms from
`docs/glossary.md`.

## Views

- [System context](c4/system-context.md): C4 level 1.
- [Containers](c4/containers.md): C4 level 2, the processes.
- [Frontend crates](c4/frontend-crates.md): C4 level 3, the crates of the desktop app and the CLI.

## Sequences

- [Opening a solution](sequences/open-solution.md)
