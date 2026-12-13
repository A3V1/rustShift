# Run from the repository root with a current Rust toolchain, uv and Python 3.13.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$build = Join-Path $root 'target'
New-Item -ItemType Directory -Force $build | Out-Null
$env:TEMP = $build
$env:TMP = $build
$env:UV_CACHE_DIR = "$build/nb-cache"
$env:UV_HTTP_TIMEOUT = '150'

function Get-DemoArchive($url, $name, $sha256, $dest) {
    $file = Join-Path $build $name
    if (!(Test-Path $file)) {
        curl.exe -fsSL --retry 2 $url -o $file
        if ($LASTEXITCODE) { throw "Download failed for $name" }
    }
    if ((Get-FileHash $file).Hash -ne $sha256) { throw "Checksum mismatch for $name" }
    New-Item -ItemType Directory -Force $dest | Out-Null
    tar.exe -xf $file -C $dest
    if ($LASTEXITCODE) { throw "Extraction failed for $name" }
}

Get-DemoArchive 'https://codeload.github.com/netbox-community/netbox/tar.gz/refs/tags/v4.4.10' 'nb44.tar.gz' 'CBE9C196E37C0586D5E92480D326F9EC014636E7B0455C96025D1F906458BB8C' $build
Get-DemoArchive 'https://repo.maven.apache.org/maven2/io/zonky/test/postgres/embedded-postgres-binaries-windows-amd64/16.4.0/embedded-postgres-binaries-windows-amd64-16.4.0.jar' 'nb-pg.jar' '5748A1B03F3771CD7A6D8AA624975E2777F62525694BF63AF9640DEAA48CC87A' "$build/nb-pg"
tar.exe -xf "$build/nb-pg/postgres-windows-x86_64.txz" -C "$build/nb-pg"
if ($LASTEXITCODE) { throw 'PostgreSQL extraction failed' }
Get-DemoArchive 'https://api.nuget.org/v3-flatcontainer/redis-64/3.0.503/redis-64.3.0.503.nupkg' 'nb-redis.zip' '0A8B9A4966AC1486089FF9706F4D3AD92F7E841FBB96F213FE7B45C5DB066233' "$build/nb-redis"

$python = "$build/nb-env/Scripts/python.exe"
if (!(Test-Path $python)) {
    uv venv "$build/nb-env" --python 3.13
    if ($LASTEXITCODE) { throw 'Failed to create Python environment' }
}
# Use the prebuilt psycopg wheel on Windows.
(Get-Content "$build/netbox-4.4.10/requirements.txt") -replace 'psycopg\[c,pool\]', 'psycopg[binary,pool]' |
    Set-Content "$build/nb-win.txt" -Encoding ascii
uv pip install --python $python -r "$build/nb-win.txt"
if ($LASTEXITCODE) { throw 'Python dependency installation failed' }
cargo build --locked --manifest-path "$root/Cargo.toml" --bin rustshift
if ($LASTEXITCODE) { throw 'RustShift build failed' }
cargo build --locked --manifest-path "$PSScriptRoot/Cargo.toml"
if ($LASTEXITCODE) { throw 'Sites API build failed' }
