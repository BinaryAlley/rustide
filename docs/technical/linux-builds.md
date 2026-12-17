# Linux builds

Rustide is built and tested for Linux inside a container, so a Linux build works from any machine with a container
engine, Windows included, and nothing but the engine is installed on that machine.

## Running it

With Docker running (Docker Desktop on Windows, or Podman with its Docker-compatible command):

```powershell
.\build\build-linux.ps1                                  # debug, with tests
.\build\build-linux.ps1 -Configuration Release
.\build\build-linux.ps1 -SkipTests
```

The script builds the image, runs the build in a container with the repository mounted read-only, runs the Rust tests
and the language host's tests, runs a smoke test (`build/linux/smoke-test.sh`: a short MCP session with
`rustide-cli mcp` on a tiny solution), and writes the binaries, the language host and the icons to
`bin/linux-x64/<configuration>/`, also packed as `bin/linux-x64/rustide-linux-x64-<configuration>.tar.gz`. Copy the
archive to a Linux machine, unpack it with `tar -xzf` and run `rustide/rustide`; the language host there needs a .NET
runtime, found as `dotnet` on the PATH or named by `RUSTIDE_DOTNET`.

## The image

`build/linux/Containerfile` describes it: openSUSE Tumbleweed, pinned by digest, with the system libraries gpui links
against (fontconfig, freetype, Wayland, xkbcommon, xcb), and the Rust toolchains, cargo tools and .NET SDK at the
versions `rust-toolchain.toml` and `build/install-tools.ps1` pin. Those versions are passed in as build arguments read
from the two files, so each version is still written in one place, and the downloads are checked against their
publishers' hashes as `install-tools.ps1` does. Crate downloads, NuGet packages and Cargo's target folder live in Docker
volumes named `rustide-linux-*`; remove them with `docker volume rm` to start over.

The layers go from what changes least to what changes most: build packages, Rust, cargo tools, .NET, and last the
packages needed only to run the desktop app without a screen (a virtual X server, Mesa's software Vulkan driver, a
screen capture tool and the DejaVu fonts). Changing a layer rebuilds it and every layer after it, so changing the
run-time packages never rebuilds Rust or the cargo tools, which take most of the image's build time.

## Limits

- The container engine is installed by the operator outside `tools/`, because it runs a system service and a virtual
  machine; the toolchains stay inside the image.
- Tumbleweed keeps only current packages, so the system libraries are whatever is current when the image is built;
  only the base image, the toolchains, the cargo tools and the .NET SDK are pinned.
- The binaries need a glibc at least as new as the image's on the machine that runs them. The linker binds each glibc
  function to the newest version the build machine's glibc has, and new glibc releases add versions of common
  functions (the math functions `cosh` and `sinh` got new ones in glibc 2.43 and 2.44), so a binary built on current
  Tumbleweed does not start on a Tumbleweed snapshot a few weeks older. The way to lift this is to build on an older
  glibc: either a build image based on a long-supported distribution with an old glibc (Ubuntu 22.04 has 2.35,
  Debian 12 has 2.36, openSUSE Leap 16.0 has 2.40), or `cargo-zigbuild` with a target such as
  `x86_64-unknown-linux-gnu.2.35`, which links against that glibc version's symbols from the current image. The first
  costs the same build time as now and keeps the pinned toolchains as they are, since rustup's toolchains need only
  glibc 2.17; it changes the package list, and the tests then run on that distribution. The second keeps the image
  but adds Zig and `cargo-zigbuild` as pinned tools, and links the system libraries gpui uses through Zig's linker,
  which is less proven for them.
- The tests in the container use no display; the desktop app can run there under a virtual X server.
- Installing the tools natively on Linux, without a container, is not supported by `install-tools.ps1`.
