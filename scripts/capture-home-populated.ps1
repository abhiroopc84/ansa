# Capture the populated Home (Favorites + Suggestions + Commands) with native
# geometry readback, using a fresh profile seeded while the launcher is stopped.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$binary = Join-Path $root 'target\debug\ansa-desktop.exe'
$out = Join-Path $root 'outputs\launcher-home\windows'
New-Item -ItemType Directory -Force $out | Out-Null
$profileRoot = Join-Path $env:LOCALAPPDATA ("Temp\opencode\ansa-home-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force $profileRoot | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class AnsaHomeCap {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int X,Y,R,B; }
    [DllImport("user32")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32")] public static extern bool SetProcessDPIAware();
    [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
}
'@
$null = [AnsaHomeCap]::SetProcessDPIAware()

function Start-Ansa([string] $dataDir) {
    $env:ANSA_DATA_DIR = $dataDir
    $p = Start-Process -FilePath $binary -ArgumentList '--opaque' -PassThru -RedirectStandardError (Join-Path $dataDir 'app.log')
    for ($i = 0; $i -lt 120; $i++) {
        $p.Refresh()
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 100
    }
    if ($p.MainWindowHandle -eq [IntPtr]::Zero) { throw 'ANSA window did not open' }
    Start-Sleep -Seconds 3
    $p
}

$p = $null
try {
    $profile = Join-Path $profileRoot 'profile'
    $p = Start-Ansa $profile
    Stop-Process -Id $p.Id -Force
    Start-Sleep -Milliseconds 500
    python (Join-Path $PSScriptRoot 'seed-home-history.py') $profile
    if ($LASTEXITCODE -ne 0) { throw 'could not seed the populated home' }

    $p = Start-Ansa $profile
    $p.Refresh()
    $b = [AnsaHomeCap+Rect]::new()
    if (-not [AnsaHomeCap]::GetWindowRect($p.MainWindowHandle, [ref]$b)) { throw 'geometry readback failed' }
    $g = [pscustomobject]@{ X = $b.X; Y = $b.Y; Width = ($b.R - $b.X); Height = ($b.B - $b.Y) }
    $bitmap = [Drawing.Bitmap]::new($g.Width, $g.Height)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $null = [AnsaHomeCap]::SetCursorPos($g.X + 40, $g.Y + ($g.Height - 14))
    Start-Sleep -Milliseconds 700
    $graphics.CopyFromScreen($g.X, $g.Y, 0, 0, $bitmap.Size)
    $bitmap.Save((Join-Path $out 'after-07-populated-home.png'))
    $graphics.Dispose()
    $bitmap.Dispose()
    $line = "GEOMETRY after-07-populated-home.png x={0} y={1} w={2} h={3}" -f $g.X, $g.Y, $g.Width, $g.Height
    $line | Out-File -FilePath (Join-Path $out 'after-geometry.txt') -Append -Encoding utf8
    Write-Output $line
    Stop-Process -Id $p.Id -Force
    $p = $null
    Write-Output 'PASS: populated home capture'
}
finally {
    Remove-Item Env:ANSA_DATA_DIR -ErrorAction SilentlyContinue
    if ($null -ne $p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force }
}
