# Invólucro do soak da etapa 2c. Fecha o Taskbeat do dono pelo "Sair", roda os dois
# soaks e, no `finally`, reabre o instalado SEM argumentos, só depois de o app do soak
# ter fechado. Um segundo processo (-Vigia) reabre se este morrer no meio.
#   Sem -Valendo: ENSAIO (não fecha nem abre nada; um comando curto no lugar dos soaks).
param(
    [string]$Dir = 'C:\Users\USUARIO\taskbeat-soak-2c\run',
    [string]$Worktree = 'C:\Users\USUARIO\codes\Rust\taskbeat\.claude\worktrees\m2c-impl-43ba8e',
    [int]$Minutes = 480,
    [switch]$Valendo,
    [int]$Vigia = 0
)
$ErrorActionPreference = 'Stop'
$Ensaio = -not $Valendo
New-Item -ItemType Directory -Force $Dir | Out-Null
$logFile = Join-Path $Dir $(if ($Vigia) { 'vigia.log' } else { 'involucro.log' })
function Log($m) { Add-Content -Path $logFile -Value "$(Get-Date -Format o) $m" -Encoding utf8 }
$instalado = Join-Path $env:LOCALAPPDATA 'Programs\Taskbeat\Taskbeat.exe'
$teste = Join-Path $Worktree 'target\release\taskbeat.exe'
$fechou = Join-Path $Dir 'dono-fechado.flag'
$reabriu = Join-Path $Dir 'dono-reaberto.flag'

Add-Type -Namespace S -Name W -MemberDefinition @'
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, IntPtr t);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
'@
function Instancia {
    $m = $null
    try { if ([Threading.Mutex]::TryOpenExisting('Local\Taskbeat.SingleInstance', [ref]$m)) { $m.Dispose(); return $true } } catch { return $true }
    return $false
}
# Apps de teste: só o exe do worktree, pelo caminho inteiro.
function AppsDeTeste { @(Get-Process -Name taskbeat -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -ieq $teste }) }

function Reabrir {
    if (-not (Test-Path $fechou)) { Log 'o Taskbeat do dono não foi fechado por este script: nada a reabrir'; return }
    if (Test-Path $reabriu) { Log 'já reaberto'; return }
    foreach ($p in AppsDeTeste) { Log "app de teste ainda aberto (pid $($p.Id)): encerrando"; Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    for ($i = 0; $i -lt 120 -and (Instancia); $i++) { Start-Sleep -Milliseconds 500 }
    if (Instancia) { Log 'há uma instância aberta que não é a de teste (o dono abriu?): não abro outra'; Set-Content $reabriu 'instancia-existente'; return }
    if ($Ensaio) { Log "ENSAIO: reabriria $instalado sem argumentos"; Set-Content $reabriu 'ensaio'; return }
    # Pelo WMI: fora da árvore deste processo, com o ambiente da sessão do usuário.
    $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$instalado`""; CurrentDirectory = (Split-Path $instalado) }
    Log "reaberto: código $($r.ReturnValue), pid $($r.ProcessId)"
    if ($r.ReturnValue -ne 0) { Start-Process -FilePath $instalado -WorkingDirectory (Split-Path $instalado); Log 'reaberto pelo Start-Process' }
    for ($i = 0; $i -lt 60 -and -not (Instancia); $i++) { Start-Sleep -Milliseconds 500 }
    Log "instância no ar: $(Instancia)"
    Set-Content $reabriu (Get-Date -Format o)
}

if ($Vigia) {
    Log "vigiando o pid $Vigia"
    try { Wait-Process -Id $Vigia -ErrorAction Stop } catch { Log "espera: $_" }
    Start-Sleep -Seconds 20
    Reabrir
    Log 'fim da vigia'
    exit
}

Log "início; pid $PID, sessão $((Get-Process -Id $PID).SessionId), ensaio $Ensaio, APPDATA $env:APPDATA, LOCALAPPDATA $env:LOCALAPPDATA, TEMP $env:TEMP"
$proc = @()
try {
    $v = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$((Get-Process -Id $PID).Path)`" -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Dir `"$Dir`" -Worktree `"$Worktree`" -Vigia $PID $(if ($Valendo) { '-Valendo' })" }
    Log "vigia: código $($v.ReturnValue), pid $($v.ProcessId)"
    if ($v.ReturnValue -ne 0) { throw 'a vigia não abriu' }

    if ($Ensaio) {
        Set-Content $fechou 'ensaio'
        $proc += Start-Process -FilePath (Get-Process -Id $PID).Path -WorkingDirectory $Worktree -ArgumentList '-NoProfile -Command "\"ensaio pwsh $PWD $PID\"; Start-Sleep 10"' -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $Dir 'win.out') -RedirectStandardError (Join-Path $Dir 'win.err')
        $proc += Start-Process -FilePath 'wsl.exe' -ArgumentList '-d Ubuntu -- bash -lc "echo ensaio; sleep 5; date"' -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $Dir 'wsl.out') -RedirectStandardError (Join-Path $Dir 'wsl.err')
        $proc | ForEach-Object { $_.WaitForExit() }
    } else {
        if (-not (Test-Path $teste)) { throw "não há $teste" }
        # Fecha pelo "Sair": o comando do item da bandeja (ID_EXIT = 199, WM_COMMAND).
        $h = [S.W]::FindWindowW('TaskbeatTray', [IntPtr]::Zero)
        if ($h -eq [IntPtr]::Zero) { throw 'não achei a bandeja do Taskbeat do dono' }
        $dono = 0; [void][S.W]::GetWindowThreadProcessId($h, [ref]$dono)
        $dp = Get-Process -Id $dono
        if ($dp.Path -ine $instalado) { throw "a bandeja é de $($dp.Path), e não do instalado" }
        Log "Sair para o pid $dono ($($dp.Path), $($dp.MainModule.FileVersionInfo.FileVersion))"
        Set-Content $fechou (Get-Date -Format o)
        [void][S.W]::PostMessageW($h, 0x111, [IntPtr]199, [IntPtr]::Zero)
        if (-not $dp.WaitForExit(30000)) { throw 'o Taskbeat do dono não saiu em 30 s' }
        Log 'o Taskbeat do dono saiu'
        for ($i = 0; $i -lt 20 -and (Instancia); $i++) { Start-Sleep -Milliseconds 250 }

        $pw = (Get-Process -Id $PID).Path
        $win = Start-Process -FilePath $pw -WorkingDirectory $Worktree -PassThru -WindowStyle Hidden -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File tools\soak-local.ps1 -Minutes $Minutes -Out `"$Dir\win`"" -RedirectStandardOutput (Join-Path $Dir 'win.out') -RedirectStandardError (Join-Path $Dir 'win.err')
        $null = $win.Handle
        Log "soak do Windows: pid $($win.Id)"
        $wsl = Start-Process -FilePath 'wsl.exe' -PassThru -WindowStyle Hidden -ArgumentList "-d Ubuntu -- bash -l /home/USUARIO/m2c/soak-run.sh $Minutes" -RedirectStandardOutput (Join-Path $Dir 'wsl.out') -RedirectStandardError (Join-Path $Dir 'wsl.err')
        $null = $wsl.Handle
        Log "soak do WSL: pid $($wsl.Id)"
        $win.WaitForExit(); Log "soak do Windows terminou: código $($win.ExitCode)"
    }
} catch {
    Log "ERRO: $_"
} finally {
    try { Reabrir } catch { Log "ERRO ao reabrir: $_" }
    if ($wsl) { [void]$wsl.WaitForExit(1800000); Log "soak do WSL: terminou $($wsl.HasExited), código $(if ($wsl.HasExited) { $wsl.ExitCode })" }
    Log 'fim'
    Set-Content (Join-Path $Dir 'fim.flag') (Get-Date -Format o)
}
