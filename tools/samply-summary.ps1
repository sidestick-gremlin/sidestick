# Reads a samply profile of SideStick (docs/COMMANDS.md "Profiling"): per thread, the functions using the most
# CPU, self and with callees, named through `samply load`'s local symbol server.
param([string]$Profile, [string]$Server, [int]$Top = 30)
if ($Profile.EndsWith(".gz")) {
    $in = [IO.Compression.GZipStream]::new([IO.File]::OpenRead((Resolve-Path $Profile)), [IO.Compression.CompressionMode]::Decompress)
    $text = [IO.StreamReader]::new($in).ReadToEnd(); $in.Dispose()
} else { $text = Get-Content $Profile -Raw }
$p = $text | ConvertFrom-Json
$libs = $p.libs
foreach ($t in $p.threads) {
    $n = $t.samples.length
    if ($n -lt 50) { continue }
    $frames = $t.frameTable; $funcs = $t.funcTable; $res = $t.resourceTable; $stacks = $t.stackTable
    # Name every frame (one request to samply's symbol server).
    $libIdx = @{}; $memoryMap = @(); $stack = @(); $order = @()
    for ($f = 0; $f -lt $frames.length; $f++) {
        $r = $funcs.resource[$frames.func[$f]]
        if ($r -eq $null -or $r -lt 0) { continue }
        $l = $res.lib[$r]
        if (-not $libIdx.ContainsKey($l)) { $libIdx[$l] = $memoryMap.Count; $memoryMap += ,@($libs[$l].debugName, $libs[$l].breakpadId) }
        $stack += ,@($libIdx[$l], [int64]$frames.address[$f]); $order += $f
    }
    $name = @{}
    $body = @{ memoryMap = $memoryMap; stacks = @(,$stack) } | ConvertTo-Json -Depth 6 -Compress
    $resp = Invoke-RestMethod -Method Post -Uri "$Server/symbolicate/v5" -Body $body -ContentType 'application/json'
    $syms = $resp.results[0].stacks[0]
    for ($i = 0; $i -lt $order.Count; $i++) {
        $f = $order[$i]; $fn = $syms[$i].function
        if (-not $fn) { $fn = '?' }
        $lib = $libs[$res.lib[$funcs.resource[$frames.func[$f]]]].name
        # Generic arguments make names unreadable and split one function in many: cut them.
        $fn = [regex]::Replace($fn, '<[^<>]*>', ''); $fn = [regex]::Replace($fn, '<[^<>]*>', ''); $fn = [regex]::Replace($fn, '<[^<>]*>', '')
        $name[$f] = "$fn [$lib]"
    }
    $label = { param($f) if ($name.ContainsKey($f)) { $name[$f] } else { "?" } }
    $self = @{}; $incl = @{}; $total = 0.0
    for ($s = 0; $s -lt $n; $s++) {
        $st = $t.samples.stack[$s]
        if ($st -eq $null) { continue }
        $w = 1.0; if ($t.samples.threadCPUDelta) { $w = [double]$t.samples.threadCPUDelta[$s] }
        if ($w -le 0) { continue }
        $total += $w
        $leaf = & $label $stacks.frame[$st]
        $self[$leaf] = $w + [double]$self[$leaf]
        $seen = @{}
        while ($st -ne $null) {
            $k = & $label $stacks.frame[$st]
            if (-not $seen.ContainsKey($k)) { $seen[$k] = 1; $incl[$k] = $w + [double]$incl[$k] }
            $st = $stacks.prefix[$st]
        }
    }
    Write-Output ""
    Write-Output "=== thread '$($t.name)': CPU $([math]::Round($total / 1000)) ms ==="
    Write-Output "-- self (ms, share of the thread):"
    $self.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First $Top | ForEach-Object {
        "{0,8:N1} {1,6:P1}  {2}" -f ($_.Value / 1000), ($_.Value / $total), $_.Name }
    Write-Output "-- with callees:"
    $incl.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First (2 * $Top) | ForEach-Object {
        "{0,8:N1} {1,6:P1}  {2}" -f ($_.Value / 1000), ($_.Value / $total), $_.Name }
}
