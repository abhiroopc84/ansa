# Photograph every installer page by clicking through the preview wizard.
# Build it first:  ISCC.exe scripts\installer-preview\preview.iss
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$exe = Join-Path $root 'outputs\installer\AnsaPreview.exe'
$shots = Join-Path $root 'outputs\installer'
New-Item -ItemType Directory -Force $shots | Out-Null
if (-not (Test-Path $exe)) { throw "compile the preview first: $exe is missing" }

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class AnsaWizardShot {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int X,Y,R,B; }
    [DllImport("user32")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32")] public static extern bool SetProcessDPIAware();
    [DllImport("user32")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, IntPtr extra);
}
'@
$null = [AnsaWizardShot]::SetProcessDPIAware()
$HWND_TOPMOST = [IntPtr]::new(-1)
$SWP_NOMOVE = 0x0002
$SWP_NOSIZE = 0x0001

function Save-Window([IntPtr] $hwnd, [string] $name) {
    $r = [AnsaWizardShot+Rect]::new()
    if (-not [AnsaWizardShot]::GetWindowRect($hwnd, [ref]$r)) { throw 'GetWindowRect failed' }
    $bmp = [Drawing.Bitmap]::new($r.R - $r.X, $r.B - $r.Y)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.X, $r.Y, 0, 0, $bmp.Size)
    $bmp.Save((Join-Path $shots $name))
    $g.Dispose(); $bmp.Dispose()
    Write-Output ("{0}: {1}x{2} at {3},{4}" -f $name, ($r.R - $r.X), ($r.B - $r.Y), $r.X, $r.Y)
}

# Page coordinates are logical (720x476); the window scales them by DPI.
function Click-Logical([IntPtr] $hwnd, [int] $lx, [int] $ly) {
    $r = [AnsaWizardShot+Rect]::new()
    $null = [AnsaWizardShot]::GetWindowRect($hwnd, [ref]$r)
    $scale = ($r.R - $r.X) / 720.0
    $null = [AnsaWizardShot]::SetCursorPos([int]($r.X + $lx * $scale), [int]($r.Y + $ly * $scale))
    Start-Sleep -Milliseconds 150
    [AnsaWizardShot]::mouse_event(0x0002, 0, 0, 0, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [AnsaWizardShot]::mouse_event(0x0004, 0, 0, 0, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 500
}

$p = Start-Process -FilePath $exe -PassThru
$window = $null
for ($i = 0; $i -lt 120; $i++) {
    $window = Get-Process | Where-Object {
        $_.MainWindowTitle -like '*Ansa Preview*' -and $_.MainWindowHandle -ne [IntPtr]::Zero
    } | Select-Object -First 1
    if ($window) { break }
    Start-Sleep -Milliseconds 100
}
if (-not $window) { throw 'installer window did not open' }
$hwnd = $window.MainWindowHandle
$null = [AnsaWizardShot]::SetWindowPos($hwnd, $HWND_TOPMOST, 0, 0, 0, 0, ($SWP_NOMOVE -bor $SWP_NOSIZE))
Start-Sleep -Milliseconds 1500

try {
    Save-Window $hwnd 'installer-install.png'
    Click-Logical $hwnd 400 452          # Read license
    Save-Window $hwnd 'installer-license.png'
    Click-Logical $hwnd 34 74            # Back
    Click-Logical $hwnd 609 319          # Customize
    Save-Window $hwnd 'installer-customize.png'
    Click-Logical $hwnd 654 292          # Start at sign-in
    Save-Window $hwnd 'installer-customize-toggled.png'
    Click-Logical $hwnd 34 74            # Back
    Click-Logical $hwnd 360 266          # Install for Windows
    for ($i = 0; $i -lt 10; $i++) {
        Save-Window $hwnd ("installer-installing-{0:d2}.png" -f $i)
        Start-Sleep -Milliseconds 400
    }
    Start-Sleep -Seconds 3
    Save-Window $hwnd 'installer-done.png'
}
finally {
    Get-Process | Where-Object { $_.ProcessName -like '*Ansa*' } | Stop-Process -Force
}
Write-Output 'done'
