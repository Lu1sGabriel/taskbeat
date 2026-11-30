# App de investigação (e2e, instância 'inv', sem bandeja nem widget à vista) com config e
# LOCALAPPDATA temporários. Fecha só o próprio processo, pelo pid.
# uso: app.ps1 -Rescan <s> -Segundos <total> -Saida <pasta>
param([int]$Rescan = 60, [string]$Stale = '', [int]$Segundos = 200, [string]$Saida)
$ErrorActionPreference = 'Stop'
$inv = 'C:\Users\USUARIO\taskbeat-soak-2c\invest'
$exe = "$inv\target\release\taskbeat.exe"
if (Test-Path $Saida) { throw "$Saida já existe" }
New-Item -ItemType Directory -Force "$Saida\appdata\Taskbeat", "$Saida\local" | Out-Null
Set-Content "$Saida\appdata\Taskbeat\config.toml" "version = 5`nlogin_default_applied = true`nupdate_check = false`nshow_visualizer = true`ncaps_lock_osd = false`nnum_lock_osd = false`ntaskbar_controls = false`n`n[lyrics]`nshow = false`nhotkey = `"off`"`n"
$psi = [Diagnostics.ProcessStartInfo]::new($exe); $psi.UseShellExecute = $false
$psi.Environment['APPDATA'] = "$Saida\appdata"; $psi.Environment['LOCALAPPDATA'] = "$Saida\local"
$psi.Environment['TASKBEAT_INSTANCE'] = 'inv'; if ($Stale) { $psi.Environment['INV_STALE'] = $Stale }; $psi.Environment['INV_RESCAN'] = "$Rescan"; $psi.Environment['TASKBEAT_LOG'] = "$Saida\taskbeat.log"
if ($env:INV_BARS) { $psi.Environment['TASKBEAT_TEST_BARS'] = '1' }
$app = [Diagnostics.Process]::Start($psi)
try {
    $t0 = Get-Date
    "pid $($app.Id)"
    $csv = "$Saida\composicao.csv"
    while (((Get-Date) - $t0).TotalSeconds -lt $Segundos -and -not $app.HasExited) {
        $s = [int]((Get-Date) - $t0).TotalSeconds
        & "$inv\composicao.ps1" -ProcId $app.Id -Csv $csv -Rotulo "$($s)s"
        Start-Sleep -Seconds 10
    }
} finally { if (-not $app.HasExited) { $app.Kill(); $app.WaitForExit() }; "fechado; crash: $(Test-Path "$Saida\local\Taskbeat\crash.log")" }


