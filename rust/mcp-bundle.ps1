# Windows MCPB for clients with desktop extension support. No user profile files.
param(
    [string]$Dist = (Join-Path $PSScriptRoot 'dist\VeryGoodDownloader'),
    [string]$Release = (Join-Path (Split-Path $PSScriptRoot) 'release')
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$version = (Select-String -Path (Join-Path $PSScriptRoot 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$repo = 'https://github.com/Vivegass/very-good-downloader'
$manifest = [ordered]@{
    manifest_version = '0.3'
    name = 'vgd'
    display_name = 'Very Good Downloader'
    version = $version
    description = 'Search YouTube and Deezer and manage the local VGD download queue on Windows.'
    long_description = 'Requires Very Good Downloader for Windows. Enable local MCP and grant access in VGD settings. Keep VGD running for queue operations. Search works with the GUI closed.'
    author = @{ name = 'Vivegass'; url = 'https://github.com/Vivegass' }
    homepage = "$repo/blob/v$version/docs/MCP.md#english"
    repository = @{ type = 'git'; url = "$repo.git" }
    support = "$repo/issues"
    compatibility = @{ platforms = @('win32') }
    server = @{
        type = 'binary'
        entry_point = 'server/vgd-mcp.exe'
        mcp_config = @{ command = '${__dirname}/server/vgd-mcp.exe'; args = @() }
    }
}
New-Item -ItemType Directory -Force -Path $Release | Out-Null
$file = Join-Path $Release "vgd-mcp-$version.mcpb"
$stream = [IO.File]::Open($file, [IO.FileMode]::Create)
try {
    $zip = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create)
    try {
        $writer = [IO.StreamWriter]::new($zip.CreateEntry('manifest.json').Open(), [Text.UTF8Encoding]::new($false))
        try { $writer.WriteLine(($manifest | ConvertTo-Json -Depth 6)) } finally { $writer.Dispose() }
        foreach ($item in @('vgd-mcp.exe', 'bin/yt-dlp.exe')) {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $Dist $item), "server/$item") | Out-Null
        }
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path (Split-Path $PSScriptRoot) 'docs\MCP.md'), 'README.md') | Out-Null
    } finally { $zip.Dispose() }
} finally { $stream.Dispose() }
$hash = (Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText("$file.sha256", "$hash  $(Split-Path $file -Leaf)" + [Environment]::NewLine)
Write-Host "MCPB: $file ($hash)"
