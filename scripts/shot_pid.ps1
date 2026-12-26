param([int]$Id, [string]$Out = "$env:TEMP\byteclean_shot.png")
# Captura o cliente de um processo específico (necessário quando existe mais de
# uma instância de byteclean e a primeira é de outro nível de integridade).
$code = @'
using System;
using System.Runtime.InteropServices;
public class WP {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L,T,R,B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X,Y; }
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
if (-not ("WP" -as [type])) { Add-Type -TypeDefinition $code }
Add-Type -AssemblyName System.Drawing
$p = Get-Process -Id $Id
$h = $p.MainWindowHandle
if ($h -eq 0) { throw "processo $Id sem janela" }
[WP]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 800
$r = New-Object WP+RECT
[WP]::GetClientRect($h, [ref]$r) | Out-Null
$pt = New-Object WP+POINT
[WP]::ClientToScreen($h, [ref]$pt) | Out-Null
$w = $r.R - $r.L; $ht = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $ht
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($pt.X, $pt.Y, 0, 0, (New-Object System.Drawing.Size $w, $ht))
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
"$Out ${w}x${ht} at $($pt.X),$($pt.Y)"
