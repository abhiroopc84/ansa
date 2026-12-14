# Capture glass (glossy) launcher states with native geometry readback.
#
# Runs the app without --opaque so the desktop backdrop shows through, then
# captures Home, the Action Panel overlay and a long search, printing the native
# rectangle for each state.
param([switch] $Light)
$ErrorActionPreference = 'Stop'
$prefix = if ($Light) { 'glass-light-' } else { 'glass-' }
$root = Split-Path $PSScriptRoot -Parent
$binary = Join-Path $root 'target\debug\ansa-desktop.exe'
$out = Join-Path $root 'outputs\launcher-home\windows'
New-Item -ItemType Directory -Force $out | Out-Null
$profileRoot = Join-Path $env:LOCALAPPDATA ("Temp\opencode\ansa-glass-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force $profileRoot | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class GlassCap {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int X,Y,R,B; }
    [DllImport("user32")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32")] public static extern bool SetProcessDPIAware();
    [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
}
'@
$null = [GlassCap]::SetProcessDPIAware()

function Start-Ansa([string] $dataDir) {
    $env:ANSA_DATA_DIR = $dataDir
    $start = @{
        FilePath = $binary
        PassThru = $true
        RedirectStandardError = (Join-Path $dataDir 'app.log')
    }
    if ($Light) { $start.ArgumentList = '--light' }
    $p = Start-Process @start
    for ($i = 0; $i -lt 120; $i++) {
        $p.Refresh()
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 100
    }
    if ($p.MainWindowHandle -eq [IntPtr]::Zero) { throw 'ANSA window did not open' }
    Start-Sleep -Seconds 3
    # A launcher stays above other windows; the desktop behind it is the point of
    # this fixture, so only raise the frame, never cover the backdrop.
    $null = [GlassCap]::SetWindowPos($p.MainWindowHandle, [IntPtr](-1), 0, 0, 0, 0, 0x0001 -bor 0x0002)
    Start-Sleep -Milliseconds 400
    $p
}

function Get-Geometry($p) {
    $p.Refresh()
    if ($p.MainWindowHandle -eq [IntPtr]::Zero) { return $null }
    $b = [GlassCap+Rect]::new()
    if (-not [GlassCap]::GetWindowRect($p.MainWindowHandle, [ref]$b)) { return $null }
    [pscustomobject]@{ X = $b.X; Y = $b.Y; Width = ($b.R - $b.X); Height = ($b.B - $b.Y) }
}

function Save-Window($p, [string] $name) {
    $g = Get-Geometry $p
    if ($null -eq $g) {
        Write-Output ("GEOMETRY {0} unavailable (launcher hidden)" -f $name)
        return
    }
    $bitmap = [Drawing.Bitmap]::new($g.Width, $g.Height)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $null = [GlassCap]::SetCursorPos(($g.X + 24), ($g.Y + $g.Height - 16))
    Start-Sleep -Milliseconds 500
    $graphics.CopyFromScreen($g.X, $g.Y, 0, 0, $bitmap.Size)
    $bitmap.Save((Join-Path $out $name))
    $graphics.Dispose()
    $bitmap.Dispose()
    Write-Output ("GEOMETRY {0} x={1} y={2} w={3} h={4}" -f $name, $g.X, $g.Y, $g.Width, $g.Height)
}

function Send-Char($p, [char] $letter) {
    $p.Refresh()
    $null = [GlassCap]::PostMessage($p.MainWindowHandle, 0x0102, [IntPtr][int]$letter, [IntPtr]0)
    Start-Sleep -Milliseconds 850
}

function Send-Key($p, [int] $virtualKey) {
    $p.Refresh()
    $h = $p.MainWindowHandle
    $null = [GlassCap]::PostMessage($h, 0x0100, [IntPtr]$virtualKey, [IntPtr]0)
    $null = [GlassCap]::PostMessage($h, 0x0101, [IntPtr]$virtualKey, [IntPtr]0)
    Start-Sleep -Milliseconds 850
}

$bright = $null
$p = $null
try {
    $p = Start-Ansa (Join-Path $profileRoot 'profile')
    Save-Window $p ($prefix + '01-home.png')

    # The Actions button sits at the right end of the footer.
    $g = Get-Geometry $p
    $null = [GlassCap]::SetCursorPos(($g.X + $g.Width - 58), ($g.Y + $g.Height - 21))
    Start-Sleep -Milliseconds 250
    [GlassCap]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    [GlassCap]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 900
    Save-Window $p ($prefix + '02-actions-panel.png')

    Send-Key $p 0x1B
    Send-Char $p 'c'
    Save-Window $p ($prefix + '03-search.png')

    # Worst case for hairline contrast: a bright application behind a dark
    # translucent panel. A maximised white window stands in for one.
    $bright = Start-Process -FilePath 'powershell' -PassThru -WindowStyle Hidden `
        -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'bright-backdrop.ps1'))
    Start-Sleep -Seconds 3
    $null = [GlassCap]::SetWindowPos($p.MainWindowHandle, [IntPtr](-1), 0, 0, 0, 0, 0x0001 -bor 0x0002)
    Start-Sleep -Milliseconds 600
    Save-Window $p ($prefix + '04-search-bright-desktop.png')

    Stop-Process -Id $p.Id -Force
    $p = $null
    Write-Output 'PASS: glass captures'
}
finally {
    Remove-Item Env:ANSA_DATA_DIR -ErrorAction SilentlyContinue
    if ($null -ne $p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    if ($null -ne $bright -and -not $bright.HasExited) { Stop-Process -Id $bright.Id -Force }
}
