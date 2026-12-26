param([int]$W, [int]$H)
$code = @'
using System;
using System.Runtime.InteropServices;
public class P {
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
}
'@
if (-not ("P" -as [type])) { Add-Type -TypeDefinition $code }
$p = Get-Process byteclean
[P]::SetWindowPos($p.MainWindowHandle, [IntPtr]::Zero, 300, 120, $W, $H, 0x0040) | Out-Null
Start-Sleep -Milliseconds 900
"resized ${W}x${H}"
