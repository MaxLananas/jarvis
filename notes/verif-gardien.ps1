$ErrorActionPreference = 'Continue'
$racine = 'C:\Users\MAXENCE\Documents\Proxtrace\Mods'
$src = Join-Path $racine 'scripts\gardien.ps1'
$tokens = $null
$errs = $null
[void][System.Management.Automation.Language.Parser]::ParseFile($src, [ref]$tokens, [ref]$errs)
if ($errs -and $errs.Count -gt 0) {
    'SYNTAXE KO :'
    $errs | Select-Object -First 5 | ForEach-Object { '  ligne ' + $_.Extent.StartLineNumber + ' : ' + $_.Message }
    exit 1
}
'syntaxe du gardien : OK'
$moi = $PID
Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'powershell.exe' -and $_.ProcessId -ne $moi -and $_.CommandLine -like '*scripts\gardien.ps1*' } | ForEach-Object {
    Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Seconds 3
Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{CommandLine='wscript.exe C:\Users\MAXENCE\Documents\Proxtrace\Mods\scripts\lancer-gardien.vbs'} | Out-Null
Start-Sleep -Seconds 12
$g = @(Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'powershell.exe' -and $_.CommandLine -like '*scripts\gardien.ps1*' })
'gardiens : ' + $g.Count + ' -> ' + (($g | ForEach-Object { $_.ProcessId }) -join ',')
$jarvis = Get-Process -Name 'proxtrace-jarvis' -ErrorAction SilentlyContinue
if ($jarvis) { $jarvis | ForEach-Object { 'JARVIS PID ' + $_.Id + ' demarre ' + $_.StartTime } } else { 'JARVIS ABSENT' }
'--- journal ---'
Get-Content (Join-Path $racine 'notes\gardien.log') -Tail 3
