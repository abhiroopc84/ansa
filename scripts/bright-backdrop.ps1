# Show a maximised white window so glass captures can be taken against the
# worst-case backdrop (a bright application behind a dark translucent panel).
param([int] $Seconds = 120)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = 'None'
$form.WindowState = 'Maximized'
$form.BackColor = [System.Drawing.Color]::White
$form.TopMost = $false
$form.Show()
$form.Activate()
$deadline = (Get-Date).AddSeconds($Seconds)
while ((Get-Date) -lt $deadline) {
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 120
}
$form.Close()
