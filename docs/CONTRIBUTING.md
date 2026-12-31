# Contributing to Rustide

Thanks for your interest. This file explains how to contribute and the rules every contribution follows.

## The ground rules

Rustide recreates the look and behavior of Visual Studio 2022 without using anything of Visual Studio itself. [AGENTS.md](../AGENTS.md) holds the full rules. They apply to human contributors too, not only AI agents. The essentials:

- **Learn only from using the product and from public sources.** Never read, decompile or copy anything from a Visual Studio installation, and never attach a debugger or profiler to it.
- **Watching and building are separate roles.** Whoever operates Visual Studio writes a behavior specification. Code is written from that specification, by someone (or a separate agent session) who did not operate it.
- **Draw your own icons and write your own text.** Layout, workflow, shortcuts, colors and short labels may match; images and longer wording may not.
- **No copyleft code.** Do not read or copy GPL, LGPL or AGPL code. That includes Zed's editor crates (the gpui toolkit itself is fine).
- **No Microsoft trademarks as our names.** It's Rustide, and features get our own names.

If you have seen Visual Studio's source code, or decompiled its assemblies, do not implement the areas you saw. You can still write specs from ordinary use, review, test or draw.

## Ways to contribute

- **Write a behavior specification.** Use Visual Studio as an ordinary user and describe exactly what happens, using the template below.
- **Implement a spec.** Pick a spec with unimplemented requirements and build them, with tests.
- **Review.** Check changes against their specs and against [AGENTS.md](../AGENTS.md).
- **Test on your platform.** Especially Linux desktop environments and macOS. With Docker running, `build/build-linux.ps1` builds and tests the Linux version in a container and puts its binaries in `bin/linux-x64/` (see [Linux builds](technical/linux-builds.md)).
- **Draw icons.** Original drawings made in [PhotoCraft](https://github.com/storytold/photocraft), as described in AGENTS.md rule 16.

## Using AI agents

Most of Rustide's code is expected to be written by AI agents, and agent-written contributions are welcome. You are responsible for what you submit:

- Point your agent at [AGENTS.md](../AGENTS.md). Most agent tools read it automatically.
- Review the change yourself before submitting it.
- Include the agent's report (AGENTS.md rule 54): what changed, which spec requirements it covers, which checks ran and what is uncertain.
- Keep the Observer and the Implementer in separate sessions, and also the Test author for security and the language host
  protocol, and the Sweep reviewer of a finished feature (AGENTS.md rules 11 to 13 and 48).

## Behavior spec template

Save specs as `specs/<area>/<feature>.md`, for example `specs/editor/peek-definition.md`. Requirement ids use a short prefix for the feature and are never reused, even if a requirement is deleted.

```markdown
# <Feature name>

Observed in: Visual Studio 2022 <version>, <OS>, <theme>
Observer: <name or "agent session, <date>">
Sources: <public documentation links, if any>

## Summary

One paragraph: what the feature is for and when a user reaches for it.

## Requirements

- **PEEK-001** — Pressing Alt+F12 with the caret on a symbol opens an inline
  editor below the current line, showing the symbol's definition.
- **PEEK-002** — ...

Each requirement describes one observable behavior: what the user does and
what they see. Use our own words. Short UI labels may be quoted exactly.

## Measurements

Sizes, paddings, colors (per theme), fonts by name, timings. State how each
was measured.

| Item | Value | How measured |
|---|---|---|
| Peek border color, Dark theme | #...... | color picker on a 100% DPI capture |

## Edge cases

What happens with no definition, multiple definitions, metadata-only
symbols, very long files, a closed solution, and so on.

## Out of scope

Related behavior this spec deliberately leaves out.
```

Screenshots and recordings stay in your local `temp/` folder. Everything worth keeping from them goes into the spec. Do not attach them to issues or pull requests.

## Making a change

1. Keep each change to one task. Moving code and changing behavior go in separate changes.
2. Follow the [Rust conventions](technical/templates/RustConventions.md) and the [Rust test conventions](technical/templates/RustTestConventions.md). Formatting and many of the rules are checked automatically; the rest are checked in review.
3. Run the checks listed in AGENTS.md rule 52 for what you touched, and say which ran. Every tool, including the Rust toolchains, [cargo-nextest](https://nexte.st), [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) and [cargo-deny](https://github.com/EmbarkStudios/cargo-deny), is installed into the repository's `tools/` folder: run `build/install-tools.ps1` once, then dot-source `build/environment.ps1` (`. .\build\environment.ps1`) in each shell you work in. Nothing is installed outside the repository. Every behavior you add or change needs tests, and behavior tests are written before the code (AGENTS.md rules 40 and 48).
4. Record any new asset in `ATTRIBUTION.md` in the same change.
5. Describe the change: what and why, the spec requirement ids it covers, and how you checked it.

## Licensing of contributions

Rustide is licensed under `MIT OR Apache-2.0` (see [LICENSE.md](../LICENSE.md)). Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in Rustide, as defined in the Apache-2.0 license, is dual-licensed as above, without any additional terms or conditions.

## Security

Report vulnerabilities privately, through the repository's private security advisory feature. Do not open a public issue for them.
