# Capture the in-app first-run setup surface, one screenshot per step.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$binary = Join-Path $root 'target\debug\ansa-desktop.exe'
$out = Join-Path $root 'outputs\setup-surface'
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item (Join-Path $out '*.png') -ErrorAction SilentlyContinue
$profile = Join-Path $env:LOCALAPPDATA ("Temp\opencode\ansa-setup-" + [guid]::NewGuid())
New-Item -ItemType Directory -Force $profile | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class AnsaSetupShot {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int X,Y,R,B; }
    [DllImport("user32")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32")] public static extern bool SetProcessDPIAware();
    [DllImport("user32")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
}
'@
$null = [AnsaSetupShot]::SetProcessDPIAware()
$HWND_TOPMOST = [IntPtr]::new(-1)
$SWP_NOMOVE = 0x0002
$SWP_NOSIZE = 0x0001
$WM_KEYDOWN = 0x0100
$WM_KEYUP = 0x0101

function Save-Window([IntPtr] $hwnd, [string] $name) {
    $r = [AnsaSetupShot+Rect]::new()
    if ([AnsaSetupShot]::GetWindowRect($hwnd, [ref]$r)) {
        $w = $r.R - $r.X; $h = $r.B - $r.Y
        $bmp = [Drawing.Bitmap]::new($w, $h)
        $g = [Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($r.X, $r.Y, 0, 0, $bmp.Size)
        $bmp.Save((Join-Path $out $name))
        $g.Dispose(); $bmp.Dispose()
        Write-Output ("{0}: {1}x{2} at {3},{4}" -f $name, $w, $h, $r.X, $r.Y)
    }
}

function Send-Key([IntPtr] $hwnd, [int] $vk) {
    $null = [AnsaSetupShot]::PostMessage($hwnd, $WM_KEYDOWN, [IntPtr]$vk, [IntPtr]0x00010001)
    Start-Sleep -Milliseconds 80
    $null = [AnsaSetupShot]::PostMessage($hwnd, $WM_KEYUP, [IntPtr]$vk, [IntPtr]0xC0010001)
    Start-Sleep -Milliseconds 600
}

$env:ANSA_DATA_DIR = $profile
$p = Start-Process -FilePath $binary -ArgumentList '--opaque', '--setup' -PassThru
for ($i = 0; $i -lt 120; $i++) {
    $p.Refresh()
    if ($p.MainWindowHandle -ne [IntPtr]::Zero) { break }
    Start-Sleep -Milliseconds 100
}
if ($p.MainWindowHandle -eq [IntPtr]::Zero) { throw 'launcher window did not open' }
$hwnd = $p.MainWindowHandle
$null = [AnsaSetupShot]::SetWindowPos($hwnd, $HWND_TOPMOST, 0, 0, 0, 0, ($SWP_NOMOVE -bor $SWP_NOSIZE))
Start-Sleep -Seconds 3

try {
    Save-Window $hwnd 'setup-welcome.png'
    Send-Key $hwnd 0x0D                          # Start setup
    Save-Window $hwnd 'setup-shortcut.png'
    Send-Key $hwnd 0x0D                          # Use the registered shortcut
    Save-Window $hwnd 'setup-launch.png'
    Send-Key $hwnd 0x1B                          # Back to the shortcut list
    Send-Key $hwnd 0x28                          # Next preset
    Send-Key $hwnd 0x0D                          # Try a reserved one
    Save-Window $hwnd 'setup-shortcut-unavailable.png'
}
finally {
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    Remove-Item Env:ANSA_DATA_DIR -ErrorAction SilentlyContinue
}
Write-Output 'done'
