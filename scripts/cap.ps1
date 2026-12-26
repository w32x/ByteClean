param([int]$X = -1, [int]$Y = -1, [int]$WaitMs = 1500, [string]$Out = "", [int]$Settle = 800)
# Captura o cliente do byteclean deixando a janela TOPMOST: outras janelas do
# desktop cobrem o app mesmo em primeiro plano, e o PrintWindow do GPUI sai preto.
# Com -X/-Y, clica no cliente antes de capturar (coordenadas do cliente).
$code = @'
using System;
using System.Runtime.InteropServices;
public class CP {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L,T,R,B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X,Y; }
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  public static void Top(IntPtr h) {
    if (IsIconic(h)) { ShowWindow(h, 9); }
    SetWindowPos(h, new IntPtr(-1), 0,0,0,0, 0x0001|0x0002|0x0010);
  }
}
'@
if (-not ("CP" -as [type])) { Add-Type -TypeDefinition $code }
Add-Type -AssemblyName System.Drawing
$p = Get-Process byteclean -ErrorAction Stop | Select-Object -First 1
$h = $p.MainWindowHandle
[CP]::Top($h) | Out-Null
Start-Sleep -Milliseconds $Settle
if ($X -ge 0 -and $Y -ge 0) {
  $pt0 = New-Object CP+POINT
  [CP]::ClientToScreen($h, [ref]$pt0) | Out-Null
  $ax = $pt0.X + $X; $ay = $pt0.Y + $Y
  [CP]::SetCursorPos($ax - 6, $ay - 6); Start-Sleep -Milliseconds 100
  [CP]::SetCursorPos($ax, $ay); Start-Sleep -Milliseconds 200
  [CP]::mouse_event(0x0002,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 90
  [CP]::mouse_event(0x0004,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds $WaitMs
}
$r = New-Object CP+RECT
[CP]::GetClientRect($h, [ref]$r) | Out-Null
$pt = New-Object CP+POINT
[CP]::ClientToScreen($h, [ref]$pt) | Out-Null
$w = $r.R - $r.L; $ht = $r.B - $r.T
if ($w -le 0 -or $ht -le 0) { throw "janela sem area de cliente ($w x $ht)" }
if ([string]::IsNullOrWhiteSpace($Out)) { $Out = Join-Path $env:TEMP "voidcap.png" }
$bmp = New-Object System.Drawing.Bitmap $w, $ht
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($pt.X, $pt.Y, 0, 0, (New-Object System.Drawing.Size $w, $ht))
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
"$Out ${w}x${ht} at $($pt.X),$($pt.Y) pid=$($p.Id)"
