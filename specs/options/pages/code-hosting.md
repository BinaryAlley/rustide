# Options: Code Hosting

Observed in: Visual Studio 2022 (version not recorded), Windows; the options dialog is drawn light whatever the theme
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the pages (not kept in the repository).

## Summary

This section, whose captured name is that of a code hosting service, has a single page about that vendor's coding
assistant. This file is a catalog: it records what the captured pages contain and what Rustide should do with each. It
decides no behavior beyond that. Each page is built in a round of its own, which turns its entry into requirements of
its own.

**How to read the tables.** Rows are in the order of the page, from top to bottom. "Value seen" is the value in the
captures; it is the operator's, and not always the product's default. "—" means that nothing is known or nothing is to
be said. Choices of a list are given only where a capture shows them or the public documentation names them (marked
"documentation"). The kinds of controls are those of OPTIONS-041; a kind marked "new" is described under "New kinds of
controls". Labels that were sentences or held a product name are in our own words. "↳" marks a setting that is indented
below the one above it.

**Proposal:** leave out. Rustide has no assistant of its own: agents work through MCP, and what they may do is decided
on the MCP pages ([../mcp-page.md](../mcp-page.md)).

## Requirements

### Code Hosting > (the coding assistant)

**Proposal:** leave out, for the reason above.

- **OPTHOST-001** (stage: none) — The page holds the settings of the assistant: its chat, its completions, its help in
  the editor, in commit messages and in the debugger, and which tools it may call without asking.

## Out of scope

- What the settings do beyond the short sentences in the tables; the round of each page decides it.
