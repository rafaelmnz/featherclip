# Test aid: fills a fresh FeatherClip (FEATHERCLIP_DATA_DIR=fc-test\demo) with sample clips
# for README screenshots. Runs in the desktop session.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$clips = @(
  "Quarterly review moved to Thursday, 10:30",
  "https://www.rust-lang.org/learn",
  "fn main() {`n    println!(""Hello from FeatherClip"");`n}",
  "Grocery list: oat milk, coffee beans, basil, lemons",
  "The quick brown fox jumps over the lazy dog 🦊"
)
$wall = Get-ChildItem "$env:WINDIR\Web\Wallpaper" -Recurse -Include *.jpg | Select-Object -First 1
if ($wall) { [Windows.Forms.Clipboard]::SetImage([Drawing.Image]::FromFile($wall.FullName)); Start-Sleep -m 900 }
foreach ($c in $clips) { [Windows.Forms.Clipboard]::SetText($c); Start-Sleep -m 900 }
"demo done" | Out-File "$env:USERPROFILE\fc-test\demo.txt"
