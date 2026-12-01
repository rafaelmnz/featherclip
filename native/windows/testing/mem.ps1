# Test aid: FeatherClip's memory as Task Manager shows it (private working set) and as
# Get-Process reports it (working set, private bytes).
$p = Get-Process FeatherClip -ErrorAction Stop
foreach ($q in $p) {
  $c = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object IDProcess -eq $q.Id
  "pid={0} started={1} workingSetMB={2:N1} privateBytesMB={3:N1} privateWorkingSetMB={4:N1}" -f $q.Id, $q.StartTime, ($q.WorkingSet64/1MB), ($q.PrivateMemorySize64/1MB), ($c.WorkingSetPrivate/1MB)
}
