# Test aid (run in the signed-in desktop session through a scheduled task): presses keys
# with SendInput and saves a screenshot, to try FeatherClip's Win+V handling from SSH.
# Usage: keys.ps1 -Steps "win+v","wait:800","shot:a","win","wait:800","shot:b"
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
}
"@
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
