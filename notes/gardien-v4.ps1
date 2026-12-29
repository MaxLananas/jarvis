$racine='C:\Users\MAXENCE\Documents\Proxtrace\Mods'
$tk=$null;$er=$null
[void][System.Management.Automation.Language.Parser]::ParseFile((Join-Path $racine 'scripts\gardien.ps1'),[ref]$tk,[ref]$er)
if ($er -and $er.Count -gt 0) { 'SYNTAXE KO'; $er | Select-Object -First 3 | ForEach-Object { '  ligne ' + $_.Extent.StartLineNumber + ' : ' + $_.Message } } else { 'SYNTAXE OK' }
$moi=$PID
Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'powershell.exe' -and $_.ProcessId -ne $moi -and $_.CommandLine -like '*scripts\gardien.ps1*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Seconds 3
Start-Process -FilePath 'wscript.exe' -ArgumentList (Join-Path $racine 'scripts\lancer-gardien.vbs')
Start-Sleep -Seconds 8
'gardiens : ' + @(Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'powershell.exe' -and $_.CommandLine -like '*scripts\gardien.ps1*' }).Count
