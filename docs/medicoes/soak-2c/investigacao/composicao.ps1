# De que é feito o working set de um processo, só leitura (VirtualQueryEx e QueryWorkingSetEx
# não trazem página nenhuma). uso: composicao.ps1 -ProcId <pid> -Csv <arquivo> -Rotulo <texto> [-Top 12]
param([int]$ProcId, [string]$Csv, [string]$Rotulo = '', [int]$Top = 0)
$ErrorActionPreference = 'Stop'
if (-not ('Comp' -as [type])) {
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Comp {
  [StructLayout(LayoutKind.Sequential)] struct MBI { public IntPtr ba, ab; public uint ap; public ushort pt; public IntPtr sz; public uint st, pr, ty; }
  [StructLayout(LayoutKind.Sequential)] struct WSX { public IntPtr va; public ulong at; }
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr OpenProcess(uint a, bool i, uint p);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern IntPtr VirtualQueryEx(IntPtr h, IntPtr a, out MBI m, IntPtr l);
  [DllImport("kernel32.dll")] static extern bool K32QueryWorkingSetEx(IntPtr h, [In, Out] WSX[] p, uint cb);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern uint K32GetMappedFileNameW(IntPtr h, IntPtr a, StringBuilder s, uint n);
  // chave -> {residente, residente privada, comprometida} em páginas
  public static Dictionary<string, long[]> Run(uint pid) {
    var r = new Dictionary<string, long[]>();
    IntPtr h = OpenProcess(0x0410, false, pid); if (h == IntPtr.Zero) throw new Exception("OpenProcess " + Marshal.GetLastWin32Error());
    try {
      long a = 0; MBI m;
      while (VirtualQueryEx(h, (IntPtr)a, out m, (IntPtr)Marshal.SizeOf(typeof(MBI))) != IntPtr.Zero) {
        long sz = (long)m.sz; if (sz <= 0) break;
        if (m.st == 0x1000) {
          string k = m.ty == 0x20000 ? "privada" : null;
          if (k == null) {
            var s = new StringBuilder(512);
            K32GetMappedFileNameW(h, m.ba, s, 512);
            string f = s.ToString(); int i = f.LastIndexOf('\\'); f = i >= 0 ? f.Substring(i + 1).ToLowerInvariant() : "";
            k = (m.ty == 0x1000000 ? "imagem:" : "mapeada:") + (f == "" ? "(sem arquivo)" : f);
          }
          long[] v; if (!r.TryGetValue(k, out v)) { v = new long[3]; r[k] = v; }
          int n = (int)(sz / 4096); v[2] += n;
          for (int o = 0; o < n; o += 4096) {
            int c = Math.Min(4096, n - o); var p = new WSX[c];
            for (int j = 0; j < c; j++) p[j].va = (IntPtr)((long)m.ba + (o + (long)j) * 4096);
            if (K32QueryWorkingSetEx(h, p, (uint)(c * Marshal.SizeOf(typeof(WSX)))))
              for (int j = 0; j < c; j++) if ((p[j].at & 1) != 0) { v[0]++; if ((p[j].at & (1UL << 15)) == 0) v[1]++; }
          }
        }
        a = (long)m.ba + sz; if (a < 0) break;
      }
    } finally { CloseHandle(h); }
    return r;
  }
}
'@
}
$d = [Comp]::Run([uint32]$ProcId)
$t = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
function Mb($p) { ($p * 4096 / 1MB).ToString('F2', [cultureinfo]::InvariantCulture) }
if (-not (Test-Path $Csv)) { Set-Content $Csv 't,rotulo,tipo,residente_mb,residente_privada_mb,comprometida_mb' }
$d.GetEnumerator() | Where-Object { $_.Value[0] -gt 0 } | Sort-Object { - $_.Value[0] } | ForEach-Object { "$t,$Rotulo,$($_.Key),$(Mb $_.Value[0]),$(Mb $_.Value[1]),$(Mb $_.Value[2])" } | Add-Content $Csv
$g = @{ privada = 0L; imagem = 0L; mapeada = 0L }
foreach ($e in $d.GetEnumerator()) { $g[($e.Key -split ':')[0]] += $e.Value[0] }
"$Rotulo total $(Mb ($g.privada + $g.imagem + $g.mapeada)) MB: privada $(Mb $g.privada), imagem $(Mb $g.imagem), mapeada $(Mb $g.mapeada); privada comprometida $(Mb $d['privada'][2])"
if ($Top) { $d.GetEnumerator() | Sort-Object { - $_.Value[0] } | Select-Object -First $Top | ForEach-Object { "   $($_.Key) $(Mb $_.Value[0])" } }
