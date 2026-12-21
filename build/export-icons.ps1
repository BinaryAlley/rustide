# Exports every icon source in assets/icons/source/ to the PNG files the application loads, one folder per pixel size:
#     .\build\export-icons.ps1
# Sizes 16, 20, 24, 32 and 48 pixels serve the 100%, 125%, 150%, 200% and 300% display scales for 16-pixel icons. Sizes
# 8, 10 and 12 pixels serve icons drawn at half size, such as the status glyphs of tree rows, at the 100%, 125% and 150%
# scales; at 200% and 300% those use 16 and 24 pixels. The sources are drawn on a 16 x 16 grid with vector shape layers,
# so each size is rendered from the vectors, not scaled from a bitmap.
# The output goes to assets/icons/exported/<size>/<name>.png. That folder is generated anew on every run, so an icon whose
# source was removed disappears from it too. Never edit the exported files by hand. Several images are rendered at the same
# time into a folder beside it, which takes its place only when all are there, so a build that runs meanwhile never finds
# half of the icons.
# The program icon (MAINWIN-037) has its own sources in assets/icons/source/application/, drawn on a 256 x 256 grid. Each
# is exported at the sizes Windows asks a program icon for and packed into assets/icons/exported/application/<name>.ico,
# which the build scripts of the desktop app and the command-line app embed in their executables.

$ErrorActionPreference = 'Stop'

$iconSizes = @(8, 10, 12, 16, 20, 24, 32, 48)
$applicationIconSizes = @(16, 20, 24, 32, 40, 48, 64, 256)

. (Join-Path $PSScriptRoot 'environment.ps1')

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$sourceFolder = Join-Path (Join-Path (Join-Path $repositoryRoot 'assets') 'icons') 'source'
$finalFolder = Join-Path (Join-Path (Join-Path $repositoryRoot 'assets') 'icons') 'exported'
$exportFolder = "$finalFolder.new"
$applicationSourceFolder = Join-Path $sourceFolder 'application'

$photocraft = (Get-Command photocraft-cli -CommandType Application | Select-Object -First 1).Source
# Half of the processors, so that the computer stays usable and a build beside it goes on.
$maximumRunning = [Math]::Max(1, [Math]::Floor([Environment]::ProcessorCount / 2))

# Waits until one of the renderings in `$Running` has ended, stops the script if it failed, and takes it off the list.
function Wait-Rendering {
    param([System.Collections.ArrayList] $Running)
    $ended = $null
    while ($null -eq $ended) {
        $ended = $Running | Where-Object { $_.Process.WaitForExit(10) } | Select-Object -First 1
    }
    $Running.Remove($ended)
    # This also waits for the rest of its output.
    $errorText = $ended.ErrorText.Result
    $exitCode = $ended.Process.ExitCode
    $ended.Process.Dispose()
    # PhotoCraft reports that it flattened the layers on its error output; that is expected for PNG output and is not a
    # failure by itself.
    if ($exitCode -ne 0 -or -not (Test-Path -LiteralPath $ended.Output)) {
        throw "PhotoCraft could not render $($ended.Output): exit code $exitCode. $errorText"
    }
}

# Renders images, each an object with the path of its Source, its Size in pixels and the path of its Output.
function Export-Images {
    param([object[]] $Images)
    $running = New-Object System.Collections.ArrayList
    try {
        foreach ($image in $Images) {
            if ($running.Count -ge $maximumRunning) {
                Wait-Rendering $running
            }
            $start = New-Object System.Diagnostics.ProcessStartInfo $photocraft
            # The quotes are escaped for the native command line; PhotoCraft receives plain JSON.
            $start.Arguments = 'run "{0}" --cmd image.imageSize --params "{{\"width\":{1},\"height\":{1}}}" --out "{2}"' -f $image.Source, $image.Size, $image.Output
            $start.UseShellExecute = $false
            $start.CreateNoWindow = $true
            $start.RedirectStandardOutput = $true
            $start.RedirectStandardError = $true
            $process = [System.Diagnostics.Process]::Start($start)
            [void] $process.StandardOutput.ReadToEndAsync()
            [void] $running.Add([pscustomobject] @{ Process = $process; ErrorText = $process.StandardError.ReadToEndAsync(); Output = $image.Output })
        }
        while ($running.Count -gt 0) {
            Wait-Rendering $running
        }
    }
    finally {
        # After a failure nothing may go on writing into the folder.
        foreach ($left in $running) {
            if (-not $left.Process.HasExited) { $left.Process.Kill() }
        }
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
    Export-Images @($sources | ForEach-Object {
            [pscustomobject] @{ Source = $_.FullName; Size = $size; Output = Join-Path $sizeFolder "$($_.BaseName).png" }
        })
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
    $images = @($applicationIconSizes | ForEach-Object {
            [pscustomobject] @{ Source = $source.FullName; Size = $_; Output = Join-Path $applicationFolder "$($source.BaseName)-$_.png" }
        })
    Export-Images $images
    $pngFiles = @($images | ForEach-Object { $_.Output })
    Write-IconFile -Path (Join-Path $applicationFolder "$($source.BaseName).ico") -Sizes $applicationIconSizes -PngFiles $pngFiles
}
if (Test-Path $finalFolder) {
    Remove-Item -Recurse -Force $finalFolder
}
Move-Item $exportFolder $finalFolder
Write-Host "Exported $($applicationSources.Count) program icons at $($applicationIconSizes.Count) sizes."
