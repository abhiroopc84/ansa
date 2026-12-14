# Capture launcher presentation transitions with independent HWND readback.
# Produces outputs/launcher-home/windows/after-*.png plus measured native
# coordinates for compact, typed search, manual home and collapsed states.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$binary = Join-Path $root 'target\debug\ansa-desktop.exe'
$out = Join-Path $root 'outputs\launcher-home\windows'
New-Item -ItemType Directory -Force $out | Out-Null
$profileRoot = Join-Path $env:LOCALAPPDATA ("Temp\opencode\ansa-after-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force $profileRoot | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class AnsaCap {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int X,Y,R,B; }
    [DllImport("user32")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32")] public static extern bool SetProcessDPIAware();
    [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
}
'@
$null = [AnsaCap]::SetProcessDPIAware()

# The launcher is a frameless popup and cannot be forced foreground on every
# desktop configuration, so input is posted to its own HWND instead.
function Send-Ansa($p, [string] $keys) {
    $p.Refresh()
    $hwnd = $p.MainWindowHandle
    $virtualKey = switch ($keys) {
        '{ESC}' { 0x1B }
        '{ENTER}' { 0x0D }
        '{DOWN}' { 0x28 }
        default {
            if ($keys.Length -eq 1) { [int][char]::ToUpperInvariant($keys) }
            else { throw "unsupported fixture key: $keys" }
        }
    }
    if ($keys.Length -eq 1) {
        # Only WM_CHAR: a posted WM_KEYDOWN would also be translated to text and
        # the field would receive the character twice.
        $null = [AnsaCap]::PostMessage($hwnd, 0x0102, [IntPtr]$virtualKey, [IntPtr]0) # WM_CHAR
    }
    else {
        $null = [AnsaCap]::PostMessage($hwnd, 0x0100, [IntPtr]$virtualKey, [IntPtr]0) # WM_KEYDOWN
        $null = [AnsaCap]::PostMessage($hwnd, 0x0101, [IntPtr]$virtualKey, [IntPtr]0) # WM_KEYUP
    }
    Start-Sleep -Milliseconds 900
}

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
    $shell = New-Object -ComObject WScript.Shell
    $null = $shell.AppActivate($p.Id)
    $null = [AnsaCap]::SetForegroundWindow($p.MainWindowHandle)
    Start-Sleep -Milliseconds 700
    $p
}

function Stop-Ansa($p) {
    try {
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
        $p.WaitForExit(5000) | Out-Null
    } catch {}
    Remove-Item Env:ANSA_DATA_DIR -ErrorAction SilentlyContinue
}

function Get-Geometry($p) {
    $p.Refresh()
    if ($p.MainWindowHandle -eq [IntPtr]::Zero) { return $null }
    $b = [AnsaCap+Rect]::new()
    if (-not [AnsaCap]::GetWindowRect($p.MainWindowHandle, [ref]$b)) { return $null }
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
    # Park the pointer away from the header controls so tooltips cannot overlap.
    $null = [AnsaCap]::SetCursorPos($g.X + 40, $g.Y + ($g.Height - 14))
    Start-Sleep -Milliseconds 500
    $graphics.CopyFromScreen($g.X, $g.Y, 0, 0, $bitmap.Size)
    $bitmap.Save((Join-Path $out $name))
    $graphics.Dispose()
    $bitmap.Dispose()
    Write-Output ("GEOMETRY {0} x={1} y={2} w={3} h={4}" -f $name, $g.X, $g.Y, $g.Width, $g.Height)
    ("GEOMETRY {0} x={1} y={2} w={3} h={4}" -f $name, $g.X, $g.Y, $g.Width, $g.Height) |
        Out-File -FilePath (Join-Path $out 'after-geometry.txt') -Append -Encoding utf8
}

try {
    $profile = Join-Path $profileRoot 'profile'
    # First run creates the database, then the launcher preference is seeded to
    # Compact while the process is stopped (the store is single-instance locked).
    $p = Start-Ansa $profile
    Stop-Ansa $p
    $env:ANSA_SEED = $profile
    python (Join-Path $PSScriptRoot 'seed-compact-mode.py') $profile
    Remove-Item Env:ANSA_SEED
    if ($LASTEXITCODE -ne 0) { throw 'could not seed compact mode' }

    $p = Start-Ansa $profile
    Save-Window $p 'after-01-compact-search-only.png'

    Send-Ansa $p 'c'
    Save-Window $p 'after-02-typed-expanded.png'

    Send-Ansa $p '{ESC}'
    Save-Window $p 'after-03-cleared-compact.png'

    Send-Ansa $p '{DOWN}'
    Save-Window $p 'after-04-manual-home.png'

    foreach ($key in 'c', 'h', 'a', 'r') { Send-Ansa $p $key }
    Save-Window $p 'after-06-search-character.png'

    Send-Ansa $p '{ESC}'
    Send-Ansa $p 'c'
    Save-Window $p 'after-08-search-broad.png'

    Send-Ansa $p '{ESC}'
    foreach ($key in 'c', 'a', 'l', 'c') { Send-Ansa $p $key }
    Save-Window $p 'after-09-search-calc.png'

    Send-Ansa $p '{ESC}'
    foreach ($key in 's', 'e', 't', 't') { Send-Ansa $p $key }
    Save-Window $p 'after-09b-settings-query.png'
    Send-Ansa $p '{ENTER}'
    Start-Sleep -Milliseconds 900
    Save-Window $p 'after-10-settings.png'
    Stop-Process -Id $p.Id -Force
    $p = $null
    Get-Content (Join-Path $out 'after-geometry.txt') | Write-Output
    Write-Output 'PASS: launcher presentation transition captures'
}
finally {
    Remove-Item Env:ANSA_DATA_DIR -ErrorAction SilentlyContinue
}
