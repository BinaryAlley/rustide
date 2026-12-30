# Builds and tests Rustide for Linux inside a container, and puts the Linux binaries in bin/linux-x64/<configuration>/:
# rustide, rustide-cli, the language host (host/), the exported icons (assets/icons/), the debugger (netcoredbg/) and the
# collector of code coverage (coverlet/).
# The same files are packed in bin/linux-x64/rustide-linux-x64-<configuration>.tar.gz, which keeps the executables'
# permissions: copy it to a Linux machine, unpack it with `tar -xzf`, and run rustide/rustide there. It adds itself, with its
# icon from assets/icons/application/, to the application menu of the user (MAINWIN-050). The language host
# needs a .NET runtime on that machine, found as `dotnet` on the PATH or named by RUSTIDE_DOTNET.
#     .\build\build-linux.ps1                                  # debug, with tests
#     .\build\build-linux.ps1 -Configuration Release
#     .\build\build-linux.ps1 -SkipTests
# It needs Docker (Docker Desktop on Windows), running; see docs/technical/linux-builds.md. Nothing else is installed on this machine: the
# toolchains live in the image rustide-linux-build:local, built from build/linux/Containerfile at the versions pinned in
# rust-toolchain.toml and build/install-tools.ps1. Crate downloads, NuGet packages and Cargo's target folder are kept in
# Docker volumes named rustide-linux-*, so later builds are fast; remove them with `docker volume rm` to start over.
# The repository is mounted read-only: the Linux build writes nothing into it except bin/linux-x64/.
# Export the icons first with .\build\export-icons.ps1 when their sources changed.

param(
    [ValidateSet('Debug', 'Release')]
    [string] $Configuration = 'Debug',
    [switch] $SkipTests
)

$ErrorActionPreference = 'Stop'

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$imageName = 'rustide-linux-build:local'
$outputFolder = Join-Path $repositoryRoot 'bin/linux-x64'

# Runs a native command and stops the script when it fails. Error output from native commands is not treated as a
# failure by itself, because docker and cargo report progress on it.
function Invoke-NativeCommand {
    param([string] $Command, [string[]] $Arguments)
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & $Command @Arguments
    $exitCode = $LASTEXITCODE
    $ErrorActionPreference = $previousPreference
    if ($exitCode -ne 0) {
        throw "$Command $($Arguments[0]) failed with exit code $exitCode."
    }
}

# Returns the first group that the pattern captures in the file, and stops the script when it does not match.
function Read-PinnedValue {
    param([string] $RelativePath, [string] $Pattern)
    $content = Get-Content -Raw (Join-Path $repositoryRoot $RelativePath)
    $match = [regex]::Match($content, $Pattern, 'Multiline')
    if (-not $match.Success) {
        throw "$RelativePath has no value matching $Pattern."
    }
    return $match.Groups[1].Value
}

if ($null -eq (Get-Command docker -ErrorAction SilentlyContinue)) {
    throw 'docker is not on the PATH. Install Docker Desktop and start it, then run this script again.'
}

# Without a running engine every docker command fails with a message about a pipe or socket that nobody understands. The
# query is sent through cmd or sh, because Windows PowerShell turns the error output of a native command into an error.
$engineQuery = 'docker version --format "{{.Server.Os}}"'
$engineSystem = if ($env:OS -eq 'Windows_NT') { & cmd /c "$engineQuery 2>nul" } else { & sh -c "$engineQuery 2>/dev/null" }
if ($LASTEXITCODE -ne 0) {
    throw 'Docker is not running, so nothing was built. Start Docker Desktop, wait until it says that it is running, and run this script again.'
}
if ($engineSystem -ne 'linux') {
    throw "Docker runs $engineSystem containers, so nothing was built. Switch Docker Desktop to Linux containers and run this script again."
}

$toolchainComponents = (Read-PinnedValue 'rust-toolchain.toml' '^components\s*=\s*\[([^\]]*)\]') -replace '[\s"]', ''
$buildArguments = [ordered]@{
    RUST_TOOLCHAIN         = Read-PinnedValue 'rust-toolchain.toml' '^channel\s*=\s*"([^"]+)"'
    RUST_COMPONENTS        = $toolchainComponents
    CARGO_DENY_VERSION     = Read-PinnedValue 'build/install-tools.ps1' "'cargo-deny'\s*=\s*'([^']+)'"
    CARGO_LLVM_COV_VERSION = Read-PinnedValue 'build/install-tools.ps1' "'cargo-llvm-cov'\s*=\s*'([^']+)'"
    CARGO_NEXTEST_VERSION  = Read-PinnedValue 'build/install-tools.ps1' "'cargo-nextest'\s*=\s*'([^']+)'"
    DOTNET_SDK_VERSION     = Read-PinnedValue 'build/install-tools.ps1' "^\`$dotnetSdkVersion\s*=\s*'([^']+)'"
    NETCOREDBG_VERSION     = Read-PinnedValue 'build/install-tools.ps1' "^\`$netcoredbgVersion\s*=\s*'([^']+)'"
    NETCOREDBG_SHA256      = Read-PinnedValue 'build/install-tools.ps1' "^\`$netcoredbgLinuxX64Hash\s*=\s*'([^']+)'"
    COVERLET_VERSION       = Read-PinnedValue 'build/install-tools.ps1' "^\`$coverletVersion\s*=\s*'([^']+)'"
    COVERLET_SHA256        = Read-PinnedValue 'build/install-tools.ps1' "^\`$coverletHash\s*=\s*'([^']+)'"
}

# The build context is build/linux/ alone, so the daemon is sent the Containerfile and nothing of the repository.
$imageArguments = @('build', '--tag', $imageName, '--file', (Join-Path $PSScriptRoot 'linux/Containerfile'))
foreach ($name in $buildArguments.Keys) {
    $imageArguments += @('--build-arg', "$name=$($buildArguments[$name])")
}
$imageArguments += (Join-Path $PSScriptRoot 'linux')
Invoke-NativeCommand 'docker' $imageArguments

# No folder of this machine is shared with the container. Docker Desktop passes every change in a shared folder on to its virtual machine, and
# gives up with "service fs failed: injecting event blocked for 60s" when there are too many, as a build on Windows makes them in target/. That
# stops every container on the machine. So the container gets a packed copy of the sources, and the results are copied out of it.
$scratchFolder = Join-Path $repositoryRoot 'temp'
New-Item -ItemType Directory -Force $scratchFolder, $outputFolder | Out-Null
$sourceArchive = Join-Path $scratchFolder 'linux-source.tar'
$sourceList = Join-Path $scratchFolder 'linux-source.txt'
Push-Location $repositoryRoot
try {
    $sourceFiles = @(git -c core.quotepath=false ls-files --cached --others --exclude-standard) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }
    if ($LASTEXITCODE -ne 0 -or -not $sourceFiles) {
        throw 'git could not list the files of the repository, so nothing was built.'
    }
    if (Test-Path 'assets/icons/exported') {
        $sourceFiles += 'assets/icons/exported'
    }
    [IO.File]::WriteAllLines($sourceList, [string[]] $sourceFiles)
    # The paths are relative, because some versions of tar take a drive letter for the name of another computer.
    Invoke-NativeCommand 'tar' @('-cf', 'temp/linux-source.tar', '-T', 'temp/linux-source.txt')
}
finally {
    Pop-Location
}

$containerArguments = @(
    'create',
    '--volume', 'rustide-linux-cargo-registry:/opt/cargo/registry',
    '--volume', 'rustide-linux-cargo-git:/opt/cargo/git',
    '--volume', 'rustide-linux-target:/workspace/target',
    '--volume', 'rustide-linux-nuget:/root/.nuget/packages',
    '--env', "RUSTIDE_CONFIGURATION=$Configuration",
    '--env', "RUSTIDE_SKIP_TESTS=$(if ($SkipTests) { 1 } else { 0 })",
    $imageName,
    'bash', '-c', 'mkdir -p /workspace/rustide /out && tar -C /workspace/rustide -xf /linux-source.tar && exec bash /workspace/rustide/build/linux/build-in-container.sh'
)
$container = [string] (Invoke-NativeCommand 'docker' $containerArguments | Select-Object -Last 1)
try {
    Invoke-NativeCommand 'docker' @('cp', $sourceArchive, "${container}:/linux-source.tar")
    $failure = $null
    try {
        Invoke-NativeCommand 'docker' @('start', '--attach', $container)
    }
    catch {
        $failure = $_.Exception.Message
    }
    # The binaries come before the tests, so they are there to try also when a test failed. Without any, copying changes nothing.
    $configurationFolder = Join-Path $outputFolder $Configuration.ToLowerInvariant()
    $stagedFolder = Join-Path $scratchFolder 'linux-results'
    Remove-Item -Recurse -Force $stagedFolder -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force $stagedFolder | Out-Null
    Invoke-NativeCommand 'docker' @('cp', "${container}:/out/.", $stagedFolder)
    if (Get-ChildItem $stagedFolder -Filter '*.tar.gz') {
        Remove-Item -Recurse -Force $configurationFolder -ErrorAction SilentlyContinue
        Copy-Item -Recurse -Force (Join-Path $stagedFolder '*') $outputFolder
    }
    Remove-Item -Recurse -Force $stagedFolder
    if ($null -ne $failure) {
        throw "The Linux build, its smoke test or its tests failed; the output above says which. $failure"
    }
}
finally {
    Invoke-NativeCommand 'docker' @('rm', '--force', $container) | Out-Null
    Remove-Item $sourceArchive, $sourceList -ErrorAction SilentlyContinue
}

$configurationName = $Configuration.ToLowerInvariant()
Write-Host "Rustide for Linux is in $(Join-Path $outputFolder $configurationName), and packed in $(Join-Path $outputFolder "rustide-linux-x64-$configurationName.tar.gz")."
