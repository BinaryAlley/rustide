# Rustide's tool environment: every tool the project needs lives in tools/ inside the repository.
# Dot-source it in a PowerShell window before building, testing or running an agent that does:
#     . .\build\environment.ps1
# It only changes the current window. The user's global environment is left alone on purpose.

$rustideRepositoryRoot = Split-Path -Parent $PSScriptRoot
$rustideToolsFolder = Join-Path $rustideRepositoryRoot 'tools'

# Rustide's own Rust install, independent of any other Rust install on the machine. Toolchains, crate sources and the
# registry cache all stay in tools/.
$env:RUSTUP_HOME = Join-Path $rustideToolsFolder 'rustup'
$env:CARGO_HOME = Join-Path $rustideToolsFolder 'cargo'

# Rustide's own .NET SDK. Packages, caches and the first-run files that .NET would otherwise write to the user's profile
# also stay in tools/. Telemetry is off.
$env:DOTNET_ROOT = Join-Path $rustideToolsFolder 'dotnet'
$env:DOTNET_CLI_HOME = Join-Path $rustideToolsFolder 'dotnet-home'
$env:NUGET_PACKAGES = Join-Path (Join-Path $rustideToolsFolder 'nuget') 'packages'
$env:NUGET_HTTP_CACHE_PATH = Join-Path (Join-Path $rustideToolsFolder 'nuget') 'http-cache'
$env:NUGET_PLUGINS_CACHE_PATH = Join-Path (Join-Path $rustideToolsFolder 'nuget') 'plugins-cache'
$env:DOTNET_MULTILEVEL_LOOKUP = '0'
$env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'
$env:DOTNET_NOLOGO = '1'

# Rustide's own debugger, netcoredbg, which a Rustide started from the repository runs from tools/. A packaged Rustide
# has it in the folder netcoredbg beside its executables and needs no variable.
$rustideDebugAdapterName = if ($env:OS -eq 'Windows_NT') { 'netcoredbg.exe' } else { 'netcoredbg' }
$env:RUSTIDE_DEBUG_ADAPTER_PATH = Join-Path (Join-Path $rustideToolsFolder 'netcoredbg') $rustideDebugAdapterName

# Coverlet's collector, which takes code coverage. A packaged Rustide has it in the folder coverlet beside its executables and
# needs no variable.
$env:RUSTIDE_COVERAGE_COLLECTOR_PATH = Join-Path $rustideToolsFolder 'coverlet'

$rustidePathPrepend = @((Join-Path $env:CARGO_HOME 'bin'), $env:DOTNET_ROOT, (Join-Path $rustideToolsFolder 'photocraft'))
$rustidePathSeparator = [System.IO.Path]::PathSeparator
# The @() keeps both sides arrays: with a single match, a string plus an array would concatenate as text.
$rustidePathKeep = @($env:PATH -split [regex]::Escape($rustidePathSeparator) | Where-Object { $_ -and ($rustidePathPrepend -notcontains $_) })
$env:PATH = (@($rustidePathPrepend) + $rustidePathKeep) -join $rustidePathSeparator

Remove-Variable rustideRepositoryRoot, rustideToolsFolder, rustideDebugAdapterName, rustidePathPrepend, rustidePathSeparator, rustidePathKeep
