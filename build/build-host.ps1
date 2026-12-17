# Builds the language host, the C# program in host/, and publishes it to bin/<platform>/<configuration>/host/.
#     .\build\build-host.ps1                          # debug
#     .\build\build-host.ps1 -Configuration Release
# The result is framework-dependent: run it with `dotnet Rustide.Host.dll` on any machine with the .NET runtime.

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
    throw 'build-host.ps1 does not recognize this operating system.'
}
$architecture = switch ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture) {
    'X64' { 'x64' }
    'Arm64' { 'arm64' }
    default { throw "build-host.ps1 does not support the $_ architecture." }
}
$outputFolder = Join-Path $repositoryRoot "bin/$operatingSystem-$architecture/$($Configuration.ToLowerInvariant())/host"
$projectPath = Join-Path $repositoryRoot 'host/Rustide.Host/Rustide.Host.csproj'

& dotnet publish $projectPath -c $Configuration -o $outputFolder
if ($LASTEXITCODE -ne 0) {
    throw "dotnet publish failed with exit code $LASTEXITCODE."
}
Write-Host "The language host is in $outputFolder."
