# Installs every tool Rustide needs into tools/, at the versions pinned below. Safe to run again: it installs what is
# missing or at another version, and leaves the rest alone.
#     .\build\install-tools.ps1
# The stable Rust toolchain and its components come from rust-toolchain.toml. Formatting also needs a nightly rustfmt.
# Downloads and build files go in temp/, which can be deleted afterwards.

$ErrorActionPreference = 'Stop'
# Invoke-WebRequest is many times slower while it draws a progress bar.
$ProgressPreference = 'SilentlyContinue'

$cargoToolVersions = [ordered]@{
    'cargo-deny'     = '0.22.3'
    'cargo-llvm-cov' = '0.9.4'
    'cargo-nextest'  = '0.9.154'
}
$photocraftVersion = '0.24.6'
$dotnetSdkVersion = '11.0.101'
$netcoredbgVersion = '3.2.0-1092'
# The SHA-256 hashes of that release's archives, as its page at github.com/Samsung/netcoredbg/releases gives them.
# build/build-linux.ps1 reads the version and the Linux hash from here.
$netcoredbgWindowsX64Hash = '3c410a45fa502415203a94fcb88654af65bf8e3dac158a5527a722e7a6b9274a'
$netcoredbgLinuxX64Hash = '080eb3b2d2152465f599d3b33d1ee6e747794e11cc0a3773ec689f5e5f2c5afa'
# Coverlet's collector, a package of nuget.org. The hash is of the package as nuget.org gives it; ADR 0010 says what is to be
# tried out again when the version changes. build/build-linux.ps1 reads both from here.
$coverletVersion = '10.1.1'
$coverletHash = '1743b4cc31e70339ba7a0102a4cfcf1b630fb9521a55da60393519572461d5c2'

. (Join-Path $PSScriptRoot 'environment.ps1')

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$toolsFolder = Join-Path $repositoryRoot 'tools'
$temporaryFolder = Join-Path (Join-Path $repositoryRoot 'temp') 'install-tools'
New-Item -ItemType Directory -Force -Path $toolsFolder, $temporaryFolder | Out-Null
$isOnWindows = $env:OS -eq 'Windows_NT'
if (-not $isOnWindows) {
    throw 'install-tools.ps1 supports Windows only. Installing on Linux and macOS is not implemented.'
}
$architecture = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' }

# Runs a native command and stops the script when it fails. Error output from native commands is not treated as a
# failure by itself, because cargo and rustup report progress on it.
function Invoke-NativeCommand {
    param([string] $Command, [string[]] $Arguments)
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & $Command @Arguments
    $exitCode = $LASTEXITCODE
    $ErrorActionPreference = $previousPreference
    if ($exitCode -ne 0) {
        throw "$Command $($Arguments -join ' ') failed with exit code $exitCode."
    }
}

# Installs rustup into tools/ unless it is already there.
function Install-Rustup {
    if (Test-Path (Join-Path $env:CARGO_HOME 'bin\rustup.exe')) {
        Write-Host 'rustup is already installed.'
        return
    }
    $rustupTarget = if ($architecture -eq 'arm64') { 'aarch64-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
    $installerPath = Join-Path $temporaryFolder 'rustup-init.exe'
    Invoke-WebRequest -Uri "https://static.rust-lang.org/rustup/dist/$rustupTarget/rustup-init.exe" -OutFile $installerPath
    Invoke-NativeCommand $installerPath @('-y', '--no-modify-path', '--default-toolchain', 'none', '--profile', 'minimal')
}

# Installs the toolchain rust-toolchain.toml names, with the standard library for Linux, so that code for Linux can be checked
# on Windows too (cargo check --target x86_64-unknown-linux-gnu), and the nightly toolchain with rustfmt only.
function Install-RustToolchains {
    Push-Location $repositoryRoot
    try {
        Invoke-NativeCommand 'rustup' @('toolchain', 'install')
        Invoke-NativeCommand 'rustup' @('target', 'add', 'x86_64-unknown-linux-gnu')
        Invoke-NativeCommand 'rustup' @('toolchain', 'install', 'nightly', '--profile', 'minimal', '--component', 'rustfmt')
    }
    finally {
        Pop-Location
    }
}

# Installs each cargo tool at its pinned version. Cargo skips a tool that is already installed at that version.
function Install-CargoTools {
    $buildFolder = Join-Path $temporaryFolder 'cargo-build'
    foreach ($toolName in $cargoToolVersions.Keys) {
        Invoke-NativeCommand 'cargo' @('install', '--locked', '--target-dir', $buildFolder, "$toolName@$($cargoToolVersions[$toolName])")
    }
}

# Installs the .NET SDK into tools/dotnet/, replacing any other version there. The archive is checked against the
# SHA-512 hash that Microsoft publishes for it in the release metadata.
function Install-DotnetSdk {
    $dotnetFolder = Join-Path $toolsFolder 'dotnet'
    if (Test-Path (Join-Path (Join-Path $dotnetFolder 'sdk') $dotnetSdkVersion)) {
        Write-Host ".NET SDK $dotnetSdkVersion is already installed."
        return
    }
    $channel = ($dotnetSdkVersion -split '\.')[0..1] -join '.'
    $releaseMetadata = Invoke-RestMethod -Uri "https://builds.dotnet.microsoft.com/dotnet/release-metadata/$channel/releases.json"
    $sdkRelease = @($releaseMetadata.releases | ForEach-Object { $_.sdks } | Where-Object { $_.version -eq $dotnetSdkVersion }) | Select-Object -First 1
    if ($null -eq $sdkRelease) {
        throw ".NET SDK $dotnetSdkVersion is not in the release metadata of channel $channel."
    }
    $archiveName = "dotnet-sdk-$dotnetSdkVersion-win-$architecture.zip"
    $archiveFile = @($sdkRelease.files | Where-Object { $_.name -eq "dotnet-sdk-win-$architecture.zip" }) | Select-Object -First 1
    if ($null -eq $archiveFile) {
        throw "The release metadata lists no $archiveName."
    }
    $archivePath = Join-Path $temporaryFolder $archiveName
    Invoke-WebRequest -Uri $archiveFile.url -OutFile $archivePath
    $actualHash = (Get-FileHash -Path $archivePath -Algorithm SHA512).Hash
    if ($actualHash -ne $archiveFile.hash) {
        Remove-Item -Force $archivePath
        throw "$archiveName does not match the SHA-512 hash in the release metadata."
    }
    if (Test-Path $dotnetFolder) {
        Remove-Item -Recurse -Force $dotnetFolder
    }
    Expand-Archive -Path $archivePath -DestinationPath $dotnetFolder
}

# Installs the portable PhotoCraft release into tools/photocraft/, replacing any other version there.
function Install-Photocraft {
    $photocraftFolder = Join-Path $toolsFolder 'photocraft'
    $versionMarkerPath = Join-Path $photocraftFolder 'rustide-installed-version.txt'
    if ((Test-Path $versionMarkerPath) -and ((Get-Content $versionMarkerPath -Raw).Trim() -eq $photocraftVersion)) {
        Write-Host "PhotoCraft $photocraftVersion is already installed."
        return
    }
    $archiveName = "photocraft-$photocraftVersion-windows-$architecture-portable.zip"
    $archivePath = Join-Path $temporaryFolder $archiveName
    $extractFolder = Join-Path $temporaryFolder 'photocraft'
    Invoke-WebRequest -Uri "https://github.com/storytold/photocraft/releases/download/v$photocraftVersion/$archiveName" -OutFile $archivePath
    if (Test-Path $extractFolder) {
        Remove-Item -Recurse -Force $extractFolder
    }
    Expand-Archive -Path $archivePath -DestinationPath $extractFolder
    # The archive holds either the files themselves or a single folder that holds them.
    $extractedItems = @(Get-ChildItem $extractFolder)
    $contentFolder = if ($extractedItems.Count -eq 1 -and $extractedItems[0].PSIsContainer) { $extractedItems[0].FullName } else { $extractFolder }
    if (Test-Path $photocraftFolder) {
        Remove-Item -Recurse -Force $photocraftFolder
    }
    Move-Item -Path $contentFolder -Destination $photocraftFolder
    Set-Content -Path $versionMarkerPath -Value $photocraftVersion -Encoding ascii
}

# Installs netcoredbg, the debugger that Rustide runs as a process of its own, into tools/netcoredbg/, replacing any
# other version there. The archive is checked against the SHA-256 hash pinned above. build/environment.ps1 tells a
# Rustide that is started from the repository where it is, and build/build-rustide.ps1 copies it beside the executables.
function Install-Netcoredbg {
    if ($architecture -ne 'x64') {
        Write-Warning "netcoredbg $netcoredbgVersion has no build for Windows on $architecture. It is not installed, and Rustide cannot debug on this machine."
        return
    }
    $netcoredbgFolder = Join-Path $toolsFolder 'netcoredbg'
    $versionMarkerPath = Join-Path $netcoredbgFolder 'rustide-installed-version.txt'
    if ((Test-Path $versionMarkerPath) -and ((Get-Content $versionMarkerPath -Raw).Trim() -eq $netcoredbgVersion)) {
        Write-Host "netcoredbg $netcoredbgVersion is already installed."
        return
    }
    $archiveName = 'netcoredbg-win64.zip'
    $archivePath = Join-Path $temporaryFolder "netcoredbg-$netcoredbgVersion-win64.zip"
    $extractFolder = Join-Path $temporaryFolder 'netcoredbg'
    Invoke-WebRequest -Uri "https://github.com/Samsung/netcoredbg/releases/download/$netcoredbgVersion/$archiveName" -OutFile $archivePath
    $actualHash = (Get-FileHash -Path $archivePath -Algorithm SHA256).Hash
    if ($actualHash -ne $netcoredbgWindowsX64Hash) {
        Remove-Item -Force $archivePath
        throw "$archiveName of netcoredbg $netcoredbgVersion does not match the SHA-256 hash pinned in install-tools.ps1."
    }
    if (Test-Path $extractFolder) {
        Remove-Item -Recurse -Force $extractFolder
    }
    Expand-Archive -Path $archivePath -DestinationPath $extractFolder
    # The archive holds a single folder, netcoredbg, with the program and the libraries it loads.
    $contentFolder = Join-Path $extractFolder 'netcoredbg'
    if (-not (Test-Path (Join-Path $contentFolder 'netcoredbg.exe'))) {
        throw "$archiveName of netcoredbg $netcoredbgVersion holds no netcoredbg\netcoredbg.exe."
    }
    if (Test-Path $netcoredbgFolder) {
        Remove-Item -Recurse -Force $netcoredbgFolder
    }
    Move-Item -Path $contentFolder -Destination $netcoredbgFolder
    Set-Content -Path $versionMarkerPath -Value $netcoredbgVersion -Encoding ascii
}

# Installs Coverlet's collector, which takes the code coverage of a test run in the processes of that run, into
# tools/coverlet/, replacing any other version there: its build for .NET 8, which also serves every later version, and the
# one for .NET Standard 2.0, for tests of the .NET Framework. The package is checked against the SHA-256 hash pinned above.
# build/environment.ps1 tells a Rustide that is started from the repository where it is, and build/build-rustide.ps1 copies it
# beside the executables.
function Install-Coverlet {
    $coverletFolder = Join-Path $toolsFolder 'coverlet'
    $versionMarkerPath = Join-Path $coverletFolder 'rustide-installed-version.txt'
    if ((Test-Path $versionMarkerPath) -and ((Get-Content $versionMarkerPath -Raw).Trim() -eq $coverletVersion)) {
        Write-Host "Coverlet $coverletVersion is already installed."
        return
    }
    $archivePath = Join-Path $temporaryFolder "coverlet.collector-$coverletVersion.zip"
    $extractFolder = Join-Path $temporaryFolder 'coverlet'
    Invoke-WebRequest -Uri "https://api.nuget.org/v3-flatcontainer/coverlet.collector/$coverletVersion/coverlet.collector.$coverletVersion.nupkg" -OutFile $archivePath -UseBasicParsing
    $actualHash = (Get-FileHash -Path $archivePath -Algorithm SHA256).Hash
    if ($actualHash -ne $coverletHash) {
        Remove-Item -Force $archivePath
        throw "coverlet.collector $coverletVersion does not match the SHA-256 hash pinned in install-tools.ps1."
    }
    if (Test-Path $extractFolder) {
        Remove-Item -Recurse -Force $extractFolder
    }
    Expand-Archive -Path $archivePath -DestinationPath $extractFolder
    if (Test-Path $coverletFolder) {
        Remove-Item -Recurse -Force $coverletFolder
    }
    foreach ($framework in 'net8.0', 'netstandard2.0') {
        $source = Join-Path (Join-Path $extractFolder 'build') $framework
        if (-not (Test-Path (Join-Path $source 'coverlet.collector.dll'))) {
            throw "coverlet.collector $coverletVersion holds no build for $framework."
        }
        $destination = Join-Path $coverletFolder $framework
        New-Item -ItemType Directory -Force -Path $destination | Out-Null
        # Without the texts in other languages, the symbols and what only a project needs that refers to the package.
        Get-ChildItem $source -File | Where-Object { $_.Name -like '*.dll' -or $_.Name -like '*.deps.json' } | Copy-Item -Destination $destination
        $runtimes = Join-Path $source 'runtimes'
        if (Test-Path $runtimes) {
            Copy-Item -Recurse $runtimes $destination
        }
    }
    Set-Content -Path $versionMarkerPath -Value $coverletVersion -Encoding ascii
}

Install-Rustup
Install-RustToolchains
Install-CargoTools
Install-DotnetSdk
Install-Photocraft
Install-Netcoredbg
Install-Coverlet
Write-Host 'Every tool is installed in tools/.'
