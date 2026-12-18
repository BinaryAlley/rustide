# Exports every icon source in assets/icons/source/ to the PNG files the application loads, one folder per pixel size:
#     .\build\export-icons.ps1
# Sizes 16, 20, 24, 32 and 48 pixels serve the 100%, 125%, 150%, 200% and 300% display scales. The sources are drawn on
# a 16 x 16 grid with vector shape layers, so each size is rendered from the vectors, not scaled from a bitmap.
# The output goes to assets/icons/exported/<size>/<name>.png. That folder is generated: it is emptied and written again
# on every run, so an icon whose source was removed disappears from it too. Never edit the exported files by hand.
# The program icon (MAINWIN-037) has its own sources in assets/icons/source/application/, drawn on a 256 x 256 grid. Each
# is exported at the sizes Windows asks a program icon for and packed into assets/icons/exported/application/<name>.ico,
# which the build scripts of the desktop app and the command-line app embed in their executables.

$ErrorActionPreference = 'Stop'

$iconSizes = @(16, 20, 24, 32, 48)
$applicationIconSizes = @(16, 20, 24, 32, 40, 48, 64, 256)

. (Join-Path $PSScriptRoot 'environment.ps1')

# PowerShell 7.3 and later pass arguments to native commands differently. Legacy mode keeps the escaping below working
# the same way in Windows PowerShell 5.1 and in PowerShell 7.
$PSNativeCommandArgumentPassing = 'Legacy'

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$sourceFolder = Join-Path (Join-Path (Join-Path $repositoryRoot 'assets') 'icons') 'source'
$exportFolder = Join-Path (Join-Path (Join-Path $repositoryRoot 'assets') 'icons') 'exported'
$applicationSourceFolder = Join-Path $sourceFolder 'application'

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

# Writes an icon file holding `$PngFiles`, one image per file, each stored as PNG data, as Windows reads them. The images
# are square, and their sizes are given in the same order in `$Sizes`.
function Write-IconFile {
    param([string] $Path, [int[]] $Sizes, [string[]] $PngFiles)
    $images = @($PngFiles | ForEach-Object { , [System.IO.File]::ReadAllBytes($_) })
    $stream = New-Object System.IO.MemoryStream
    $writer = New-Object System.IO.BinaryWriter $stream
    $writer.Write([uint16] 0)
    $writer.Write([uint16] 1)
    $writer.Write([uint16] $images.Count)
    # The image data starts after the 6-byte header and one 16-byte entry per image.
    $offset = 6 + 16 * $images.Count
    for ($index = 0; $index -lt $images.Count; $index++) {
        # A size of 256 is written as 0, since the entry holds the size in one byte.
        $sizeByte = [byte] ($Sizes[$index] % 256)
        $writer.Write($sizeByte)
        $writer.Write($sizeByte)
        $writer.Write([byte] 0)
        $writer.Write([byte] 0)
        $writer.Write([uint16] 1)
        $writer.Write([uint16] 32)
        $writer.Write([uint32] $images[$index].Length)
        $writer.Write([uint32] $offset)
        $offset += $images[$index].Length
    }
    foreach ($image in $images) {
        $writer.Write($image)
    }
    $writer.Flush()
    [System.IO.File]::WriteAllBytes($Path, $stream.ToArray())
    $writer.Dispose()
}

$applicationSources = @(Get-ChildItem -Path $applicationSourceFolder -Filter '*.pcraft' | Sort-Object Name)
if ($applicationSources.Count -eq 0) {
    throw "No program icon sources found in $applicationSourceFolder."
}
$applicationFolder = Join-Path $exportFolder 'application'
New-Item -ItemType Directory -Force -Path $applicationFolder | Out-Null
foreach ($source in $applicationSources) {
    $pngFiles = @()
    foreach ($size in $applicationIconSizes) {
        $imageSizeParameters = "{\`"width\`":$size,\`"height\`":$size}"
        $pngPath = Join-Path $applicationFolder "$($source.BaseName)-$size.png"
        Invoke-NativeCommand 'photocraft-cli' @('run', $source.FullName, '--cmd', 'image.imageSize', '--params', $imageSizeParameters, '--out', $pngPath)
        $pngFiles += $pngPath
    }
    Write-IconFile -Path (Join-Path $applicationFolder "$($source.BaseName).ico") -Sizes $applicationIconSizes -PngFiles $pngFiles
}
Write-Host "Exported $($applicationSources.Count) program icons at $($applicationIconSizes.Count) sizes."
