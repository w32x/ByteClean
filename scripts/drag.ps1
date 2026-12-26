param([int]$FromX, [int]$FromY, [int]$ToX, [int]$ToY)
$code = @'
using System;
using System.Runtime.InteropServices;
public class D {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L,T,R,B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
if (-not ("D" -as [type])) { Add-Type -TypeDefinition $code }
$p = Get-Process byteclean
$h = $p.MainWindowHandle
[D]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 400
$before = New-Object D+RECT
[D]::GetWindowRect($h, [ref]$before) | Out-Null
[D]::SetCursorPos($FromX, $FromY) | Out-Null
Start-Sleep -Milliseconds 200
[D]::mouse_event(0x0002, 0, 0, 0, [IntPtr]::Zero)
Start-Sleep -Milliseconds 200
for ($i = 1; $i -le 12; $i++) {
  $x = [int]($FromX + ($ToX - $FromX) * $i / 12)
  $y = [int]($FromY + ($ToY - $FromY) * $i / 12)
  [D]::SetCursorPos($x, $y) | Out-Null
  [D]::mouse_event(0x0001, 0, 0, 0, [IntPtr]::Zero)
  Start-Sleep -Milliseconds 40
}
Start-Sleep -Milliseconds 200
[D]::mouse_event(0x0004, 0, 0, 0, [IntPtr]::Zero)
Start-Sleep -Milliseconds 500
$after = New-Object D+RECT
[D]::GetWindowRect($h, [ref]$after) | Out-Null
"before $($before.L),$($before.T)  after $($after.L),$($after.T)  delta $($after.L - $before.L),$($after.T - $before.T)"
