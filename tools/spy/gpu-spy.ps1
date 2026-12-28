# Read-only: GPU use of Star Citizen, SideStick and the whole GPU (3D engines), every 5 s, plus SideStick's CPU.
Write-Output ("[{0:HH:mm:ss}] gpu spy started" -f (Get-Date))
$cores = [Environment]::ProcessorCount
while ($true) {
    $pids = @{}
    Get-Process StarCitizen, SideStick -ErrorAction SilentlyContinue | ForEach-Object { $pids[[string]$_.Id] = $_.ProcessName }
    try {
        $samples = (Get-Counter '\GPU Engine(*engtype_3D)\Utilization Percentage' -ErrorAction Stop).CounterSamples
    } catch {
        Write-Output ("[{0:HH:mm:ss}] GPU counters unreadable: {1}" -f (Get-Date), $_.Exception.Message)
        Start-Sleep -Seconds 5
        continue
    }
    $by = @{ 'StarCitizen' = 0.0; 'SideStick' = 0.0 }
    $total = 0.0
    foreach ($s in $samples) {
        $total += $s.CookedValue
        if ($s.InstanceName -match 'pid_(\d+)_') {
            $name = $pids[$Matches[1]]
            if ($name) { $by[$name] += $s.CookedValue }
        }
    }
    $cpu = ''
    $g = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "Name='SideStick'" -ErrorAction SilentlyContinue
    if ($g) { $cpu = '{0:N1} %' -f ($g.PercentProcessorTime / $cores) }
    Write-Output ("[{0:HH:mm:ss}] GPU 3D: total {1,5:N1} % | StarCitizen {2,5:N1} % | SideStick {3,5:N1} % | SideStick CPU {4}" -f (Get-Date), [math]::Min($total, 100), $by['StarCitizen'], $by['SideStick'], $cpu)
    Start-Sleep -Seconds 5
}
