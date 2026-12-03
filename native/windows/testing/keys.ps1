# Test aid (run in the signed-in desktop session through a scheduled task): presses keys
# with SendInput and saves a screenshot, to try FeatherClip's Win+V handling from SSH.
# Usage: keys.ps1 -Steps "win+v","wait:800","shot:a","win","wait:800","shot:b"
# Other steps: win, win+d, win+b, enter, esc, icons (toggles desktop icons), focus:<process>,
# point:<x>;<y> (moves the pointer), click:<x>;<y>, key:<hex virtual key>, run:<exe>;<arg>.
param([string]$Steps, [string]$Out = "$env:USERPROFILE\fc-test")
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class K {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string w);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
}
"@
[void][K]::SetProcessDPIAware()
$log = Join-Path $Out "log.txt"
function Front { $h=[K]::GetForegroundWindow(); $c=New-Object Text.StringBuilder 256; $t=New-Object Text.StringBuilder 256
  [void][K]::GetClassName($h,$c,256); [void][K]::GetWindowText($h,$t,256); $p=0; [void][K]::GetWindowThreadProcessId($h,[ref]$p)
  $n=(Get-Process -Id $p -ErrorAction SilentlyContinue).ProcessName; "front=$n class=$c title=$t" }
function Down($vk){ [K]::keybd_event($vk,0,0,[UIntPtr]::Zero) }
function Up($vk){ [K]::keybd_event($vk,0,2,[UIntPtr]::Zero) }
foreach ($step in ($Steps -split ",")) {
  switch -regex ($step) {
    '^win\+v$' { Down 0x5B; Start-Sleep -m 60; Down 0x56; Start-Sleep -m 60; Up 0x56; Start-Sleep -m 60; Up 0x5B }
    '^win$'    { Down 0x5B; Start-Sleep -m 80; Up 0x5B }
    '^focus:(.+)$' { $p=Get-Process $Matches[1] -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1
      if ($p) { [void](New-Object -ComObject WScript.Shell).AppActivate($p.Id) } }
    '^win\+d$' { Down 0x5B; Start-Sleep -m 60; Down 0x44; Start-Sleep -m 60; Up 0x44; Start-Sleep -m 60; Up 0x5B }
    '^point:(-?\d+);(-?\d+)$' { [void][K]::SetCursorPos([int]$Matches[1], [int]$Matches[2]) }
    '^icons$' { $v=[IntPtr]::Zero; $w=[IntPtr]::Zero; do { $w=[K]::FindWindowEx([IntPtr]::Zero,$w,"WorkerW",[NullString]::Value); if ($w -eq [IntPtr]::Zero) { break } ; $v=[K]::FindWindowEx($w,[IntPtr]::Zero,"SHELLDLL_DefView",[NullString]::Value) } while ($v -eq [IntPtr]::Zero); if ($v -eq [IntPtr]::Zero) { $v=[K]::FindWindowEx([K]::FindWindowEx([IntPtr]::Zero,[IntPtr]::Zero,"Progman",[NullString]::Value),[IntPtr]::Zero,"SHELLDLL_DefView",[NullString]::Value) }; Add-Content $log "defview=$v"; [void][K]::SendMessage($v,0x111,[IntPtr]0x7402,[IntPtr]::Zero) }
    '^win\+b$' { Down 0x5B; Start-Sleep -m 60; Down 0x42; Start-Sleep -m 60; Up 0x42; Start-Sleep -m 60; Up 0x5B }
    '^key:([0-9a-fA-F]+)$' { $k=[Convert]::ToByte($Matches[1],16); Down $k; Start-Sleep -m 40; Up $k }
    '^run:(.+)$' { Start-Process -FilePath ($Matches[1] -split ';')[0] -ArgumentList (($Matches[1] -split ';') | Select-Object -Skip 1) }
    '^click:(-?\d+);(-?\d+)$' { [void][K]::SetCursorPos([int]$Matches[1], [int]$Matches[2]); Start-Sleep -m 50; [K]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -m 40; [K]::mouse_event(4,0,0,0,[UIntPtr]::Zero) }
    '^enter$' { Down 0x0D; Start-Sleep -m 40; Up 0x0D }
    '^esc$'    { Down 0x1B; Start-Sleep -m 40; Up 0x1B }
    '^wait:(\d+)$' { Start-Sleep -m ([int]$Matches[1]) }
    '^shot:(\w+)$' {
      $b=[Windows.Forms.SystemInformation]::VirtualScreen; $bmp=New-Object Drawing.Bitmap $b.Width,$b.Height
      $g=[Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($b.Left,$b.Top,0,0,$bmp.Size)
      $bmp.Save((Join-Path $Out "$($Matches[1]).png")); $g.Dispose(); $bmp.Dispose() }
  }
  Add-Content $log ("{0:HH:mm:ss.fff} {1,-10} {2}" -f (Get-Date), $step, (Front))
}
Add-Content $log "done"
