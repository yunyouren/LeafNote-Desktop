param([Parameter(Mandatory)][string]$OutDir)
$ErrorActionPreference='Stop'
$out=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)
if(Test-Path -LiteralPath $out){throw "Choose a new output folder: $out"}
Push-Location "$PSScriptRoot/.."
try {
    cargo fmt --check
    if($LASTEXITCODE){throw 'Formatting failed'}
    cargo test --release --locked
    if($LASTEXITCODE){throw 'Rust tests failed'}
    & ./build-creator.ps1
    python -X utf8 -B tools/previews.py
    if($LASTEXITCODE){throw 'Preview tests failed'}
    & ./build.ps1
    foreach($mode in 'smoke','editorlab','previewlab','desktoplab'){
        & ./tools/qa.ps1 -Mode $mode
    }
    python -X utf8 -B tools/package.py $out
    if($LASTEXITCODE){throw 'Packaging failed'}
} finally { Pop-Location }
