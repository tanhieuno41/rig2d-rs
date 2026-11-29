# Send keystrokes to the rig2d window, e.g. to exercise the editor's hotkeys.
param(
    [Parameter(Mandatory = $true)][string]$Keys,
    [int]$DelayMs = 600
)

. "$PSScriptRoot\window.ps1"

Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Rig2dKeys {
  [DllImport("user32.dll")] public static extern IntPtr SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  public const uint KEYUP = 0x0002;
}
"@

$window = Get-Rig2dWindow
if (-not $window) { Write-Output "rig2d is not running"; exit 1 }
[void][Rig2dKeys]::SetForegroundWindow([IntPtr]$window.Handle)
Start-Sleep -Milliseconds 250

foreach ($ch in $Keys.ToCharArray()) {
    $vk = [byte][char]::ToUpper($ch)
    [Rig2dKeys]::keybd_event($vk, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [Rig2dKeys]::keybd_event($vk, 0, [Rig2dKeys]::KEYUP, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds $DelayMs
}
Write-Output "sent keys: $Keys"
