# A version's zip, or a tester build's (DESIGN.md "Releases and reporting", "The release zip"), built on the PC, not in CI.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1 -Public            (the version Cargo.toml says)
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1 -Tester 1          (a tester build of it)
#   ... -Draft   (any branch, for trying it)
#
# -Public only builds from the public repo: a draft warns instead. The add-ons aren't in it: each is built and released from its
# own repo, then tools\addons-list.ps1 signs the list that says so.
#
# A real build comes from `main`, clean and up to date with GitHub: the commit written into the exe must be one that
# exists there (a squash merge gives a new one). -Draft skips that and names the zip "...-draft.zip": never shipped.
#
# What it does: the release exe (a windowed program: the `windowed` feature) with the version, tester build, date and commit written in (`sidestick_core::build`),
# its source paths cut to short names (no user name inside the exe), the guide's site (tools\guide\build.py, Python
# 3.12 in a venv under target\), the third-party licences (cargo-about), then target\dist\SideStick-<version>-t<n>.zip:
# SideStick.exe, guide\, CHANGELOG.md, LICENSE and THIRD_PARTY_LICENSES.html at its root (Windows' "Extract All" makes the
# folder). A version for everyone gets its signed file too, sidestick-1, which tells the SideSticks out there it's out: goes on our
# site after the release. Publishing it as a GitHub release is a separate step, by hand.
param(
    [switch] $Public,
    [int] $Tester,
    [switch] $Draft
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $root

function Stop-Release([string] $why) {
    Write-Host "release: $why" -ForegroundColor Red
    exit 1
}

# What a draft only warns about.
function Stop-Unless-Draft([string] $why, [string] $then) {
    if ($Draft) { Write-Host "release: $why (a draft goes on)" -ForegroundColor Yellow } else { Stop-Release "$why$then" }
}

# One or the other, never guessed: a version goes to everyone.
if ($Public -eq ($Tester -gt 0)) { Stop-Release 'say which: -Public (a version, for everyone) or -Tester <n> (a tester build).' }

# 1. Where it's built from.
$publicRepo = 'https://github.com/sidestick-gremlin/sidestick'
if ($Public) {
    $origin = "$(git remote get-url origin)".Trim() -replace '\.git$', ''
    if ($origin -ne $publicRepo) { Stop-Unless-Draft "this clone is $origin's, not the public repo's" ": build it from $publicRepo." }
}
$dirty = git status --porcelain
$branch = (git rev-parse --abbrev-ref HEAD).Trim()
if (-not $Draft) {
    if ($dirty) { Stop-Release 'the working tree has changes: commit or stash them first (or -Draft).' }
    if ($branch -ne 'main') { Stop-Release "on $branch, not main (or -Draft)." }
    git fetch -q origin main
    if ($LASTEXITCODE -ne 0) { Stop-Release 'git fetch failed.' }
    if ((git rev-parse HEAD).Trim() -ne (git rev-parse origin/main).Trim()) {
        Stop-Release 'main differs from GitHub''s: pull (or push) first (or -Draft).'
    }
}

# The key that signs it, looked at before the long build. The PC's folder, or the spare's file.
$signs = $Public -and -not $Draft
if ($signs) {
    if (-not $env:SIDESTICK_KEY) { Stop-Release 'SIDESTICK_KEY doesn''t name the signing key''s folder.' }
    cargo run -q --release -p sidestick-sign -- prove $env:SIDESTICK_KEY
    if ($LASTEXITCODE -ne 0) { Stop-Release 'the signing key doesn''t open.' }
}

# 2. What it is.
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$tag = if ($Public) { '' } else { "t$Tester" }
$date = Get-Date -Format 'yyyy-MM-dd'
$commit = (git rev-parse --short HEAD).Trim()
$name = "SideStick-$version" + $(if ($tag) { "-$tag" }) + $(if ($Draft) { '-draft' })
Write-Host "release: $name ($date, $commit)"

# The change log users read first (and What's new shows, built in): its section for this build written, not the
# draft's placeholder. A draft only warns.
$log = Get-Content CHANGELOG.md -Raw -Encoding UTF8
$heading = if ($Public) { "SideStick $version" } else { "Tester build $Tester" }
$section = [regex]::Match($log, "(?ms)^## $([regex]::Escape($heading))(?![\w.])(.*?)(?=^## |\z)")
$why = if (-not $section.Success) { "CHANGELOG.md has no '## $heading' section" }
    elseif ($section.Value -match 'not released yet') { "CHANGELOG.md's '$heading' still says 'not released yet'" }
    elseif ($section.Value -match "written when it's made") { "CHANGELOG.md's '$heading' still has the placeholder" }
if ($why) { Stop-Unless-Draft $why ': write it first.' }
# A version's is read by people who never had a tester build.
if ($Public -and $log -match '(?m)^## Tester build') { Stop-Unless-Draft 'CHANGELOG.md still has tester builds' ': out of it first.' }

# 3. The exe, in a target folder of its own (its flags differ: dev builds aren't rebuilt for it).
$env:SIDESTICK_TESTER = $tag
$env:SIDESTICK_BUILD_DATE = $date
$env:SIDESTICK_COMMIT = $commit
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
# One flag per item, split on 0x1F: a path with a space stays whole.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$root=SideStick",
    "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$rustupHome=rustup",
    # Microsoft's C++ runtime inside the exe: a fresh PC may not have it, and the program then doesn't open at all.
    '-Ctarget-feature=+crt-static'
) -join [char]0x1f
$targetDir = Join-Path $root 'target\release-zip'
# `windowed`: the zip's exe only is a windowed program, no console on a double-click.
cargo build --release -p sidestick-app --features windowed --target-dir $targetDir
if ($LASTEXITCODE -ne 0) { Stop-Release 'cargo build failed.' }
Remove-Item Env:\CARGO_ENCODED_RUSTFLAGS, Env:\SIDESTICK_TESTER, Env:\SIDESTICK_BUILD_DATE, Env:\SIDESTICK_COMMIT -ErrorAction SilentlyContinue
$exe = Join-Path $targetDir 'release\SideStick.exe'

# 4. No personal path inside: the user's folder (`Users\<name>`, `Users/<name>`), in either text form Windows uses. Not
# the bare name: a short one turns up in any big exe.
function Find-Personal([string] $text) {
    foreach ($word in @("Users\$env:USERNAME", "Users/$env:USERNAME")) {
        if ($text.IndexOf($word, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) { return $word }
    }
}
$bytes = [System.IO.File]::ReadAllBytes($exe)
foreach ($encoding in @([System.Text.Encoding]::ASCII, [System.Text.Encoding]::Unicode)) {
    $found = Find-Personal $encoding.GetString($bytes)
    if ($found) { Stop-Release "the exe holds `"$found`": a path wasn't cut (--remap-path-prefix)." }
}
Write-Host 'release: no personal path in the exe'

# It opens on any PC: nothing asked from Microsoft's C++ runtime, which Windows doesn't promise.
$imports = [System.Text.Encoding]::ASCII.GetString($bytes)
foreach ($dll in 'VCRUNTIME140', 'MSVCP140', 'api-ms-win-crt') {
    if ($imports.IndexOf($dll, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) { Stop-Release "the exe needs $dll (Microsoft's C++ runtime): crt-static didn't take." }
}

# 4, its links. Nothing leads to the private repo: a stranger would get "not found".
if ($Public -and [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($exe)).Contains('ktall/gremlin-rs')) {
    Stop-Unless-Draft 'the exe links to the private repo' ': its links first (Cargo.toml''s repository).'
}

# 4a. Never a test build: the practice server's key, only in one made with `--features practice` (IDEAS.md "The add-ons list").
$practice = Select-String -Path crates\app\src\addon_store.rs -Pattern '^const PRACTICE_KEY: &str = "(.+)"' | Select-Object -First 1
if (-not $practice) { Stop-Release 'the practice key isn''t where it was in addon_store.rs: this check needs it.' }
$text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($exe))
if ($text.Contains($practice.Matches[0].Groups[1].Value)) { Stop-Release 'the exe holds the practice key: a test build.' }

# 4b. The third-party licences: every crate the exe carries, its notice and licence
# text, from Cargo.lock (about.toml, about.hbs). A licence cargo-about can't place stops the build.
if (-not (Get-Command cargo-about -ErrorAction SilentlyContinue)) {
    Stop-Release 'cargo-about is missing: cargo install cargo-about --locked --features cli (README, Building from source).'
}
$licences = Join-Path $root 'target\THIRD_PARTY_LICENSES.html'
cargo about generate --fail --output-file $licences about.hbs
if ($LASTEXITCODE -ne 0) { Stop-Release 'cargo about found a licence it can''t place (about.toml).' }
$found = Find-Personal ([System.IO.File]::ReadAllText($licences))
if ($found) { Stop-Release "THIRD_PARTY_LICENSES.html holds `"$found`"." }

# 5. The guide's site.
$py = Join-Path $env:LOCALAPPDATA 'Programs\Python\Python312\python.exe'
$venv = Join-Path $root 'target\guide-venv\Scripts\python.exe'
if (-not (Test-Path $venv)) {
    if (-not (Test-Path $py)) { Stop-Release "no Python 3.12 at $py (README, Building from source)." }
    & $py -m venv (Join-Path $root 'target\guide-venv')
    if ($LASTEXITCODE -ne 0) { Stop-Release 'the guide''s venv failed.' }
}
& $venv -m pip install -q -r tools\guide\requirements.txt
if ($LASTEXITCODE -ne 0) { Stop-Release 'pip failed (tools\guide\requirements.txt).' }
& $venv tools\guide\build.py
if ($LASTEXITCODE -ne 0) { Stop-Release 'the guide''s build failed.' }

# 6. The zip.
$dist = Join-Path $root 'target\dist'
$stage = Join-Path $dist $name
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $exe $stage
Copy-Item -Recurse (Join-Path $root 'target\guide\site') (Join-Path $stage 'guide')
# The guide's theme (Zensical, MIT): its licence text beside its assets, from the installed package.
$zensical = Get-ChildItem (Join-Path $root 'target\guide-venv\Lib\site-packages') -Directory -Filter 'zensical_ui-*.dist-info' |
    Select-Object -First 1
$zensicalLicence = if ($zensical) { Join-Path $zensical.FullName 'licenses\LICENSE' }
if (-not $zensicalLicence -or -not (Test-Path $zensicalLicence)) { Stop-Release 'Zensical''s licence file isn''t in the venv.' }
Copy-Item $zensicalLicence (Join-Path $stage 'guide\assets\zensical-LICENSE')
Copy-Item CHANGELOG.md, LICENSE, $licences $stage
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$zip = "$stage.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
# Names with "/", as the zip format says: Compress-Archive writes "\", which other tools warn about.
$archive = [System.IO.Compression.ZipFile]::Open($zip, 'Create')
try {
    foreach ($file in Get-ChildItem $stage -Recurse -File) {
        $inside = $file.FullName.Substring($stage.Length + 1).Replace('\', '/')
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.FullName, $inside, 'Optimal')
    }
}
finally { $archive.Dispose() }
$size = [math]::Round((Get-Item $zip).Length / 1MB, 1)
Write-Host "release: $zip ($size MB)" -ForegroundColor Green
# 7. SideStick's own signed file (DESIGN.md "Settings", Updates), read back as SideStick does. On our site after the release is up: it
# names the zip's address there.
if ($signs) {
    $file = Join-Path $dist 'sidestick-1'
    cargo run -q --release -p sidestick-sign -- app --key $env:SIDESTICK_KEY --out $file "$stage.zip"
    if ($LASTEXITCODE -ne 0) { Stop-Release 'the signed file wasn''t made.' }
    Write-Host "release: $file, signed" -ForegroundColor Green
}
Write-Host 'release: try it before publishing: unzipped outside the repo, APPDATA on an empty folder.'
