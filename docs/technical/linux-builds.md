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

The script builds the image, runs the build in a container with a packed copy of the sources, runs the Rust tests
and the language host's tests, runs a smoke test (`build/linux/smoke-test.sh`: a short MCP session with
`rustide-cli mcp` on a tiny solution), and writes the binaries, the language host, the icons and the debugger to
`bin/linux-x64/<configuration>/`, also packed as `bin/linux-x64/rustide-linux-x64-<configuration>.tar.gz`. Copy the
archive to a Linux machine, unpack it with `tar -xzf` and run `rustide/rustide`; the language host there needs a .NET
runtime, found as `dotnet` on the PATH or named by `RUSTIDE_DOTNET`.

When it starts, Rustide writes `applications/rustide.desktop` and `icons/hicolor/<size>x<size>/apps/rustide.png` below
`$XDG_DATA_HOME`, or `~/.local/share` without it, because a desktop takes the icon of a window from there; Tools > Show in
Application Menu takes them away again and keeps them away until it is chosen once more (MAINWIN-050).

## No shared folders

The container shares no folder with the machine (`--volume D:\...:/...`), and no other container for this repository should.
Docker Desktop passes every change in a shared folder on to its virtual machine, and a build on Windows makes
thousands of them in `target/`. When they pile up for 60 seconds, it ends with "service fs failed: injecting event blocked
for 60s" and takes every container on the machine with it. So the script copies the sources into the container
(`docker cp`) and the results out of it; what is kept between builds lives in Docker's own volumes.

## The image

`build/linux/Containerfile` describes it: AlmaLinux 9, pinned by digest, with the system libraries gpui links
against (fontconfig, freetype, Wayland, xkbcommon, xcb), and the Rust toolchains, cargo tools, .NET SDK and netcoredbg
at the versions `rust-toolchain.toml` and `build/install-tools.ps1` pin. Those versions are passed in as build arguments read
from the two files, so each version is still written in one place, and the downloads are checked against their
publishers' hashes as `install-tools.ps1` does. Crate downloads, NuGet packages and Cargo's target folder live in Docker
volumes named `rustide-linux-*`; remove them with `docker volume rm` to start over.

The layers go from what changes least to what changes most: build packages, Rust, cargo tools, .NET, and then the
packages needed only to run the desktop app without a screen (a virtual X server, Mesa's software Vulkan driver, a
screen capture tool and the DejaVu fonts). Changing a layer rebuilds it and every layer after it, so changing the
run-time packages never rebuilds Rust or the cargo tools, which take most of the image's build time. The debugger,
netcoredbg, is the last layer, although it changes seldom: it was added later, and there it rebuilt nothing.

## Limits

- The container engine is installed by the operator outside `tools/`, because it runs a system service and a virtual
  machine; the toolchains stay inside the image.
- Only the base image, the toolchains, the cargo tools, the .NET SDK and netcoredbg are pinned; the packages are
  whatever AlmaLinux 9 has when the image is built.
- The binaries run on distributions with glibc 2.34 or newer: RHEL, AlmaLinux and Rocky 9, Ubuntu 22.04, Debian 12,
  Fedora 35 and anything newer, including rolling releases such as openSUSE Tumbleweed. The linker binds each glibc function to the newest
  version the build machine's glibc has, and new glibc releases add versions of common functions (the math functions
  `cosh` and `sinh` got new ones in glibc 2.43 and 2.44), so a binary built on a current distribution would not start
  even on a slightly older snapshot of the same one. That is why the image is an older distribution still supported for years, AlmaLinux 9,
  and not a current one (Debian 11, with glibc 2.31, has left long-term support and its updates are gone from its
  mirrors); rustup's toolchains need only glibc 2.17, so the pinned versions work there unchanged. The build prints
  the glibc version each binary needs. Lowering the floor further means an older base image, whose libraries may be
  too old for gpui.
- The tests in the container use no display; the desktop app can run there under a virtual X server.
- Installing the tools natively on Linux, without a container, is not supported by `install-tools.ps1`.
