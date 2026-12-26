param([int]$X, [int]$Y, [int]$WaitMs = 700, [switch]$Right, [string]$Shot)
# Sobe a janela do byteclean, mede a origem do cliente DENTRO deste processo e
# clica. O app é coberto pelo terminal com frequência; sem o topmost o clique cai
# na janela de cima e o teste mente.
$code = @'
using System;
using System.Runtime.InteropServices;
public class TP {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  public static void Raise(IntPtr h) {
    SetWindowPos(h, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
    uint pid;
    uint fg = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
    uint me = GetCurrentThreadId();
    AttachThreadInput(fg, me, true);
    BringWindowToTop(h);
    SetForegroundWindow(h);
    AttachThreadInput(fg, me, false);
  }
  public static void Sink(IntPtr h) { SetWindowPos(h, new IntPtr(-2), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010); }
  public static void Click(int x, int y, bool right) {
    uint down = right ? 0x0008u : 0x0002u;
    uint up = right ? 0x0010u : 0x0004u;
    SetCursorPos(x - 6, y - 6);
    System.Threading.Thread.Sleep(90);
    SetCursorPos(x, y);
    System.Threading.Thread.Sleep(180);
    mouse_event(down, 0, 0, 0, UIntPtr.Zero);
    System.Threading.Thread.Sleep(90);
    mouse_event(up, 0, 0, 0, UIntPtr.Zero);
  }
}
'@
if (-not ("TP" -as [type])) { Add-Type -TypeDefinition $code }
$p = Get-Process byteclean -ErrorAction Stop | Select-Object -First 1
$h = $p.MainWindowHandle
[TP]::Raise($h)
Start-Sleep -Milliseconds $WaitMs
$pt = New-Object TP+POINT
[TP]::ClientToScreen($h, [ref]$pt) | Out-Null
$cr = New-Object TP+RECT
[TP]::GetClientRect($h, [ref]$cr) | Out-Null
if ($Shot) {
  Add-Type -AssemblyName System.Drawing
  $w = $cr.R - $cr.L; $ht = $cr.B - $cr.T
  $bmp = New-Object System.Drawing.Bitmap $w, $ht
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($pt.X, $pt.Y, 0, 0, (New-Object System.Drawing.Size $w, $ht))
  $bmp.Save($Shot, [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
}
$ax = $pt.X + $X
$ay = $pt.Y + $Y
[TP]::Click($ax, $ay, [bool]$Right)
Start-Sleep -Milliseconds 150
[TP]::Sink($h)
"tap client=$X,$Y screen=$ax,$ay origin=$($pt.X),$($pt.Y)"
