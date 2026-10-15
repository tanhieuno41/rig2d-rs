# Locate the real rig2d window and restore it. Dot-source this from the other check
# scripts: `Process.MainWindowHandle` can point at a 16x16 helper window instead.

Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class Rig2dWindow {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  public delegate bool Proc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumWindows(Proc cb, IntPtr p);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr hInsertAfter, int x, int y, int cx, int cy, uint flags);
  public const uint SWP_NOZORDER = 0x0004; public const uint SWP_NOSIZE = 0x0001; public const uint SWP_NOMOVE = 0x0002;

  public static IntPtr Best = IntPtr.Zero;
  public static long BestArea = 0;
  public static IntPtr Find(uint pid) {
    Best = IntPtr.Zero; BestArea = 0;
    EnumWindows((h, p) => {
      uint owner; GetWindowThreadProcessId(h, out owner);
      if (owner == pid && IsWindowVisible(h)) {
        RECT r; GetWindowRect(h, out r);
        long area = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
        if (area > BestArea) { BestArea = area; Best = h; }
      }
      return true;
    }, IntPtr.Zero);
    return Best;
  }
  public static void Restore(IntPtr h) { ShowWindow(h, 9); SetForegroundWindow(h); }
  public static int[] Rect(IntPtr h) {
    RECT r; GetWindowRect(h, out r);
    return new int[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top };
  }
}
"@

function Get-Rig2dWindow {
    param([switch]$Start, [int]$WaitSeconds = 8)
    $proc = Get-Process rig2d -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $proc -and $Start) {
        $proc = Start-Process -FilePath "G:\spine\rig2d-rs\target\release\rig2d.exe" -PassThru
        Start-Sleep -Seconds $WaitSeconds
    }
    if (-not $proc) { return $null }
    $handle = [Rig2dWindow]::Find([uint32]$proc.Id)
    if ($handle -eq [IntPtr]::Zero) { return $null }
    [Rig2dWindow]::Restore($handle)
    # Pin the window at a fixed position so click coordinates are stable across runs.
    [void][Rig2dWindow]::SetWindowPos($handle, [IntPtr]::Zero, 100, 100, 0, 0, [Rig2dWindow]::SWP_NOZORDER -bor [Rig2dWindow]::SWP_NOSIZE)
    Start-Sleep -Milliseconds 600
    return [pscustomobject]@{ Process = $proc; Handle = $handle; Rect = [Rig2dWindow]::Rect($handle) }
}
