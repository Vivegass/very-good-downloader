# PowerShell 7. Restore the frozen C01.R1 patch only in a disposable copy
# of the C00.B workspace. Build a research CLI from that copy and the locked
# crates.io source. Do not edit the registry, workspace manifests or lockfile.
param([switch]$KeepBuild)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot/../.."
$temp = New-Item -ItemType Directory -Path "$env:TEMP/opencode/nepilot-$([guid]::NewGuid())"
Write-Host "C01: $temp"
$metadata = cargo metadata --format-version 1 --offline --locked --filter-platform x86_64-pc-windows-msvc --manifest-path "$root/rust/Cargo.toml" | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata' }
$pkg = $metadata.packages | Where-Object { $_.name -eq 'ureq' -and $_.version -eq '3.5.2' -and $_.source -like 'registry+*' }
if (@($pkg).Count -ne 1) { throw 'ureq 3.5.2' }
Copy-Item -Recurse (Split-Path $pkg.manifest_path) "$temp/ureq"
Push-Location "$temp/ureq"
try {
    git apply --no-index "$PSScriptRoot/ureq-3.5.2-keepalive.patch"
    if ($LASTEXITCODE) { throw 'ureq patch' }
} finally { Pop-Location }

$work = New-Item -ItemType Directory "$temp/rust"
foreach ($item in 'Cargo.toml','Cargo.lock','app.ico','app.png','assets','core','desktop','android','uniffi-bindgen') {
    Copy-Item -Recurse "$root/rust/$item" $work
}
New-Item -ItemType Directory "$temp/spicetify" | Out-Null
Copy-Item "$root/spicetify/vgd.js" "$temp/spicetify/"
New-Item -ItemType Directory "$temp/docs" | Out-Null
Copy-Item "$root/docs/I18N_DICTIONARY_EN.json" "$temp/docs/"
Push-Location $temp
try {
    git apply --no-index --ignore-space-change "$PSScriptRoot/netease-c01-r1.patch"
    if ($LASTEXITCODE) { throw 'C01.R1 archive patch' }
} finally { Pop-Location }
Add-Content "$work/Cargo.toml" "`n[patch.crates-io]`nureq = { path = `"../ureq`" }"
$http = "$work/core/src/http.rs"
$src = Get-Content -Raw $http
$builder = 'let builder = ureq::Agent::config_builder();'
$gate = 'const PILOT_KEEPALIVE: bool = false;'
if (!$src.Contains($gate) -or !$src.Contains($builder)) { throw 'http.rs' }
$src = $src.Replace($builder, 'let builder = ureq::Agent::config_builder().tcp_keepalive(pilot);')
$src.Replace($gate, 'const PILOT_KEEPALIVE: bool = true;') | Set-Content -NoNewline $http
$target = Join-Path $temp 'target'
cargo build --offline --manifest-path "$work/Cargo.toml" --target-dir $target -p vgd --bin vgd
if ($LASTEXITCODE) { throw 'cargo build' }
Copy-Item "$target/debug/vgd.exe" "$temp/vgd.exe"
if (!$KeepBuild) { Remove-Item -Recurse -Force -LiteralPath $target }
Write-Output "$temp/vgd.exe"
