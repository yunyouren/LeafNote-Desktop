param([Parameter(Mandatory)][string]$Work)
$ErrorActionPreference='Stop'
$src=Get-Content "$PSScriptRoot/../../src/theme.rs" -Raw -Encoding utf8
$a=$src.IndexOf('const TAPS:')
$b=$src.IndexOf('#[test]',$a)
if($a -lt 0 -or $b -le $a){throw 'Review mask extraction'}
$vs=Get-ChildItem 'C:/Program Files*/Microsoft Visual Studio/*/*/Common7/Tools/VsDevCmd.bat'|Select-Object -First 1
if(!$vs){throw 'MSVC not found'}
$dest=New-Item -ItemType Directory -Path $Work
Push-Location $dest.FullName
try{
    $src.Substring($a,$b-$a)+@"
#[no_mangle]
pub unsafe extern "C" fn resolve(data:*const u8,w:i32,h:i32,p:*mut u32){
    let pitch=((4*w+31)/32*4) as usize;
    resolve_mask(std::slice::from_raw_parts(data,pitch*h as usize*4),pitch,w as usize,
                 std::slice::from_raw_parts_mut(p,(w*h) as usize));
}
"@|Set-Content mask.rs -Encoding utf8
    rustc -O --crate-type cdylib mask.rs
    if($LASTEXITCODE){throw 'Mask build failed'}
    Copy-Item "$PSScriptRoot/probe.cpp" .
    cmd.exe /d /c "call `"$($vs.FullName)`" -arch=x64 >nul && cl /nologo /utf-8 /O2 /EHsc /std:c++17 probe.cpp user32.lib gdi32.lib d2d1.lib dwrite.lib psapi.lib"
    if($LASTEXITCODE){throw 'Probe build failed'}
    'engine,dpi,size,width,height,median_us,p95_us,delta_private,private,hits,total'|Set-Content frames.csv
    foreach($dpi in 96,120,144,192){
        foreach($size in 13,16){
            foreach($mode in 'gdi','dw','dw2'){
                ./probe.exe $mode $dpi $size |Add-Content frames.csv
                if($LASTEXITCODE){throw "Probe failed $mode"}
            }
        }
    }
    Get-Content frames.csv
}finally{Pop-Location}
