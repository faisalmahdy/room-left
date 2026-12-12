# Builds Sisa on Windows, working around two things a plain `cargo build` can trip on:
#
#   1. No Windows SDK. Without it the default MSVC toolchain cannot link, so this
#      uses the GNU toolchain with MinGW when C:\mingw64 is present.
#   2. A space in the path. MinGW's resource compiler cannot preprocess a file
#      under a folder like "C:\Users\First Last", so build output goes to a folder
#      without spaces when the project path has one.
#
# Usage:  scripts\build.ps1            release build
#         scripts\build.ps1 test       run the tests
#         scripts\build.ps1 run        build, then start Sisa with the flyout pinned open

param([ValidateSet("build", "test", "run")][string]$Task = "build")

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (Test-Path "C:\mingw64\bin\gcc.exe") {
    $env:PATH = "C:\mingw64\bin;$env:PATH"
    $env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-gnu"
}
if ($root -match " " -and -not $env:CARGO_TARGET_DIR) {
    $env:CARGO_TARGET_DIR = "C:\sisa-target"
}
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }

switch ($Task) {
    "test" { cargo test --workspace }
    default {
        cargo build -p sisa --release --features custom-protocol
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        $exe = Join-Path $target "release\sisa.exe"
        Write-Host "Built $exe"
        if ($Task -eq "run") { & $exe --pin }
    }
}
