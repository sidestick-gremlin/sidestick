# The signed list of add-ons (IDEAS.md "The add-ons list in Settings"): what every SideStick asks for to know which add-ons are out. Run on
# the PC that has the key, once an add-on's zip was tried and before its release, so the list can be reviewed with it.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\addons-list.ps1 -Zips <the zips, as they were tried>
#   ... -FirstList     (the very first list: none is published to keep entries from)
#   ... -Check         (once the list is on our site: it and the zips downloaded again, checked as SideStick does)
#
# -Zips: the zips on this PC, the ones that were tried. What the signature is for is the day someone takes our GitHub account, so
# the list names these, never a copy from there. A zip already published is compared too: one byte apart and nothing is signed.
# The other add-ons' entries stay as published.
#
# Writes target\dist\addons-1. Nothing to type: the key is locked to this Windows account, in the folder SIDESTICK_KEY names
# (outside the repos). Putting the list on our site is a step of its own, after the zip's release: it's what offers it.
param(
    [Parameter(Mandatory)] [string[]] $Zips,
    [switch] $FirstList,
    [switch] $Check
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# `-File` gives "a.zip,b.zip" as one word.
$Zips = @($Zips -split ',' | ForEach-Object { (Resolve-Path $_.Trim()).Path })
Set-Location (Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path))

function Stop-List([string] $why) {
    Write-Host "addons-list: $why" -ForegroundColor Red
    exit 1
}

# The signing tool's answer, its own words on a failure.
function Invoke-Sign {
    $said = cargo run -q --release -p sidestick-sign -- @args
    if ($LASTEXITCODE -ne 0) { Stop-List "stopped at `"$($args[0])`" (above)." }
    $said
}

# $true once it's there. -OrNot: $false when nothing is at that address yet; any other failure stops, like without it.
function Get-Published([string] $address, [string] $to, [switch] $OrNot) {
    # Never a copy kept on the way: our site's may be 10 minutes old.
    try { Invoke-WebRequest -UseBasicParsing -Uri "${address}?$([DateTime]::UtcNow.Ticks)" -Headers @{ 'Cache-Control' = 'no-cache' } -OutFile $to }
    catch {
        $answer = $_.Exception.Response
        if ($OrNot -and $answer -and [int]$answer.StatusCode -eq 404) { return $false }
        Stop-List "can't read ${address}: $($_.Exception.Message)"
    }
    $true
}

$dist = 'target\dist'
$near = Join-Path $dist 'published'
if (Test-Path $near) { Remove-Item -Recurse -Force $near }
New-Item -ItemType Directory -Force $near | Out-Null
$list = Join-Path $dist 'addons-1'

# 1. Each zip already published is the one tried here. -Check wants them all out.
$address = Invoke-Sign address
$from = @(Invoke-Sign zip-addresses @Zips)
$published = @(for ($i = 0; $i -lt $Zips.Count; $i++) {
    $copy = Join-Path $near (Split-Path -Leaf $Zips[$i])
    if (-not (Get-Published $from[$i] $copy -OrNot:(-not $Check))) {
        Write-Host "addons-list: $($from[$i]) isn't out yet: its release goes first, the list after"
        continue
    }
    if ((Get-FileHash $copy -Algorithm SHA256).Hash -ne (Get-FileHash $Zips[$i] -Algorithm SHA256).Hash) {
        Stop-List "$($from[$i]) isn't the zip on this PC. Nothing is signed."
    }
    $copy
})
if ($published.Count) { Write-Host "addons-list: $($published.Count) of $($Zips.Count) published, the same as here" -ForegroundColor Green }

if ($Check) {
    $copy = Join-Path $near 'addons-1'
    [void](Get-Published $address $copy)
    Invoke-Sign check $copy @published
    exit 0
}

# 2. The list, signed. The published one, never a copy on this disk: its other entries stay (the tool checks its signature).
if (-not $env:SIDESTICK_KEY) { Stop-List 'SIDESTICK_KEY doesn''t name the signing key''s folder.' }
$keep = @()
if (-not $FirstList) {
    $before = Join-Path $near 'addons-1.before'
    [void](Get-Published $address $before)
    $keep = @('--keep', $before)
}
Invoke-Sign list --key $env:SIDESTICK_KEY --out $list --new 'addons\new.toml' @keep @Zips
Write-Host "addons-list: $list, signed. On our site as it is once the zips are released, then -Check." -ForegroundColor Green
