# Read-only watcher during a test (docs/COMMANDS.md "Watchers during a test"): new crash files, the session log's warnings and timings, the app process.
$app = Join-Path $env:APPDATA 'SideStick'
$crashes = Join-Path $app 'crashes'
$logs = Join-Path $app 'logs'
$start = Get-Date
$seenCrash = @{}
if (Test-Path $crashes) { Get-ChildItem $crashes | ForEach-Object { $seenCrash[$_.Name] = $true } }
$logFile = $null
$logLines = 0
$wasRunning = $false
$pattern = 'warn|error|fail|refus|panic|crash|offline|gone|lost|stuck|timeout|slow|gap|update rate|ms'
Write-Output ("[{0:HH:mm:ss}] spy started: {1}" -f (Get-Date), $app)
while ($true) {
    $now = Get-Date
    if (Test-Path $crashes) {
        Get-ChildItem $crashes | Where-Object { -not $seenCrash.ContainsKey($_.Name) } | ForEach-Object {
            $seenCrash[$_.Name] = $true
            Write-Output ("[{0:HH:mm:ss}] NEW CRASH FILE: {1}" -f $now, $_.FullName)
            Get-Content $_.FullName -TotalCount 12 | ForEach-Object { Write-Output "    $_" }
        }
    }
    if (Test-Path $logs) {
        $newest = Get-ChildItem $logs -Filter 'run-*.log' | Where-Object { $_.LastWriteTime -ge $start } |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($newest -and $newest.FullName -ne $logFile) {
            $logFile = $newest.FullName
            $logLines = 0
            Write-Output ("[{0:HH:mm:ss}] session log: {1}" -f $now, $newest.Name)
        }
        if ($logFile) {
            $all = @(Get-Content $logFile)
            if ($all.Count -gt $logLines) {
                $all[$logLines..($all.Count - 1)] | Where-Object { $_ -match $pattern } |
                    ForEach-Object { Write-Output ("[{0:HH:mm:ss}] log: {1}" -f $now, $_) }
                $logLines = $all.Count
            }
        }
    }
    $running = [bool](Get-Process SideStick -ErrorAction SilentlyContinue)
    if ($running -ne $wasRunning) {
        $state = if ($running) { 'running' } else { 'NOT RUNNING any more' }
        Write-Output ("[{0:HH:mm:ss}] SideStick {1}" -f $now, $state)
        $wasRunning = $running
    }
    Start-Sleep -Seconds 5
}
