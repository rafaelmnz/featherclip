# Test aid: fills a demo FeatherClip history from an SSH session (no desktop needed),
# then renders snapshots. Usage: demo0.ps1 <snapshot-folder>
param([string]$Out)
$env:FEATHERCLIP_DATA_DIR = "$env:USERPROFILE\fc-test\demo"
$exe = "$env:LOCALAPPDATA\Programs\FeatherClip\FeatherClip.exe"
Remove-Item -Recurse -Force $env:FEATHERCLIP_DATA_DIR -ErrorAction SilentlyContinue
$p = Start-Process $exe -ArgumentList '--background' -PassThru
Start-Sleep 3
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$clips = @(
  "The quick brown fox jumps over the lazy dog",
  "Grocery list: oat milk, coffee beans, basil, lemons",
  "fn main() {`r`n    println!(""Hello from FeatherClip"");`r`n}",
  "https://www.rust-lang.org/learn",
  "Quarterly review moved to Thursday, 10:30"
)
$wall = Get-ChildItem "$env:WINDIR\Web\Wallpaper" -Recurse -Include *.jpg | Select-Object -First 1
if ($wall) { [Windows.Forms.Clipboard]::SetImage([Drawing.Image]::FromFile($wall.FullName)); Start-Sleep -m 1200 }
foreach ($c in $clips) { [Windows.Forms.Clipboard]::SetText($c); Start-Sleep -m 1200 }
Stop-Process $p -Force
if ($Out) {
  $env:FEATHERCLIP_SNAPSHOTS = $Out
  Remove-Item -Recurse -Force $Out -ErrorAction SilentlyContinue
  Start-Process $exe -Wait -PassThru | Out-Null
}
Get-ChildItem $Out | Select Name,Length
