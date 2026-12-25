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
# A source that holds no drawing renders without any error to images that show nothing, and the icon would be an empty
# place in the window. So every exported image is looked at: when one has no visible pixel, the export stops, names every
# such icon, and leaves the folder exported before as it is (STARTBAR-007). The images are read with System.Drawing,
# which PowerShell has on Windows, where build/install-tools.ps1 installs PhotoCraft.
# The pictures of the kinds of projects (NEWPROJ-070) have their own sources in assets/icons/source/project-kinds/, drawn on a
# 28 x 28 grid, the size at which they are shown. They are exported to assets/icons/exported/project-kinds/<size>/<name>.png at
# 28, 35, 42, 56 and 84 pixels, for the 100%, 125%, 150%, 200% and 300% display scales. The marks of the languages, which are
# laid over them, are sources of the same size beside them.
# The program icon (MAINWIN-037) has its own sources in assets/icons/source/application/, drawn on a 256 x 256 grid. Each
# is exported at the sizes Windows asks a program icon for and packed into assets/icons/exported/application/<name>.ico,
# which the build scripts of the desktop app and the command-line app embed in their executables.

$ErrorActionPreference = 'Stop'

$iconSizes = @(8, 10, 12, 16, 20, 24, 32, 48)
$projectKindIconSizes = @(28, 35, 42, 56, 84)
$applicationIconSizes = @(16, 20, 24, 32, 40, 48, 64, 256)

. (Join-Path $PSScriptRoot 'environment.ps1')

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$sourceFolder = Join-Path (Join-Path (Join-Path $repositoryRoot 'assets') 'icons') 'source'
$finalFolder = Join-Path (Join-Path (Join-Path $repositoryRoot 'assets') 'icons') 'exported'
$exportFolder = "$finalFolder.new"
$projectKindSourceFolder = Join-Path $sourceFolder 'project-kinds'
$applicationSourceFolder = Join-Path $sourceFolder 'application'

$photocraft = (Get-Command photocraft-cli -CommandType Application | Select-Object -First 1).Source
# Half of the processors, so that the computer stays usable and a build beside it goes on.
$maximumRunning = [Math]::Max(1, [Math]::Floor([Environment]::ProcessorCount / 2))

Add-Type -AssemblyName System.Drawing
# The rendered images that show nothing, each as the object that Export-Images was given for it.
$emptyImages = New-Object System.Collections.ArrayList

# Tells whether the image file at `$Path` shows nothing: every pixel of it is fully transparent.
function Test-ImageIsEmpty {
    param([string] $Path)
    $bitmap = New-Object System.Drawing.Bitmap $Path
    try {
        $area = New-Object System.Drawing.Rectangle 0, 0, $bitmap.Width, $bitmap.Height
        $pixels = $bitmap.LockBits($area, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        try {
            $bytes = New-Object byte[] ($pixels.Stride * $pixels.Height)
            [System.Runtime.InteropServices.Marshal]::Copy($pixels.Scan0, $bytes, 0, $bytes.Length)
        }
        finally {
            $bitmap.UnlockBits($pixels)
        }
    }
    finally {
        # This also lets go of the file, which is moved with its folder at the end.
        $bitmap.Dispose()
    }
    # A pixel is four bytes, and the last of them is its opacity.
    for ($index = 3; $index -lt $bytes.Length; $index += 4) {
        if ($bytes[$index] -ne 0) { return $false }
    }
    return $true
}

# Waits until one of the renderings in `$Running` has ended, stops the script if it failed, takes it off the list, and
# notes its image when that shows nothing.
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
    if ($exitCode -ne 0 -or -not (Test-Path -LiteralPath $ended.Image.Output)) {
        throw "PhotoCraft could not render $($ended.Image.Output): exit code $exitCode. $errorText"
    }
    if (Test-ImageIsEmpty $ended.Image.Output) {
        [void] $script:emptyImages.Add($ended.Image)
    }
}

# Renders images, each an object with the name of its Icon, the path of its Source, its Size in pixels and the path of
# its Output.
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
            [void] $running.Add([pscustomobject] @{ Process = $process; ErrorText = $process.StandardError.ReadToEndAsync(); Image = $image })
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
            [pscustomobject] @{ Icon = $_.BaseName; Source = $_.FullName; Size = $size; Output = Join-Path $sizeFolder "$($_.BaseName).png" }
        })
    Write-Host "Exported $($sources.Count) icons at $size pixels."
}

$projectKindSources = @(Get-ChildItem -Path $projectKindSourceFolder -Filter '*.pcraft' | Sort-Object Name)
if ($projectKindSources.Count -eq 0) {
    throw "No sources of the kinds of projects found in $projectKindSourceFolder."
}
foreach ($size in $projectKindIconSizes) {
    $sizeFolder = Join-Path (Join-Path $exportFolder 'project-kinds') "$size"
    New-Item -ItemType Directory -Force -Path $sizeFolder | Out-Null
    Export-Images @($projectKindSources | ForEach-Object {
            [pscustomobject] @{
                Icon = "project-kinds/$($_.BaseName)"; Source = $_.FullName; Size = $size; Output = Join-Path $sizeFolder "$($_.BaseName).png"
            }
        })
    Write-Host "Exported $($projectKindSources.Count) pictures of kinds of projects at $size pixels."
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
            [pscustomobject] @{
                Icon = "application/$($source.BaseName)"; Source = $source.FullName; Size = $_
                Output = Join-Path $applicationFolder "$($source.BaseName)-$_.png"
            }
        })
    Export-Images $images
    $pngFiles = @($images | ForEach-Object { $_.Output })
    Write-IconFile -Path (Join-Path $applicationFolder "$($source.BaseName).ico") -Sizes $applicationIconSizes -PngFiles $pngFiles
}

# Nothing that shows nothing takes the place of the icons exported before (STARTBAR-007).
if ($emptyImages.Count -gt 0) {
    $emptyIcons = @($emptyImages | Group-Object Icon | Sort-Object Name | ForEach-Object {
            $emptySizes = @($_.Group | ForEach-Object { $_.Size } | Sort-Object) -join ', '
            "  $($_.Name) (at $emptySizes pixels)"
        })
    throw ("$($emptyIcons.Count) icon(s) were exported without a single visible pixel:`n" + ($emptyIcons -join "`n") +
        "`nTheir sources in $sourceFolder hold nothing that shows. Draw them and export again. " +
        'The icons exported before are left as they were.')
}
if (Test-Path $finalFolder) {
    Remove-Item -Recurse -Force $finalFolder
}
Move-Item $exportFolder $finalFolder
Write-Host "Exported $($applicationSources.Count) program icons at $($applicationIconSizes.Count) sizes."
