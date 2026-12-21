# Builds Room Left on Windows, working around two things a plain `cargo build` can trip on:
#
#   1. No Windows SDK. Without it the default MSVC toolchain cannot link, so this
#      uses the GNU toolchain with MinGW when C:\mingw64 is present.
#   2. A space in the path. MinGW's resource compiler cannot preprocess a file
#      under a folder like "C:\Users\First Last", so build output goes to a folder
#      without spaces when the project path has one.
#
# Usage:  scripts\build.ps1            release build
#         scripts\build.ps1 test       run the tests
#         scripts\build.ps1 bundle     build the app and Windows installer (needs npm)
#         scripts\build.ps1 run        build, then start Room Left with the flyout pinned open

param([ValidateSet("build", "test", "run", "bundle")][string]$Task = "build")

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (Test-Path "C:\mingw64\bin\gcc.exe") {
    $env:PATH = "C:\mingw64\bin;$env:PATH"
    $env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-gnu"
}
if ($root -match " " -and -not $env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR = "C:\roomleft-target"
}
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }

# Source locations in Rust panic messages survive stripping. Keep local
# checkout and profile paths out of installers, including paths with spaces.
if ($Task -eq "bundle") {
    $flags = @()
    if ($env:CARGO_ENCODED_RUSTFLAGS) {
        $flags += $env:CARGO_ENCODED_RUSTFLAGS
    } elseif ($env:RUSTFLAGS) {
        $flags += $env:RUSTFLAGS.Trim() -split '\s+'
    }
    if ($env:USERPROFILE) { $flags += "--remap-path-prefix=$env:USERPROFILE=/builder" }
    if ($env:CARGO_HOME) { $flags += "--remap-path-prefix=$env:CARGO_HOME=/cargo" }
    $flags += "--remap-path-prefix=$root=/room-left"
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
}

switch ($Task) {
    "test" {
        cargo test --workspace --locked
        exit $LASTEXITCODE
    }
    default {
        cargo build --locked -p roomleft --release --features custom-protocol
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        $exe = Join-Path $target "release\roomleft.exe"
        Write-Host "Built $exe"
        if ($Task -eq "run") { & $exe --pin }
        if ($Task -eq "bundle") {
            # MSVC normally statically links the WebView2 loader. MinGW needs
            # the DLL installed beside the executable, even in a custom target dir.
            $release = (Resolve-Path -LiteralPath (Join-Path $target "release")).Path
            $loader = Join-Path $release "WebView2Loader.dll"
            $config = Join-Path $release "nsis.config.json"
            $resources = @{}
            if (Test-Path -LiteralPath $loader) { $resources[$loader] = "WebView2Loader.dll" }
            $json = @{ bundle = @{ resources = $resources } } | ConvertTo-Json -Depth 4
            [IO.File]::WriteAllText($config, $json)
            $env:CARGO_TARGET_DIR = Split-Path -Parent $release
            Set-Location (Join-Path $root "app\src-tauri")
            npx.cmd --yes --package "@tauri-apps/cli@2.13.0" tauri bundle --ci --bundles nsis --config $config
            exit $LASTEXITCODE
        }
    }
}
