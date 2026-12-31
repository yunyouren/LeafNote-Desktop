$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    $kit = "leafnote-theme-creator"
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
    $target = Join-Path $target "creator"
    cargo build --locked --release --features creator --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw "Preview build failed" }
    Copy-Item (Join-Path $target "release\LeafNote.exe") "$kit/scripts/preview.exe" -Force
    Copy-Item assets "$kit/scripts" -Recurse -Force
    python -X utf8 "$kit/scripts/leaf.py" catalog -o gallery.json --force
    if ($LASTEXITCODE -ne 0) { throw "Gallery failed" }
    python -X utf8 -B "$kit/scripts/test_leaf.py"
    if ($LASTEXITCODE -ne 0) { throw "Creator tests failed" }
} finally { Pop-Location }
