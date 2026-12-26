param([int]$X, [int]$Y, [int]$Delta = -120, [int]$Times = 10)
$code = @'
using System;
using System.Runtime.InteropServices;
public class SC {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr PostMessageW(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
  [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr h, ref POINT p);
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
}
'@
if (-not ("SC" -as [type])) { Add-Type -TypeDefinition $code }
$p = (Get-Process byteclean)[0]
$h = $p.MainWindowHandle
[SC]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 300
[SC]::SetCursorPos($X, $Y) | Out-Null
Start-Sleep -Milliseconds 200
$pt = New-Object SC+POINT
$pt.X = $X; $pt.Y = $Y
# O GPUI lê o ponto do WM_MOUSEWHEEL como coordenada de CLIENTE, não de tela.
[SC]::ScreenToClient($h, [ref]$pt) | Out-Null
$lparam = [IntPtr](($pt.Y -shl 16) -bor ($pt.X -band 0xFFFF))
$wparam = [IntPtr](($Delta -band 0xFFFF) -shl 16)
for ($i = 0; $i -lt $Times; $i++) {
    [SC]::PostMessageW($h, 0x020A, $wparam, $lparam) | Out-Null
    Start-Sleep -Milliseconds 90
}
"scroll $X,$Y delta=$Delta x$Times"
