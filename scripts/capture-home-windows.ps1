# Capture native Windows launcher states with independent HWND readback.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$binary = Join-Path $root 'target\debug\ansa-desktop.exe'
$out = Join-Path $root 'outputs\launcher-home\windows'
New-Item -ItemType Directory -Force $out | Out-Null
$profileRoot = Join-Path $env:LOCALAPPDATA ("Temp\opencode\ansa-home-capture-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force $profileRoot | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class AnsaCapture {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int X,Y,R,B; }
    [DllImport("user32")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32")] public static extern bool SetProcessDPIAware();
    [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
}
'@

$null = [AnsaCapture]::SetProcessDPIAware()

function Start-Ansa([string] $dataDir) {
    $env:ANSA_DATA_DIR = $dataDir
    $p = Start-Process -FilePath $binary -ArgumentList '--opaque' -PassThru -RedirectStandardError (Join-Path $dataDir 'app.log')
    for ($i = 0; $i -lt 100; $i++) {
        $p.Refresh()
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 100
    }
    if ($p.MainWindowHandle -eq [IntPtr]::Zero) { throw 'ANSA window did not open' }
    Start-Sleep -Seconds 3
    $shell = New-Object -ComObject WScript.Shell
    $null = $shell.AppActivate($p.Id)
    $null = [AnsaCapture]::SetForegroundWindow($p.MainWindowHandle)
    Start-Sleep -Milliseconds 600
    $p
}

function Stop-Ansa($p) {
    try {
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
        $p.WaitForExit(5000) | Out-Null
    } catch {}
    Remove-Item Env:ANSA_DATA_DIR -ErrorAction SilentlyContinue
}

function Save-Window($p, [string] $name) {
    $p.Refresh()
    $bounds = [AnsaCapture+Rect]::new()
    if (-not [AnsaCapture]::GetWindowRect($p.MainWindowHandle, [ref]$bounds)) {
        throw 'Native geometry readback failed'
    }
    $width = $bounds.R - $bounds.X
    $height = $bounds.B - $bounds.Y
    $bitmap = [Drawing.Bitmap]::new($width, $height)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $null = [AnsaCapture]::SetCursorPos($bounds.X + 300, $bounds.Y + 30)
    Start-Sleep -Milliseconds 700
    # The launcher is foreground and frameless. Reading the desktop is more
    # reliable than PrintWindow for DirectComposition surfaces.
    $graphics.CopyFromScreen($bounds.X, $bounds.Y, 0, 0, $bitmap.Size)
    $bitmap.Save((Join-Path $out $name))
    $graphics.Dispose()
    $bitmap.Dispose()
    Write-Output ("{0}: {1},{2} {3}x{4}" -f $name, $bounds.X, $bounds.Y, $width, $height)
}

function Set-LauncherSettings([string] $dataDir, [string] $preferences, [string] $history) {
    $wslPath = '/mnt/' + $dataDir.Substring(0, 1).ToLowerInvariant() + '/' + ($dataDir.Substring(3) -replace '\\', '/')
    $db = "$wslPath/ansa.sqlite"
    $prefsJson = $preferences.Replace("'", "''")
    $historyJson = $history.Replace("'", "''")
    $sql = "INSERT INTO settings(key,value_json,revision,updated_at) VALUES('launcher_preferences','$prefsJson',1,strftime('%s','now')) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, revision=settings.revision+1, updated_at=excluded.updated_at;"
    if ($history) {
        $sql += "INSERT INTO settings(key,value_json,revision,updated_at) VALUES('launcher_history','$historyJson',1,strftime('%s','now')) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, revision=settings.revision+1, updated_at=excluded.updated_at;"
    }
    $sql | & wsl sqlite3 $db
    if ($LASTEXITCODE -ne 0) { throw 'Could not seed launcher settings' }
}

try {
    $profile = Join-Path $profileRoot 'expanded'
    $p = Start-Ansa $profile
    Save-Window $p '02-expanded-home.png'
    Stop-Ansa $p

    # Compact search-only
    Set-LauncherSettings $profile '{"type":"launcher_preferences","value":{"window_mode":"compact"}}' ''
    $p = Start-Ansa $profile
    Save-Window $p '03-compact-search-only.png'
    Stop-Ansa $p

    $hour = [int64]([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() / 3600)
    $history = '{"type":"launcher_history","value":{"favorites":["builtin:settings","builtin:about"],"usage":{"builtin:about":{"count":4,"last_used_hour":' + $hour + '},"builtin:settings":{"count":2,"last_used_hour":' + $hour + '}}}}'
    Set-LauncherSettings $profile '{"type":"launcher_preferences","value":{"window_mode":"compact","compact_favorites":true}}' $history
    $p = Start-Ansa $profile
    Save-Window $p '04-compact-favorites.png'
    Stop-Ansa $p

    Set-LauncherSettings $profile '{"type":"launcher_preferences","value":{"window_mode":"expanded","compact_favorites":true}}' $history
    $p = Start-Ansa $profile
    Save-Window $p '07-personalized-home.png'
    Stop-Ansa $p
    Write-Output "PASS: Windows expanded, compact, compact-favorites and populated-home captures"
}
finally {
    Remove-Item Env:ANSA_DATA_DIR -ErrorAction SilentlyContinue
}
