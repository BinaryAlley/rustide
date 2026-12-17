# Exports every icon source in assets/icons/source/ to the PNG files the application loads, one folder per pixel size:
#     .\build\export-icons.ps1
# Sizes 16, 20, 24, 32 and 48 pixels serve the 100%, 125%, 150%, 200% and 300% display scales. The sources are drawn on
# a 16 x 16 grid with vector shape layers, so each size is rendered from the vectors, not scaled from a bitmap.
# The output goes to assets/icons/exported/<size>/<name>.png. That folder is generated: it is emptied and written again
# on every run, so an icon whose source was removed disappears from it too. Never edit the exported files by hand.

$ErrorActionPreference = 'Stop'

$iconSizes = @(16, 20, 24, 32, 48)

. (Join-Path $PSScriptRoot 'environment.ps1')

# PowerShell 7.3 and later pass arguments to native commands differently. Legacy mode keeps the escaping below working
# the same way in Windows PowerShell 5.1 and in PowerShell 7.
$PSNativeCommandArgumentPassing = 'Legacy'

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$sourceFolder = Join-Path (Join-Path (Join-Path $repositoryRoot 'assets') 'icons') 'source'
$exportFolder = Join-Path (Join-Path (Join-Path $repositoryRoot 'assets') 'icons') 'exported'

# Runs a native command and stops the script when it fails. PhotoCraft reports that it flattened the layers on its
# error output; that is expected for PNG output and is not a failure by itself.
function Invoke-NativeCommand {
    param([string] $Command, [string[]] $Arguments)
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & $Command @Arguments 2>&1 | Out-Null
    $exitCode = $LASTEXITCODE
    $ErrorActionPreference = $previousPreference
    if ($exitCode -ne 0) {
        throw "$Command $($Arguments -join ' ') failed with exit code $exitCode."
    }
}

$sources = @(Get-ChildItem -Path $sourceFolder -Filter '*.pcraft' | Sort-Object Name)
if ($sources.Count -eq 0) {
    throw "No icon sources found in $sourceFolder."
}

if (Test-Path $exportFolder) {
    Remove-Item -Recurse -Force $exportFolder
}

foreach ($size in $iconSizes) {
    $sizeFolder = Join-Path $exportFolder "$size"
    New-Item -ItemType Directory -Force -Path $sizeFolder | Out-Null
    # The quotes are escaped for the native command line; PhotoCraft receives plain JSON.
    $imageSizeParameters = "{\`"width\`":$size,\`"height\`":$size}"
    foreach ($source in $sources) {
        $outputPath = Join-Path $sizeFolder "$($source.BaseName).png"
        Invoke-NativeCommand 'photocraft-cli' @('run', $source.FullName, '--cmd', 'image.imageSize', '--params', $imageSizeParameters, '--out', $outputPath)
    }
    Write-Host "Exported $($sources.Count) icons at $size pixels."
}
