# Screenshot the rig2d window: starts the release app if needed, captures its window
# rectangle and writes a PNG. Used to verify rendering by eye.
param(
    [string]$Out = "G:\spine\rig2d-rs\shot.png",
    [int]$WaitSeconds = 8,
    [switch]$KeepRunning
)

Add-Type -AssemblyName System.Drawing
. "$PSScriptRoot\window.ps1"

$window = Get-Rig2dWindow -Start -WaitSeconds $WaitSeconds
if (-not $window) { Write-Output "rig2d window not found"; exit 1 }

$rect = $window.Rect
$bitmap = New-Object System.Drawing.Bitmap $rect[2], $rect[3]
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.CopyFromScreen($rect[0], $rect[1], 0, 0, $bitmap.Size)
$bitmap.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$graphics.Dispose()
$bitmap.Dispose()
Write-Output "saved $Out ($($rect[2]) x $($rect[3]))"

if (-not $KeepRunning) {
    $null = $window.Process.CloseMainWindow()
    Start-Sleep -Seconds 2
    if (-not $window.Process.HasExited) { Stop-Process -Id $window.Process.Id -Force }
}
