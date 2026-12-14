# Ansa - Windows release packaging.
#
# Builds the launcher once in release mode, stages a portable directory, writes
# the portable ZIP, the SPDX inventory copy, SHA-256 checksums, a release
# manifest and (when Inno Setup is available) ANSA-Setup-<version>-x64.exe.
#
# All output goes to dist/. Nothing here publishes anything: uploading the
# artifacts is a separate, explicit step (see docs/RELEASING.md).
#
# Example:
#   pwsh -File scripts/release/package.ps1
#   pwsh -File scripts/release/package.ps1 -SkipInstaller -SmokeTest
#
# Exit code is non-zero when a gate fails, including a missing icon or version
# resource in the executable. A binary without those is not distributable.

[CmdletBinding()]
param(
    # Release version; defaults to the repository VERSION file.
    [string]$Version,
    # Skip `cargo build --release` and reuse an existing target.
    [switch]$SkipBuild,
    # Skip the Inno Setup installer even when ISCC.exe is available.
    [switch]$SkipInstaller,
    # Treat a missing Inno Setup compiler as an error instead of a skip.
    [switch]$RequireInstaller,
    # Resolve Cargo from the lockfile without network access.
    [switch]$Offline,
    # Run the packaged binary's native startup smoke test.
    [switch]$SmokeTest,
    # Keep dist/<staging> from a previous run instead of recreating it.
    [switch]$KeepStaging
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$dist = Join-Path $root 'dist'
$python = if ($env:PYTHON) { $env:PYTHON } else { 'python' }

# Authenticode signing is entirely optional. It happens here, before the ZIP and
# before SHA256SUMS.txt, so every hash in the release describes the bytes that
# were actually signed. Without the secrets nothing is signed and the release
# notes say so; nothing in this script claims SmartScreen reputation.
$signingPfx = $env:WINDOWS_SIGNING_PFX_BASE64
$signingPassword = $env:WINDOWS_SIGNING_PASSWORD
$signed = $false

function Resolve-SignTool {
    $candidate = (Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" `
        -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1)
    if ($candidate) { return $candidate.FullName }
    $command = Get-Command 'signtool.exe' -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    return $null
}

function Invoke-Sign {
    param([string]$Path)
    if (-not $signingPfx) { return }
    $signtool = Resolve-SignTool
    if (-not $signtool) { throw 'signing secrets are set but signtool.exe was not found' }
    $pfx = Join-Path ([IO.Path]::GetTempPath()) "ansa-signing-$([guid]::NewGuid()).pfx"
    try {
        [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($signingPfx))
        & $signtool sign /fd SHA256 /f $pfx /p $signingPassword /tr http://timestamp.digicert.com /td SHA256 $Path
        if ($LASTEXITCODE -ne 0) { throw "signtool failed for $Path with exit code $LASTEXITCODE" }
        $status = (Get-AuthenticodeSignature $Path).Status
        Write-Host "    signed $([IO.Path]::GetFileName($Path)): $status"
        if ($status -ne 'Valid') { throw "signature for $Path is $status, not Valid" }
        $script:signed = $true
    }
    finally {
        if (Test-Path $pfx) { Remove-Item $pfx -Force }
    }
}

function Invoke-Step {
    param([string]$Name, [scriptblock]$Body)
    Write-Host "==> $Name"
    & $Body
    if ($LASTEXITCODE -ne 0 -and $null -ne $LASTEXITCODE) {
        throw "$Name failed with exit code $LASTEXITCODE"
    }
}

Push-Location $root
try {
    # 1. One version, one place. The check also fails when VERSION and the
    #    Cargo workspace disagree, which would produce mismatched metadata.
    $releaseVersion = (& $python 'scripts/release/version.py' --print).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'version.py failed' }
    if ($Version) {
        if ($Version -ne $releaseVersion) {
            throw "requested version '$Version' does not match VERSION '$releaseVersion'"
        }
    }
    $windowsVersion = (& $python 'scripts/release/version.py' --print-windows).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'version.py --print-windows failed' }
    Invoke-Step 'Check version consistency' { & $python 'scripts/release/version.py' --check }

    # 2. The dependency inventory is a release artifact; it must be current.
    Invoke-Step 'Check dependency inventory' { & $python 'scripts/dependencies/inventory.py' --check }

    # 3. Build.
    if (-not $SkipBuild) {
        $cargoArgs = @('build', '--release', '--locked', '-p', 'ansa-desktop')
        if ($Offline) { $cargoArgs += '--offline' }
        Invoke-Step 'Build release launcher' { & cargo @cargoArgs }
    }
    $exe = Join-Path $root 'target/release/ansa-desktop.exe'
    if (-not (Test-Path $exe)) {
        throw "missing $exe; run without -SkipBuild or build the desktop first"
    }

    # 4. Verify the metadata users see in Explorer, the taskbar and Add/remove
    #    programs. build.rs skips the resource when the Windows SDK is absent,
    #    so packaging refuses to ship such a binary.
    $info = (Get-Item $exe).VersionInfo
    if ($info.ProductName -ne 'Ansa') {
        throw "target/release/ansa-desktop.exe has no Ansa version resource (ProductName='$($info.ProductName)'). Install the Windows SDK or set ANSA_RC, then rebuild."
    }
    if ($info.ProductVersion -ne $releaseVersion) {
        throw "executable ProductVersion '$($info.ProductVersion)' does not match VERSION '$releaseVersion'"
    }
    Write-Host "    product: $($info.ProductName) $($info.ProductVersion) / $($info.CompanyName)"

    # 5. Stage the portable directory.
    $stagingName = "ANSA-$releaseVersion-x64"
    $staging = Join-Path $dist $stagingName
    if (-not $KeepStaging) {
        if (Test-Path $staging) { Remove-Item -Recurse -Force $staging }
    }
    New-Item -ItemType Directory -Force -Path $staging | Out-Null
    Copy-Item $exe (Join-Path $staging 'ansa-desktop.exe') -Force
    foreach ($file in 'LICENSE', 'PRIVACY.md', 'THIRD_PARTY_NOTICES.md', 'CHANGELOG.md') {
        $source = Join-Path $root $file
        if (Test-Path $source) { Copy-Item $source $staging -Force }
    }
    Copy-Item (Join-Path $root 'installer/README-FIRST.txt') $staging -Force
    Invoke-Sign (Join-Path $staging 'ansa-desktop.exe')

    # 6. Portable ZIP. Entries are written by hand so they always use forward
    #    slashes; Compress-Archive writes backslashes under Windows PowerShell.
    $zipPath = Join-Path $dist "$stagingName-portable.zip"
    if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
    Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $zipStream = [System.IO.File]::Open($zipPath, [System.IO.FileMode]::Create)
    try {
        $archive = New-Object System.IO.Compression.ZipArchive(
            $zipStream, [System.IO.Compression.ZipArchiveMode]::Create)
        try {
            Get-ChildItem -Recurse -File $staging | ForEach-Object {
                $relative = $_.FullName.Substring($staging.Length + 1).Replace('\', '/')
                $entry = $archive.CreateEntry("$stagingName/$relative",
                    [System.IO.Compression.CompressionLevel]::Optimal)
                $entry.LastWriteTime = $_.LastWriteTime
                $input = [System.IO.File]::OpenRead($_.FullName)
                try {
                    $output = $entry.Open()
                    try { $input.CopyTo($output) } finally { $output.Dispose() }
                } finally { $input.Dispose() }
            }
        } finally { $archive.Dispose() }
    } finally { $zipStream.Dispose() }
    Write-Host "    $(Split-Path $zipPath -Leaf): $([math]::Round((Get-Item $zipPath).Length / 1MB, 2)) MB"

    # 7. SBOM: the SPDX inventory generated from Cargo.lock, shipped beside the
    #    binaries. It is an inventory, not a legal clearance (see docs).
    Copy-Item (Join-Path $root 'docs/build/dependency-inventory.spdx.json') `
        (Join-Path $dist "ANSA-$releaseVersion-sbom.spdx.json") -Force

    # 8. Installer.
    $installer = $null
    if (-not $SkipInstaller) {
        # Resolve ISCC.exe: PATH first, then the per-user and machine installs.
        # Note the explicit arrays: indexing a bare string would return a
        # character, which is exactly the kind of bug that silently builds
        # nothing.
        $isccPath = $null
        $onPath = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
        if ($onPath -and $onPath.Source) { $isccPath = $onPath.Source }
        if (-not $isccPath) {
            $candidates = @(
                (Join-Path $env:LOCALAPPDATA 'Programs/Inno Setup 6/ISCC.exe'),
                (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe'),
                (Join-Path $env:ProgramFiles 'Inno Setup 6/ISCC.exe')
            )
            foreach ($candidate in $candidates) {
                if ($candidate -and (Test-Path -LiteralPath $candidate)) {
                    $isccPath = $candidate
                    break
                }
            }
        }
        if ($isccPath) {
            Write-Host "==> Build installer ($isccPath)"
            & $isccPath "/DAppVersion=$releaseVersion" `
                "/DAppVersionNumeric=$windowsVersion" `
                "/DSourceDir=$staging" "/DOutputDir=$dist" `
                (Join-Path $root 'installer/ansa.iss')
            if ($LASTEXITCODE -ne 0) { throw "ISCC.exe failed with exit code $LASTEXITCODE" }
            $installer = Join-Path $dist "ANSA-Setup-$releaseVersion-x64.exe"
            if (-not (Test-Path -LiteralPath $installer)) {
                throw "ISCC.exe reported success but $installer is missing"
            }
            # Inno Setup writes the numeric AppVersionNumeric into the version
            # fields and the display string into AppVerName, so compare the
            # numeric form (the fields are fixed width, hence the trim).
            $installerInfo = (Get-Item -LiteralPath $installer).VersionInfo
            $installerVersion = "$($installerInfo.ProductVersion)".Trim()
            if ($installerInfo.ProductName -notmatch 'Ansa') {
                throw "installer ProductName '$($installerInfo.ProductName)' does not name Ansa"
            }
            if ($installerVersion -ne $windowsVersion) {
                throw "installer ProductVersion '$installerVersion' does not match the expected '$windowsVersion'"
            }
            Invoke-Sign $installer
            Write-Host "    $(Split-Path $installer -Leaf): $([math]::Round((Get-Item $installer).Length / 1MB, 2)) MB"
        }
        else {
            $message = 'Inno Setup 6 (ISCC.exe) was not found; the installer was skipped. Install it with: winget install JRSoftware.InnoSetup'
            if ($RequireInstaller) { throw $message }
            Write-Warning $message
        }
    }

    # 9. Smoke test the packaged binary, not the development build.
    if ($SmokeTest) {
        Write-Host '==> Native startup smoke (opens and closes a real window)'
        & (Join-Path $staging 'ansa-desktop.exe') '--smoke-test'
        if ($LASTEXITCODE -ne 0) { throw "packaged smoke test failed with exit code $LASTEXITCODE" }
    }

    # 10. Checksums and a machine-readable manifest.
    $artifacts = Get-ChildItem -File $dist |
        Where-Object { $_.Name -ne 'SHA256SUMS.txt' -and $_.Name -ne 'release-manifest.json' } |
        Sort-Object Name
    $lines = foreach ($file in $artifacts) {
        $hash = (Get-FileHash -Algorithm SHA256 -Path $file.FullName).Hash.ToLowerInvariant()
        "$hash  $($file.Name)"
    }
    $sumsPath = Join-Path $dist 'SHA256SUMS.txt'
    Set-Content -Path $sumsPath -Value $lines -Encoding ascii -NoNewline:$false
    Write-Host "    SHA256SUMS.txt: $($artifacts.Count) artifact(s)"

    $commit = (& git rev-parse HEAD 2>$null)
    if ($LASTEXITCODE -ne 0) { $commit = 'unknown' }
    $dirty = $false
    & git diff --quiet 2>$null
    if ($LASTEXITCODE -ne 0) { $dirty = $true }
    $rustc = (& rustc --version 2>$null)
    $manifest = [ordered]@{
        product      = 'Ansa'
        version      = $releaseVersion
        windowsVersion = $windowsVersion
        channel      = if ($releaseVersion -match '-') { ($releaseVersion -split '-')[-1] } else { 'stable' }
        commit       = $commit.Trim()
        dirtyWorktree = $dirty
        signed       = [bool]$signed
        target       = 'x86_64-pc-windows-msvc'
        toolchain    = $rustc.Trim()
        builtAtUtc   = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        artifacts    = @(foreach ($file in $artifacts) {
            [ordered]@{
                name   = $file.Name
                bytes  = $file.Length
                sha256 = (Get-FileHash -Algorithm SHA256 -Path $file.FullName).Hash.ToLowerInvariant()
            }
        })
    }
    $manifest | ConvertTo-Json -Depth 5 |
        Set-Content -Path (Join-Path $dist 'release-manifest.json') -Encoding utf8

    Write-Host ''
    Write-Host "Packaged Ansa $releaseVersion into $dist"
    Get-ChildItem -File $dist | ForEach-Object {
        Write-Host ("    {0,-46} {1,10:N0} bytes" -f $_.Name, $_.Length)
    }
}
finally {
    Pop-Location
}
