$exe = "$env:LOCALAPPDATA\Programs\FeatherClip\FeatherClip.exe"
$a = New-ScheduledTaskAction -Execute 'cmd.exe' -Argument "/c set FEATHERCLIP_DEBUG=$env:USERPROFILE\fc-test\admin.log&& `"$exe`" --background-admin"
Set-ScheduledTask -TaskName 'FeatherClip (administrator)' -Action $a | Out-Null
"debug action set"
