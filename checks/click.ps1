# Drive the rig2d window with real mouse clicks at window-relative coordinates, so
# interactive UI states can be screenshotted. Coordinates are pairs: x,y,x,y,...
param(
    [Parameter(Mandatory = $true)][int[]]$Points,
    [int]$DelayMs = 700,
    [switch]$Double
)

. "$PSScriptRoot\window.ps1"

Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Rig2dMouse {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flag, uint dx, uint dy, uint data, UIntPtr extra);
  public const uint LEFTDOWN = 0x0002, LEFTUP = 0x0004;
}
"@

$window = Get-Rig2dWindow
if (-not $window) { Write-Output "rig2d is not running"; exit 1 }
$rect = $window.Rect

for ($i = 0; $i + 1 -lt $Points.Count; $i += 2) {
    [void][Rig2dMouse]::SetCursorPos($rect[0] + $Points[$i], $rect[1] + $Points[$i + 1])
    Start-Sleep -Milliseconds 150
    $clicks = if ($Double) { 2 } else { 1 }
    for ($c = 0; $c -lt $clicks; $c++) {
        [Rig2dMouse]::mouse_event([Rig2dMouse]::LEFTDOWN, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 60
        [Rig2dMouse]::mouse_event([Rig2dMouse]::LEFTUP, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 120
    }
    Start-Sleep -Milliseconds $DelayMs
}
Write-Output "clicked $($Points.Count / 2) point(s)"
