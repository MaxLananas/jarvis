$racine='C:\Users\MAXENCE\Documents\Proxtrace\Mods'
$tk=$null;$er=$null
[void][System.Management.Automation.Language.Parser]::ParseFile((Join-Path $racine 'scripts\gardien.ps1'),[ref]$tk,[ref]$er)
if ($er -and $er.Count -gt 0) { 'SYNTAXE KO'; $er | Select-Object -First 3 | ForEach-Object { '  ligne ' + $_.Extent.StartLineNumber + ' : ' + $_.Message } } else { 'SYNTAXE OK' }
$moi=$PID
Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'powershell.exe' -and $_.ProcessId -ne $moi -and $_.CommandLine -like '*scripts\gardien.ps1*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Seconds 3
Start-Process -FilePath 'wscript.exe' -ArgumentList (Join-Path $racine 'scripts\lancer-gardien.vbs')
Start-Sleep -Seconds 9
$g = @(Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'powershell.exe' -and $_.CommandLine -like '*scripts\gardien.ps1*' })
'GARDIENS=' + $g.Count + ' pid ' + (($g | ForEach-Object { $_.ProcessId }) -join ',')
$app = Get-Process -Name 'proxtrace-jarvis' -ErrorAction SilentlyContinue | Select-Object -First 1
if ($app) { 'APP pid ' + $app.Id + ' demarre ' + $app.StartTime.ToString('dd/MM HH:mm:ss') + ' | exe ' + [math]::Round($app.Path.Length/1MB,1) + ' Mo' }
$exe = Join-Path $racine 'target\release\proxtrace-jarvis.exe'
'EXE ecrit le ' + (Get-Item $exe).LastWriteTime.ToString('dd/MM HH:mm:ss') + ' | ' + (Get-Item $exe).Length + ' o'
