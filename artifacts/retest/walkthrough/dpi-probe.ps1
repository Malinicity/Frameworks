# Sends WM_DPICHANGED to the running debug editor, the message Windows sends
# when a window moves to another scale. No system setting is changed.
# Usage: powershell -File dpi-probe.ps1 <dpi: 96, 120, 144 or 192> [width height]
# width and height first resize the window, so the scaled one fits the display.
param([Parameter(Mandatory)][int]$Dpi, [int]$Width, [int]$Height)
Add-Type -Namespace Probe -Name Win -MemberDefinition @'
[System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
public struct RECT { public int Left, Top, Right, Bottom; }
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(System.IntPtr value);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr hwnd, out RECT rect);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool GetClientRect(System.IntPtr hwnd, out RECT rect);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool SetWindowPos(System.IntPtr hwnd, System.IntPtr after, int x, int y, int cx, int cy, uint flags);
[System.Runtime.InteropServices.DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern System.IntPtr SendRect(System.IntPtr hwnd, uint msg, System.IntPtr wparam, ref RECT lparam);
'@
[void][Probe.Win]::SetProcessDpiAwarenessContext([IntPtr](-4))
$exe = 'C:\Users\Edward\Documents\Projectos\Frameworks\target\debug\editor.exe'
$p = Get-Process editor -ErrorAction Stop | Where-Object { $_.Path -eq $exe } | Select-Object -First 1
$h = $p.MainWindowHandle
[void][Probe.Win]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 0, 0, 0x0005)
if ($Width) { [void][Probe.Win]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, $Width, $Height, 0x0004); Start-Sleep -Milliseconds 500 }
$before = New-Object Probe.Win+RECT; [void][Probe.Win]::GetClientRect($h, [ref]$before)
$rect = New-Object Probe.Win+RECT; [void][Probe.Win]::GetWindowRect($h, [ref]$rect)
[void][Probe.Win]::SendRect($h, 0x02E0, [IntPtr]($Dpi -bor ($Dpi -shl 16)), [ref]$rect)
Start-Sleep -Milliseconds 800
$p.Refresh()
if ($p.HasExited) { "editor exited"; exit 1 }
$after = New-Object Probe.Win+RECT; [void][Probe.Win]::GetClientRect($h, [ref]$after)
"dpi {0}: client {1}x{2} -> {3}x{4}" -f $Dpi, $before.Right, $before.Bottom, $after.Right, $after.Bottom
