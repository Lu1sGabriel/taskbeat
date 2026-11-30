# SÓ com a hora confirmada. Fecha o Taskbeat do dono.
$p = (Get-Process -Id $PID).Path
$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$p`" -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File C:\Users\USUARIO\taskbeat-soak-2c\base\scripts\involucro.ps1 -Dir C:\Users\USUARIO\taskbeat-soak-2c\base\run -Minutes 480 -Valendo" }
"codigo $($r.ReturnValue) pid $($r.ProcessId)"
