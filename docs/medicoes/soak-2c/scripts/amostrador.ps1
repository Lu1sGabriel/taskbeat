# Amostrador só leitura da comparação com a base (NÃO existia na execução do m2c).
# uso: amostrador.ps1 -Csv <arquivo> [-Exe <caminho>] [-ProcId <pid>] [-EverySec 300] [-Max 0]
param([string]$Csv, [string]$Exe = '', [int]$ProcId = 0, [int]$EverySec = 300, [int]$Max = 0)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Amo {
  [StructLayout(LayoutKind.Sequential)] public struct M { public uint cb, pf; public UIntPtr pws, ws, a, b, c, d, pu, ppu, priv, wspriv; public ulong shc; }
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr OpenProcess(uint a, bool i, uint p);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool K32GetProcessMemoryInfo(IntPtr h, ref M m, uint cb);
  [DllImport("wtsapi32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool WTSQuerySessionInformationW(IntPtr s, int id, int cls, out IntPtr buf, out uint n);
  [DllImport("wtsapi32.dll")] static extern void WTSFreeMemory(IntPtr p);
  public static bool Mem(uint pid, out M m) {
    m = new M(); m.cb = (uint)Marshal.SizeOf(typeof(M));
    IntPtr h = OpenProcess(0x1000, false, pid); if (h == IntPtr.Zero) return false;
    try { return K32GetProcessMemoryInfo(h, ref m, m.cb); } finally { CloseHandle(h); }
  }
  // WTSSessionInfoEx (25): Level em 0, SessionId em 8, estado em 12, SessionFlags em 16 (0 bloqueada, 1 aberta).
  public static int Lock(int s) {
    IntPtr b; uint n; if (!WTSQuerySessionInformationW(IntPtr.Zero, s, 25, out b, out n)) return -2;
    try { if (n < 20 || Marshal.ReadInt32(b, 8) != s) return -3; int f = Marshal.ReadInt32(b, 16); return f == 0 ? 1 : f == 1 ? 0 : -1; } finally { WTSFreeMemory(b); }
  }
}
'@
$sess = (Get-Process -Id $PID).SessionId
for ($i = 0; -not $ProcId -and $i -lt 120; $i++) {
    $p = Get-Process -Name taskbeat -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $Exe } | Select-Object -First 1
    if ($p) { $ProcId = $p.Id } else { Start-Sleep -Milliseconds 500 }
}
if (-not $ProcId) { Set-Content $Csv 'app de teste não achado'; exit 2 }
Set-Content -Path $Csv -Value 't,ws_mb,ws_privado_mb,ws_compartilhado_mb,privada_mb,faltas_de_pagina,bloqueada'
function Mb($v) { ([double]$v.ToUInt64() / 1MB).ToString('F2', [cultureinfo]::InvariantCulture) }
$n = 0
while ($true) {
    $m = New-Object Amo+M
    if (-not (Get-Process -Id $ProcId -ErrorAction SilentlyContinue)) { break }
    if (-not [Amo]::Mem([uint32]$ProcId, [ref]$m)) { break }
    $sh = (([double]$m.ws.ToUInt64() - [double]$m.wspriv.ToUInt64()) / 1MB).ToString('F2', [cultureinfo]::InvariantCulture)
    Add-Content -Path $Csv -Value "$([DateTimeOffset]::UtcNow.ToUnixTimeSeconds()),$(Mb $m.ws),$(Mb $m.wspriv),$sh,$(Mb $m.priv),$($m.pf),$([Amo]::Lock($sess))"
    # De que o working set é feito (CSV ao lado). Uma falha aqui não para o resto.
    try { $null = & (Join-Path $PSScriptRoot 'composicao.ps1') -ProcId $ProcId -Csv ($Csv -replace '\.csv$', '-composicao.csv') } catch { Add-Content -Path ($Csv -replace '\.csv$', '-erros.txt') -Value "$(Get-Date -Format o) $_" }
    $n++
    if ($Max -gt 0 -and $n -ge $Max) { break }
    for ($k = 0; $k -lt $EverySec; $k += 5) { Start-Sleep -Seconds 5; if (-not (Get-Process -Id $ProcId -ErrorAction SilentlyContinue)) { exit 0 } }
}
