# Builds the Rustide desktop app and the command-line app with everything they need at run time into
# bin/<platform>/<configuration>/: the executables, the language host (host/), the exported icons (assets/icons/) and
# the debugger (netcoredbg/, copied from tools/netcoredbg/, with the license texts of everything in it) and the collector
# of code coverage (coverlet/, copied from tools/coverlet/ in the same way).
#     .\build\build-rustide.ps1                          # debug
#     .\build\build-rustide.ps1 -Configuration Release
# Export the icons first with .\build\export-icons.ps1 when their sources changed.

param(
    [ValidateSet('Debug', 'Release')]
    [string] $Configuration = 'Debug'
)

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'environment.ps1')

$repositoryRoot = Split-Path -Parent $PSScriptRoot

# The platform names of bin/, as AGENTS.md lists them. Windows PowerShell 5.1 has no $IsWindows, so Windows is
# recognized by its OS variable.
$operatingSystem = if ($env:OS -eq 'Windows_NT') { 'windows' } elseif ($IsMacOS) { 'macos' } elseif ($IsLinux) { 'linux' } else {
    throw 'build-rustide.ps1 does not recognize this operating system.'
}
$architecture = switch ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture) {
    'X64' { 'x64' }
    'Arm64' { 'arm64' }
    default { throw "build-rustide.ps1 does not support the $_ architecture." }
}
$configurationName = $Configuration.ToLowerInvariant()
$outputFolder = Join-Path $repositoryRoot "bin/$operatingSystem-$architecture/$configurationName"

# The icons are checked before building, because the desktop app's build script embeds the program icon
# (MAINWIN-037) in the Windows executable, and builds it without one when it is missing.
$exportedIcons = Join-Path $repositoryRoot 'assets/icons/exported'
if (-not (Test-Path (Join-Path $exportedIcons 'application/rustide.ico'))) {
    throw 'The icons are not exported yet: run .\build\export-icons.ps1 first.'
}
# On Linux, Rustide puts the PNG files beside that one into the application menu of the user, from assets/icons/application/
# beside the executables, where they are copied with all others below (MAINWIN-050).

# The debugger is checked before building too. Rustide runs it as a process of its own, from the folder netcoredbg
# beside the executables. build/install-tools.ps1 installs it for Windows on x64 only; elsewhere Rustide is built
# without it and says so when the user starts debugging.
$executableSuffix = if ($operatingSystem -eq 'windows') { '.exe' } else { '' }
$debuggerSource = Join-Path $repositoryRoot 'tools/netcoredbg'
$hasDebugger = Test-Path (Join-Path $debuggerSource "netcoredbg$executableSuffix")
if (-not $hasDebugger) {
    if ("$operatingSystem-$architecture" -eq 'windows-x64') {
        throw 'netcoredbg is not installed yet: run .\build\install-tools.ps1 first.'
    }
    Write-Warning "There is no netcoredbg for $operatingSystem-$architecture in tools/, so this build of Rustide cannot debug."
}

# The collector of code coverage is the same on every system.
$collectorSource = Join-Path $repositoryRoot 'tools/coverlet'
if (-not (Test-Path (Join-Path $collectorSource 'net8.0/coverlet.collector.dll'))) {
    throw 'Coverlet is not installed yet: run .\build\install-tools.ps1 first.'
}

$cargoArguments = @('build', '--package', 'rustide', '--package', 'rustide-cli')
if ($Configuration -eq 'Release') {
    $cargoArguments += '--release'
}
& cargo @cargoArguments
if ($LASTEXITCODE -ne 0) {
    throw "cargo build failed with exit code $LASTEXITCODE."
}

New-Item -ItemType Directory -Force $outputFolder | Out-Null
foreach ($program in 'rustide', 'rustide-cli') {
    Copy-Item (Join-Path $repositoryRoot "target/$configurationName/$program$executableSuffix") $outputFolder -Force
}

$iconsFolder = Join-Path $outputFolder 'assets/icons'
if (Test-Path $iconsFolder) {
    Remove-Item -Recurse -Force $iconsFolder
}
New-Item -ItemType Directory -Force (Split-Path -Parent $iconsFolder) | Out-Null
Copy-Item -Recurse $exportedIcons $iconsFolder

$debuggerFolder = Join-Path $outputFolder 'netcoredbg'
if (Test-Path $debuggerFolder) {
    Remove-Item -Recurse -Force $debuggerFolder
}
if ($hasDebugger) {
    New-Item -ItemType Directory -Force $debuggerFolder | Out-Null
    # Everything but the note that install-tools.ps1 leaves there about the installed version.
    Get-ChildItem $debuggerSource | Where-Object { $_.Name -ne 'rustide-installed-version.txt' } | Copy-Item -Recurse -Destination $debuggerFolder
    # The debugger's archive holds no license texts, and every copy that is handed on must go with them.
    Copy-Item -Recurse (Join-Path $PSScriptRoot 'third-party-licenses/netcoredbg') (Join-Path $debuggerFolder 'licenses')
}

$collectorFolder = Join-Path $outputFolder 'coverlet'
if (Test-Path $collectorFolder) {
    Remove-Item -Recurse -Force $collectorFolder
}
New-Item -ItemType Directory -Force $collectorFolder | Out-Null
Get-ChildItem $collectorSource | Where-Object { $_.Name -ne 'rustide-installed-version.txt' } | Copy-Item -Recurse -Destination $collectorFolder
Copy-Item -Recurse (Join-Path $PSScriptRoot 'third-party-licenses/coverlet') (Join-Path $collectorFolder 'licenses')

& (Join-Path $PSScriptRoot 'build-host.ps1') -Configuration $Configuration

Write-Host "Rustide is in $outputFolder."
