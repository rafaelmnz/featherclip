$exe = "$env:LOCALAPPDATA\Programs\FeatherClip\FeatherClip.exe"
$a = New-ScheduledTaskAction -Execute $exe -Argument '--background-admin'
$p = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -RunLevel Highest -LogonType Interactive
$s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0 -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskName 'FeatherClip (administrator)' -Action $a -Principal $p -Settings $s -Force | Out-Null
"created"
