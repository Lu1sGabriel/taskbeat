# Retrato do que é do dono (só lê). uso: referencia.ps1 -Out <arquivo>
param([string]$Out)
$ErrorActionPreference = 'Continue'
$l = [Collections.Generic.List[string]]::new()
function A($t) { $l.Add([string]$t) }
A "## $(Get-Date -Format o)  sessao $((Get-Process -Id $PID).SessionId)  APPDATA=$env:APPDATA  LOCALAPPDATA=$env:LOCALAPPDATA"
A '# processos'
Get-CimInstance Win32_Process -Filter "Name='Taskbeat.exe'" | Sort-Object ProcessId | ForEach-Object { A "$($_.ProcessId) | $($_.CreationDate.ToString('o')) | $($_.CommandLine)" }
$exe = "$env:LOCALAPPDATA\Programs\Taskbeat\Taskbeat.exe"
A '# exe instalado'
A "$exe | $((Get-Item $exe).VersionInfo.FileVersion) | $((Get-Item $exe).Length) | $((Get-FileHash $exe).Hash)"
A '# Run'
A (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name Taskbeat -ErrorAction SilentlyContinue).Taskbeat
A '# extensao'
Get-ChildItem 'HKCU:\Software\Google\Chrome\NativeMessagingHosts', 'HKCU:\Software\Microsoft\Edge\NativeMessagingHosts', 'HKCU:\Software\Chromium\NativeMessagingHosts', 'HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts', 'HKCU:\Software\Vivaldi\NativeMessagingHosts' -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match 'taskbeat' } | Sort-Object Name | ForEach-Object { A "$($_.Name) = $($_.GetValue(''))" }
A '# Apps instalados'
Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall' | Where-Object { $_.GetValue('DisplayName') -like 'Taskbeat*' } | ForEach-Object { $k = $_; A $k.Name; $k.GetValueNames() | Sort-Object | ForEach-Object { A "  $_ = $($k.GetValue($_))" } }
foreach ($d in "$env:APPDATA\Taskbeat", "$env:LOCALAPPDATA\Taskbeat", "$env:LOCALAPPDATA\Programs\Taskbeat") {
    A "# arquivos $d"
    Get-ChildItem $d -Recurse -File -Force -ErrorAction SilentlyContinue | Sort-Object FullName | ForEach-Object { A "$($_.FullName.Substring($d.Length)) | $($_.Length) | $($_.LastWriteTime.ToString('o')) | $((Get-FileHash $_.FullName).Hash)" }
}
A '# disco'
A ((Get-PSDrive C).Free)
$l | Set-Content -Path $Out -Encoding utf8
