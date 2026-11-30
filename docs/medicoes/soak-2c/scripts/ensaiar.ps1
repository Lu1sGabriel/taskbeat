$p = (Get-Process -Id $PID).Path
$d = 'C:\Users\USUARIO\taskbeat-soak-2c\base\ensaio-' + (Get-Date -Format HHmmss)
$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$p`" -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File C:\Users\USUARIO\taskbeat-soak-2c\base\scripts\involucro.ps1 -Dir $d" }
"codigo $($r.ReturnValue) pid $($r.ProcessId) $d"
