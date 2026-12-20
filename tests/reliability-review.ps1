# Windows / PowerShell 7. Uses only synthetic media and a private loopback server.
param(
    [Parameter(Mandatory)] [string] $Python
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$tmp = Join-Path ([IO.Path]::GetTempPath()) "vgd-review-$([guid]::NewGuid())"
$media = New-Item -ItemType Directory "$tmp/media"
$oldApp = $env:APPDATA
$oldProxy = $env:HTTPS_PROXY
$oldHttp = $env:HTTP_PROXY
$oldBypass = $env:NO_PROXY
$oldReview = $env:VGD_REVIEW_DIR
$server = $null
$failures = @()

function Check-Streams($source, $output) {
    $a = ffmpeg -v error -xerror -i $source -map 0 -f streamhash -hash sha256 -
    if ($LASTEXITCODE -or !$a) { throw "Cannot decode $source" }
    $b = ffmpeg -v error -xerror -i $output -map 0 -f streamhash -hash sha256 -
    if ($LASTEXITCODE -or !$b -or (Compare-Object @($a) @($b))) { throw "Mismatch: $output" }
    Write-Host "PASS streams: $output"
}

function Invoke-Vgd {
    & $cli @args >> "$tmp/cli.log" 2>&1
    if ($LASTEXITCODE) { throw "vgd failed: $args" }
}

try {
    Write-Host "Results: $tmp"
    $env:APPDATA = (New-Item -ItemType Directory "$tmp/profile").FullName
    $env:VGD_REVIEW_DIR = $env:APPDATA
    $build = cargo build --manifest-path "$root/rust/Cargo.toml" -p vgd --bin vgd --message-format json 2> "$tmp/build.log"
    if ($LASTEXITCODE) { throw 'Build failed' }
    $artifacts = $build | ConvertFrom-Json | Where-Object reason -eq 'compiler-artifact'
    $cli = ($artifacts | Where-Object { $_.target.name -eq 'vgd' -and $_.executable }).executable
    $lib = ($artifacts | Where-Object { $_.target.name -eq 'vgd_core' }).filenames | Where-Object { $_ -like '*.rlib' }
    if (!$cli -or !$lib) { throw 'Missing CLI or core artifact' }
    rustc --edition 2021 --test "$PSScriptRoot/reliability-review.rs" -L "dependency=$(Split-Path $lib)" --extern "vgd_core=$lib" -o "$tmp/probes.exe"
    if ($LASTEXITCODE) { throw 'Probe compilation failed' }

    ffmpeg -v error -f lavfi -i testsrc2=size=480x270:rate=25 -f lavfi -i sine=frequency=523 -t 8 -c:v libx264 -c:a aac -movflags +faststart "$media/regtest.mp4"
    if ($LASTEXITCODE) { throw 'MP4 fixture failed' }
    ffmpeg -v error -i "$media/regtest.mp4" -vn "$media/reg.flac"
    if ($LASTEXITCODE) { throw 'FLAC fixture failed' }
    ffmpeg -v error -f lavfi -i sine=frequency=784 -t 9 "$media/second.flac"
    if ($LASTEXITCODE) { throw 'Second FLAC fixture failed' }
    Set-Content "$media/route.txt" 'origin' -Encoding ascii
    $url = 'http://127.0.0.1:18934'
    $server = Start-Process $Python -ArgumentList '-m http.server 18934 --bind 127.0.0.1' -WorkingDirectory $media.FullName -PassThru -RedirectStandardError "$tmp/http.log" -RedirectStandardOutput "$tmp/server.log"
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while (!(Get-NetTCPConnection -LocalPort 18934 -State Listen -OwningProcess $server.Id -ErrorAction SilentlyContinue)) {
        if ($server.HasExited -or [DateTime]::UtcNow -gt $deadline) { throw 'Cannot start private server on port 18934' }
        Start-Sleep -Milliseconds 100
    }
    $profile = New-Item -ItemType Directory "$env:APPDATA/VeryGoodDownloader"
    $opts = @{music_preset='medium';music_format='best';music_out_dir="$tmp/music";out_dir="$tmp/out";cookies='none';music_verify=$false;music_no_replace=$true;source_log=$false;lyrics=$false;proxy_mode='direct'}
    $opts | ConvertTo-Json | Set-Content "$profile/settings.json" -Encoding utf8NoBOM
    $common = @('-y','--no-sort','--no-thumb','--no-subs','-c','none','--no-substitutes','--no-verify')
    Invoke-Vgd @common "$url/regtest.mp4"
    Check-Streams "$media/regtest.mp4" "$tmp/out/regtest.mp4"
    $list = @{name='TestList';service='fixture';tracks=@(
        @{id='a';artist='Synth';title='First';url="$url/reg.flac";duration=8},
        @{id='b';artist='Synth';title='Second';url="$url/second.flac";duration=9}
    )}
    $list | ConvertTo-Json -Depth 4 | Set-Content "$tmp/list.json" -Encoding utf8NoBOM
    $link = "vgdlist:$tmp/list.json"
    Invoke-Vgd @common $link
    $tracks = @(Get-ChildItem "$tmp/music/TestList/*.flac" | Sort-Object Name)
    if ($tracks.Count -ne 2) { throw 'Expected two tracks' }
    Check-Streams "$media/reg.flac" $tracks[0].FullName
    Check-Streams "$media/second.flac" $tracks[1].FullName
    $before = ($tracks | Get-FileHash).Hash
    Invoke-Vgd @common $link
    if (Compare-Object $before (Get-ChildItem "$tmp/music/TestList/*.flac" | Get-FileHash).Hash) { throw 'Repeat changed files' }

    $opts.music_out_dir = "$tmp/sub"
    $opts.subscriptions = @(@{url=$link;name='TestList';seeded=$false;audio_only=$true;max_age_days=0;last_check=0})
    $opts | ConvertTo-Json -Depth 4 | Set-Content "$profile/settings.json" -Encoding utf8NoBOM
    foreach ($i in 1..3) { Invoke-Vgd sync }
    if (Get-ChildItem "$tmp/sub" -Recurse -Filter '*.flac') { throw 'Seeded tracks downloaded by sync' }
    Invoke-Vgd @common $link
    if (@(Get-ChildItem "$tmp/sub" -Recurse -Filter '*.flac').Count -ne 2) { $failures += 'manual CLI after sync' }
    $env:HTTPS_PROXY = 'http://127.0.0.1:1'
    $env:HTTP_PROXY = $env:HTTPS_PROXY
    $env:NO_PROXY = $null
    & "$tmp/probes.exe" --test-threads=1
    if ($LASTEXITCODE) { $failures += 'queue/proxy probes' }
    if ($failures.Count) { throw ($failures -join ', ') }
} finally {
    if ($server -and !$server.HasExited) { $server.Kill() }
    $env:APPDATA = $oldApp
    $env:HTTPS_PROXY = $oldProxy
    $env:HTTP_PROXY = $oldHttp
    $env:NO_PROXY = $oldBypass
    $env:VGD_REVIEW_DIR = $oldReview
}
