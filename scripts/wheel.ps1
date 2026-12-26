param([int]$X = 900, [int]$Y = 500, [int]$Ticks = 6, [int]$Step = 120)
# Wheel de verdade via SendInput: PostMessage entrega o evento, mas o GPUI só reage
# ao input do sistema quando a janela está em primeiro plano.
$code = @'
using System;
using System.Runtime.InteropServices;
public class MS {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, int data, UIntPtr extra);
}
'@
if (-not ("MS" -as [type])) { Add-Type -TypeDefinition $code }
$p = Get-Process byteclean | Select-Object -First 1
[MS]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
Start-Sleep -Milliseconds 250
[MS]::SetCursorPos($X, $Y) | Out-Null
Start-Sleep -Milliseconds 200
for ($i = 0; $i -lt $Ticks; $i++) {
    # 0x0800 = MOUSEEVENTF_WHEEL, valor negativo = para baixo
    [MS]::mouse_event(0x0800, 0, 0, -$Step, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
}
"wheel $X,$Y ticks=$Ticks"
