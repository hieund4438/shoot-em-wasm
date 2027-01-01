# Starts the desktop app on Windows and fails unless it is still running without an error after a while.
# Wine is no replacement for this: it runs programs that crash on Windows.
param([Parameter(Mandatory)][string]$Exe, [int]$Seconds = 20)
$ErrorActionPreference = 'Stop'
$log = New-TemporaryFile
$app = Start-Process $Exe -PassThru -RedirectStandardError $log
$null = $app.Handle # keeps the exit code readable
$ended = $app.WaitForExit($Seconds * 1000)
if (-not $ended) { Stop-Process $app; $app.WaitForExit() }
$errors = Get-Content $log -Raw
Write-Host $errors
if ($ended) { throw ('The app ended by itself with exit code 0x{0:X8}' -f $app.ExitCode) }
# After a panic the app stays open to show a message, so its output has to be checked too.
if ($errors -match 'has to close') { throw 'The app showed an error' }
Write-Host "The app was still running after $Seconds seconds"
