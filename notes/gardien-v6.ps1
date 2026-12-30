$racine='C:\Users\MAXENCE\Documents\My Jarvis\Mods'
$tk=$null;$er=$null
[void][System.Management.Automation.Language.Parser]::ParseFile((Join-Path $racine 'scripts\gardien.ps1'),[ref]$tk,[ref]$er)
if ($er -and $er.Count -gt 0) { 'SYNTAXE KO'; $er | Select-Object -First 3 | ForEach-Object { '  ligne ' + $_.Extent.StartLineNumber + ' : ' + $_.Message } } else { 'SYNTAXE OK' }
$t = Join-Path $racine 'notes\tunnel.txt'
$url = ((Get-Content $t | Where-Object { $_ -like 'url=*' } | Select-Object -First 1) -replace '^url=','').Trim()
$code = & 'C:\Windows\System32\curl.exe' -s -o NUL -w '%{http_code}' -m 8 "$url/px1/hello"
'SONDE ' + $url + ' -> HTTP ' + $code
if ([int]$code -ge 200 -and [int]$code -lt 500) { 'VERDICT: le gardien annoncera cette adresse' } else { 'VERDICT: le gardien ne l annoncera pas' }
$moi=$PID
Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'powershell.exe' -and $_.ProcessId -ne $moi -and $_.CommandLine -like '*scripts\gardien.ps1*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Seconds 3
Start-Process -FilePath 'wscript.exe' -ArgumentList (Join-Path $racine 'scripts\lancer-gardien.vbs')
Start-Sleep -Seconds 10
'GARDIENS=' + @(Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'powershell.exe' -and $_.CommandLine -like '*scripts\gardien.ps1*' }).Count
