#!/usr/bin/env bash
# Builds and tests Rustide inside the container from build/linux/Containerfile. build/build-linux.ps1 starts the
# container and runs this script in it; it is not meant to be run on its own. It expects:
#   /workspace/rustide   a copy of the repository
#   /workspace/target    Cargo's target folder, a volume kept between runs
#   /out                 where the results go; the script on the host copies them from there to bin/linux-x64/
# and the environment variables RUSTIDE_CONFIGURATION (Debug or Release) and RUSTIDE_SKIP_TESTS (1 to skip the tests).
# The results are the folder /out/<configuration>/ and the same files in /out/rustide-linux-x64-<configuration>.tar.gz,
# which keeps the executables' permissions that a copy through a Windows folder loses.
# The binaries and the smoke test come first and the tests last, so a failing test still leaves binaries to try.

set -euo pipefail

source_folder=/workspace/rustide
configuration="${RUSTIDE_CONFIGURATION:-Debug}"
configuration_name="${configuration,,}"
skip_tests="${RUSTIDE_SKIP_TESTS:-0}"
export CARGO_TARGET_DIR=/workspace/target

# One compile job per GiB of memory and swap, at most one per processor: the largest crates and the final link need
# about that much, and container engines on desktops often get only a few gigabytes.
memory_kib=$(awk '/^(MemTotal|SwapTotal):/ { total += $2 } END { print total }' /proc/meminfo)
jobs=$(( memory_kib / (1024 * 1024) ))
jobs=$(( jobs < 1 ? 1 : jobs ))
jobs=$(( jobs > $(nproc) ? $(nproc) : jobs ))
echo "Building $configuration with $jobs compile jobs."

cargo_profile=()
if [[ "$configuration" == Release ]]; then
    cargo_profile=(--release)
fi

cd "$source_folder"
cargo build --locked --jobs "$jobs" "${cargo_profile[@]}" --package rustide --package rustide-cli

# The newest glibc symbol version the binaries use is the oldest glibc they start on.
for binary in rustide rustide-cli; do
    needed=$(objdump -T "$CARGO_TARGET_DIR/$configuration_name/$binary" | grep -o 'GLIBC_[0-9.]*' | sort -V | tail -n 1)
    echo "$binary needs ${needed/_/ } or newer."
done

if [[ ! -d "$source_folder/assets/icons/exported" ]]; then
    echo 'The icons are not exported yet: run .\build\export-icons.ps1 on Windows first.' >&2
    exit 1
fi

# Everything is put together in the container first, where file permissions hold, then packed and copied out.
staging_folder=/tmp/rustide
rm -rf "$staging_folder"
mkdir -p "$staging_folder/assets"
cp "$CARGO_TARGET_DIR/$configuration_name/rustide" "$CARGO_TARGET_DIR/$configuration_name/rustide-cli" "$staging_folder/"
cp -r "$source_folder/assets/icons/exported" "$staging_folder/assets/icons"
# Rustide adds itself to the application menu with these when it starts, and the desktop takes the icon of its windows from
# there (MAINWIN-050). It writes nothing without them, so an archive that lacks them must not be made.
for size in 48 256; do
    if [[ ! -s "$staging_folder/assets/icons/application/rustide-$size.png" ]]; then
        echo "The program icon of $size pixels is not exported: run .\\build\\export-icons.ps1 on Windows first." >&2
        exit 1
    fi
done
# The debugger that the image holds at the pinned version; Rustide looks for it in this folder beside itself. Its
# archive holds no license texts, and every copy that is handed on must go with them.
cp -r /opt/netcoredbg "$staging_folder/netcoredbg"
cp -r "$source_folder/build/third-party-licenses/netcoredbg" "$staging_folder/netcoredbg/licenses"
# The collector of code coverage, in the same way.
cp -r /opt/coverlet "$staging_folder/coverlet"
cp -r "$source_folder/build/third-party-licenses/coverlet" "$staging_folder/coverlet/licenses"

# dotnet writes obj/ and bin/ next to the projects, so the host is built from a copy, without the Windows build's
# obj/ and bin/ folders.
host_copy=/tmp/host
rm -rf "$host_copy"
mkdir -p "$host_copy"
tar -C "$source_folder/host" --exclude=bin --exclude=obj -cf - . | tar -C "$host_copy" -xf -
dotnet publish "$host_copy/Rustide.Host/Rustide.Host.csproj" -c "$configuration" -o "$staging_folder/host"

bash "$source_folder/build/linux/smoke-test.sh" "$staging_folder"

archive="/out/rustide-linux-x64-$configuration_name.tar.gz"
tar -C /tmp -czf "$archive" rustide
rm -rf "/out/$configuration_name"
cp -r "$staging_folder" "/out/$configuration_name"
echo "Copied the build to /out/$configuration_name and packed it in $archive."

if [[ "$skip_tests" == 1 ]]; then
    echo 'Tests skipped.'
    exit 0
fi
test_status=0
cargo nextest run --locked --build-jobs "$jobs" --workspace --all-features --no-fail-fast || test_status=$?
dotnet test "$host_copy/Rustide.Host.slnx" -warnaserror || test_status=$?
exit "$test_status"
