# Download the five English and Persian packs from the pinned tinytranslate
# commit and verify size and SHA256 against manifest/bundled.sha256.
param([string]$Out = "build/models")
$ErrorActionPreference = "Stop"
$manifest = Get-Content -Raw "manifest/languages.json" | ConvertFrom-Json
New-Item -ItemType Directory -Force -Path $Out | Out-Null
foreach ($line in Get-Content "manifest/bundled.sha256") {
    if (-not $line.Trim()) { continue }
    $parts = $line -split "\s+"
    $hash = $parts[0]; $file = $parts[1]; $size = [int64]$parts[2]
    $dest = Join-Path $Out $file
    $ok = $false
    if (Test-Path $dest) {
        $ok = ((Get-Item $dest).Length -eq $size) -and ((Get-FileHash $dest -Algorithm SHA256).Hash.ToLower() -eq $hash)
    }
    if (-not $ok) {
        $url = $manifest.base_url + $file
        Write-Host "download $url"
        Invoke-WebRequest -Uri $url -OutFile $dest -UseBasicParsing
    }
    $len = (Get-Item $dest).Length
    $got = (Get-FileHash $dest -Algorithm SHA256).Hash.ToLower()
    if ($len -ne $size) { throw "size mismatch for ${file}: $len vs $size" }
    if ($got -ne $hash) { throw "sha256 mismatch for ${file}" }
    Write-Host "ok $file $len"
}
