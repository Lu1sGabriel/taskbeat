# Invólucro do soak da BASE (1004ef8), para comparar com o do m2c. Sem -Valendo é ENSAIO:
# não fecha nem abre nada. Fecha o Taskbeat do dono pelo "Sair", só depois de conferir
# tudo (hashes, mudo, som do WSL) e de gravar a referência. No `finally` reabre o instalado
# SEM argumentos. Um segundo processo (-Vigia) reabre se este morrer no meio.
param([string]$Dir, [int]$Minutes = 480, [switch]$Valendo, [int]$Vigia = 0)
$ErrorActionPreference = 'Stop'
if (-not $Dir) { throw 'falta -Dir' }
$Ensaio = -not $Valendo
$Raiz = 'C:\Users\USUARIO\taskbeat-soak-2c\base'
$M2c = 'C:\Users\USUARIO\codes\Rust\taskbeat\.claude\worktrees\m2c-impl-43ba8e'
$Base = 'C:\Users\USUARIO\codes\Rust\taskbeat\.claude\worktrees\m2c-soak-base'
New-Item -ItemType Directory -Force $Dir | Out-Null
$logFile = Join-Path $Dir $(if ($Vigia) { 'vigia.log' } else { 'involucro.log' })
function Log($m) { Add-Content -Path $logFile -Value "$(Get-Date -Format o) $m" -Encoding utf8 }
$instalado = Join-Path $env:LOCALAPPDATA 'Programs\Taskbeat\Taskbeat.exe'
$teste = Join-Path $Base 'target\release\taskbeat.exe'
$fechou = Join-Path $Dir 'dono-fechado.flag'
$reabriu = Join-Path $Dir 'dono-reaberto.flag'
$ref = Join-Path $Dir 'referencia-antes.txt'
$pw = (Get-Process -Id $PID).Path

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
# Apps de teste: só o exe da BASE, pelo caminho inteiro.
function AppsDeTeste { @(Get-Process -Name taskbeat -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -ieq $teste }) }

function Reabrir {
    if (-not (Test-Path $fechou)) { Log 'o Taskbeat do dono não foi fechado por este script: nada a reabrir'; return }
    if (Test-Path $reabriu) { Log 'já reaberto'; return }
    foreach ($p in AppsDeTeste) { Log "app de teste ainda aberto (pid $($p.Id)): encerrando"; if (-not $Ensaio) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }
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

# Pasta já usada: não sobrescreve nada e não mexe em nada.
foreach ($f in 'dono-fechado.flag', 'dono-reaberto.flag', 'wsl-pronto.flag', 'vai.flag', 'cancela.flag', 'fim-win.flag', 'fim.flag', 'win') {
    if (Test-Path (Join-Path $Dir $f)) { Log "ERRO: $Dir já foi usada ($f): nada feito"; exit 9 }
}
Log "início; pid $PID, sessão $((Get-Process -Id $PID).SessionId), ensaio $Ensaio, APPDATA $env:APPDATA, LOCALAPPDATA $env:LOCALAPPDATA, TEMP $env:TEMP"
$wsl = $null
try {
    # Conferências, antes de fechar qualquer coisa.
    $esp = Get-Content (Join-Path $Raiz 'scripts\esperado.json') -Raw | ConvertFrom-Json
    $h = @{ app = $teste; player = (Join-Path $M2c 'target\release\examples\ci_player.exe'); script = (Join-Path $M2c 'tools\soak-local.ps1'); amostra = (Join-Path $M2c 'tools\proc-sample.ps1') }
    foreach ($k in $h.Keys) {
        $x = (Get-FileHash $h[$k]).Hash.ToLower()
        if ($x -ne $esp.$k) { throw "$k : $($h[$k]) tem o hash $x, e não $($esp.$k)" }
        Log "hash ok: $k $($h[$k]) $($x.Substring(0,16))"
    }
    $vol = & (Join-Path $Raiz 'scripts\vol.ps1')
    Log "som do Windows: $vol"
    if ($vol -notmatch 'mudo True') { if ($Ensaio) { Log 'ENSAIO: sem o mudo, valendo pararia aqui' } else { throw 'o Windows não está mudo: o player seria audível' } }
    if (AppsDeTeste) { throw 'já há um app de teste aberto' }

    # WSL pronto (som no ar) antes de fechar o dono, para os dois saírem juntos.
    $av = '/mnt/c' + ($Dir.Substring(2) -replace '\\', '/')
    $modo = if ($Ensaio) { 'ensaio' } else { 'valendo' }
    $wsl = Start-Process -FilePath 'wsl.exe' -PassThru -WindowStyle Hidden -ArgumentList "-d Ubuntu -- bash -l /home/USUARIO/m2c/soak-wsl-base.sh $Minutes $av $modo $($esp.wsl) $($esp.wslscript)" -RedirectStandardOutput (Join-Path $Dir 'wsl.out') -RedirectStandardError (Join-Path $Dir 'wsl.err')
    $null = $wsl.Handle
    Log "WSL: pid $($wsl.Id), esperando ficar pronto"
    for ($i = 0; $i -lt 600 -and -not (Test-Path (Join-Path $Dir 'wsl-pronto.flag')) -and -not $wsl.HasExited; $i++) { Start-Sleep -Milliseconds 500 }
    if (-not (Test-Path (Join-Path $Dir 'wsl-pronto.flag'))) { throw "o WSL não ficou pronto: $((Get-Content (Join-Path $Dir 'wsl.out') -ErrorAction SilentlyContinue | Select-Object -Last 1))" }
    Log 'WSL pronto'

    # O instalado do dono, e a referência ANTES de fechar.
    $b = [S.W]::FindWindowW('TaskbeatTray', [IntPtr]::Zero)
    if ($b -eq [IntPtr]::Zero) { throw 'não achei a bandeja do Taskbeat do dono' }
    $dono = 0; [void][S.W]::GetWindowThreadProcessId($b, [ref]$dono)
    $dp = Get-Process -Id $dono
    if ($dp.Path -ine $instalado) { throw "a bandeja é de $($dp.Path), e não do instalado" }
    & $pw -NoProfile -ExecutionPolicy Bypass -File C:\Users\USUARIO\taskbeat-soak-2c\referencia.ps1 -Out $ref
    if (-not (Test-Path $ref) -or -not (Select-String -Path $ref -Pattern "^$dono \|" -Quiet)) { throw 'a referência não foi gravada com o Taskbeat do dono aberto' }
    Log "referência gravada com o dono (pid $dono) aberto: $ref"

    $v = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$pw`" -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Dir `"$Dir`" -Vigia $PID $(if ($Valendo) { '-Valendo' })" }
    Log "vigia: código $($v.ReturnValue), pid $($v.ProcessId)"
    if ($v.ReturnValue -ne 0) { throw 'a vigia não abriu' }

    if ($Ensaio) {
        Log "ENSAIO: aqui iria o Sair para o pid $dono ($($dp.Path), $($dp.MainModule.FileVersionInfo.FileVersion))"
        Set-Content $fechou 'ensaio'
        Set-Content (Join-Path $Dir 'vai.flag') 'ensaio'
        $win = Start-Process -FilePath $pw -WorkingDirectory $M2c -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile -Command "\"ensaio pwsh $PWD $PID\"; Start-Sleep 15"' -RedirectStandardOutput (Join-Path $Dir 'win.out') -RedirectStandardError (Join-Path $Dir 'win.err')
        $null = $win.Handle
        $am = Start-Process -FilePath $pw -PassThru -WindowStyle Hidden -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$Raiz\scripts\amostrador.ps1`" -Csv `"$Dir\amostrador.csv`" -ProcId $($win.Id) -EverySec 5" -RedirectStandardError (Join-Path $Dir 'amostrador.err')
        $null = $am.Handle
        $win.WaitForExit(); $am.WaitForExit(30000) | Out-Null
        Log "amostrador terminou: $($am.HasExited), código $(if ($am.HasExited) { $am.ExitCode })"
        Log "dono continua aberto: $(-not $dp.HasExited)"
    } else {
        Log "Sair para o pid $dono ($($dp.Path), $($dp.MainModule.FileVersionInfo.FileVersion))"
        Set-Content $fechou (Get-Date -Format o)
        [void][S.W]::PostMessageW($b, 0x111, [IntPtr]199, [IntPtr]::Zero)
        if (-not $dp.WaitForExit(30000)) { throw 'o Taskbeat do dono não saiu em 30 s' }
        Log 'o Taskbeat do dono saiu'
        for ($i = 0; $i -lt 20 -and (Instancia); $i++) { Start-Sleep -Milliseconds 250 }
        Set-Content (Join-Path $Dir 'vai.flag') (Get-Date -Format o)
        $win = Start-Process -FilePath $pw -WorkingDirectory $M2c -PassThru -WindowStyle Hidden -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File tools\soak-local.ps1 -Exe `"$teste`" -Minutes $Minutes -Out `"$Dir\win`"" -RedirectStandardOutput (Join-Path $Dir 'win.out') -RedirectStandardError (Join-Path $Dir 'win.err')
        $null = $win.Handle
        Log "soak do Windows: pid $($win.Id)"
        try {
            $am = Start-Process -FilePath $pw -PassThru -WindowStyle Hidden -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$Raiz\scripts\amostrador.ps1`" -Csv `"$Dir\amostrador.csv`" -Exe `"$teste`"" -RedirectStandardError (Join-Path $Dir 'amostrador.err')
            Log "amostrador: pid $($am.Id)"
        } catch { Log "amostrador não abriu: $_" }
        $win.WaitForExit(); Log "soak do Windows terminou: código $($win.ExitCode)"
    }
} catch {
    Log "ERRO: $_"
    if (-not (Test-Path (Join-Path $Dir 'vai.flag'))) { Set-Content (Join-Path $Dir 'cancela.flag') (Get-Date -Format o) }
} finally {
    try { Reabrir } catch { Log "ERRO ao reabrir: $_" }
    Set-Content (Join-Path $Dir 'fim-win.flag') (Get-Date -Format o)
    if ($wsl) { [void]$wsl.WaitForExit(1800000); Log "soak do WSL: terminou $($wsl.HasExited), código $(if ($wsl.HasExited) { $wsl.ExitCode })" }
    Log 'fim'
    Set-Content (Join-Path $Dir 'fim.flag') (Get-Date -Format o)
}
