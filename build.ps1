$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "Rust build failed" }
    New-Item -ItemType Directory -Path dist -Force | Out-Null
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
    Copy-Item (Join-Path $target "release\LeafNote.exe") "dist\轻笺主题版.exe"
    Copy-Item assets dist -Recurse -Force
    Copy-Item LICENSE,使用说明.txt,leafnote-theme-creator/assets/layouts/文献阅读.leaflayout dist -Force
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /optimize+ /r:System.Web.Extensions.dll /r:System.IO.Compression.dll /resource:gallery.json,gallery.json /out:dist\外观设置.exe Studio.cs GlobalSettings.cs
    if ($LASTEXITCODE -ne 0) { throw "Studio build failed" }
} finally { Pop-Location }
