param($root,$id,$seconds,$engine)
$env:LEAF_ENGINE=$engine
$env:LEAF_SHOWCASE="1"
. "$PSScriptRoot/common.ps1"
function Start-TestNotes([int]$answer=0) {
 if([LeafWin]::FindWindow($c,'LeafNoteHost') -ne [IntPtr]::Zero){throw 'busy'}
 $env:LEAF_ANSWER="$answer"
 $script:p=Start-Process $exe -WindowStyle Hidden -PassThru
 $deadline=[DateTime]::UtcNow.AddSeconds(15)
 while(![IO.File]::Exists("$root/ready-$($p.Id)")){
    if($p.HasExited){throw 'QA exited during startup'}
    if([DateTime]::UtcNow -gt $deadline){$p.Kill();throw 'QA timeout'}
    Start-Sleep -Milliseconds 25
 }
 # A later launch in this test may reuse the same process ID.
 [IO.File]::Move("$root/ready-$($p.Id)", "$root/started-$($p.Id)-$([guid]::NewGuid())")
 $script:win=[LeafWin]::FindWindow($c,'LeafNoteHost')
 $owner=0
 [void][LeafWin]::GetWindowThreadProcessId($win,[ref]$owner)
 if($owner -ne $p.Id){$p.Kill();throw 'Wrong QA host'}
 if($answer -and !(Test-Path "$dir/asked-$($p.Id)")){$p.Kill();throw "Expected recovery prompt"}
 $script:h=[LeafWin]::FindWindow($c,'轻笺')
 $script:e=[LeafWin]::GetWindow($h,5)
}
function Stop-TestNotes {
 [void][LeafWin]::SendMessage($win,32768,7,0)
 if(!$p.WaitForExit(5000)){$p.Kill();throw 'Exit timeout'}
 if($p.ExitCode -ne 0){throw 'crashed'}
}
function Select-Form([int]$id){[void][LeafWin]::SendMessage($h,32768,$id,0)}
function Invoke-Point([int]$x,[int]$y,[int]$m=514){[void][LeafWin]::SendMessage($h,$m,0,[int]($x*$zoom)+65536*[int]($y*$zoom))}
$note=@{x=40;y=80;width=[int](520*$zoom);height=[int](360*$zoom);text='原来的笔记';top=$true;fold=$false;color=0;alpha=255;font=16;todo=$false;markdown=$true;title='测试便签'}

$note.title="周末手记"
$note.text="## 海边的两天`n周六，搭早班车去海岸线。`n`n- 带上相机和一本书`n- 沿着栈道走到灯塔`n- 日落前回到码头"
$note.style=@{kind=0;layout=2;cover_height=105;depth=2;bg=16185595;ink=1911610;size=17}
ConvertTo-Json -InputObject @($note) -Depth 6 | Set-Content $file
Start-TestNotes
try{
 Start-Sleep -Milliseconds 550
 Copy-Item "$dir/reading.bin" "$root/coast.bin"
 Select-Form 150
 $deadline=[DateTime]::UtcNow.AddSeconds(26)
 while(!(Test-Path "$dir/center-ok")){
    if(Test-Path "$dir/center-error"){throw (Get-Content "$dir/center-error" -Raw)}
    if([DateTime]::UtcNow -gt $deadline){throw 'Settings center timeout'}
    Start-Sleep -Milliseconds 100
 }
}finally{Stop-TestNotes}
$note.Remove('style')
$note.title="轻笺开发"
$note.text=""
$note.height=[int](320*$zoom)
$note.files=@{paths=@("$root/TODO.md","$root/README.md","$root/DONE.md");selected=0}
"## 本周发布计划`n- [x] 整理使用指南`n- [x] 更新四套内置插画`n- [ ] 检查便携版与创作工具`n`n**周五**  ·  收集第一轮反馈" | Set-Content "$root/TODO.md"
ConvertTo-Json -InputObject @($note) -Depth 6 | Set-Content $file
Start-TestNotes
function Invoke-Scene([int]$op) {
    if([LeafWin]::SendMessage($win,32768,530,$op).ToInt32() -ne 1){throw "Failed to capture scene $op"}
}
try{
    Start-Sleep -Milliseconds 550
    Copy-Item "$dir/reading.bin" "$root/tabs.bin"
    Invoke-Scene 253
    Copy-Item "$dir/editor.bin" "$root/editor.bin"
}finally{Stop-TestNotes}
$note.Remove('files')
$fixtures=@(
    @("周末手记","生活","沿着栈道走到灯塔"),
    @("版本计划","轻笺开发","复核便携版和主题创作工具"),
    @("本月书单","阅读","读完《山茶文具店》"),
    @("灵感速记","轻笺开发","给便签添加更多版式")
)
$notes=foreach($sample in $fixtures){
    $entry=$note.Clone()
    $entry.title,$entry.group,$entry.text=$sample
    $entry
}
ConvertTo-Json -InputObject $notes -Depth 6 | Set-Content $file
Start-TestNotes
try{
    $scenes=[ordered]@{'manager'=250;'workspaces'=251;'filtered'=254;'no-match'=255}
    foreach($name in $scenes.Keys){
        $op=$scenes[$name]
        $frame="$dir/popup.bin"
        if(Test-Path $frame){Move-Item -LiteralPath $frame -Destination "$root/previous-$op.bin"}
        Invoke-Scene $op
        Start-Sleep -Milliseconds 450
        Copy-Item "$dir/popup.bin" "$root/$name.bin"
        Invoke-Scene 252
    }
}finally{Stop-TestNotes}

Add-Type -AssemblyName System.Drawing
$out=New-Item -ItemType Directory "$root/screens"
foreach($name in 'tabs','coast','editor','manager','workspaces','filtered','no-match'){
    $bytes=[IO.File]::ReadAllBytes("$root/$name.bin")
    $w=[BitConverter]::ToInt32($bytes,0)
    $height=[BitConverter]::ToInt32($bytes,4)
    if($bytes.Length -ne 8+$w*$height*4 -or $w -le 0 -or $height -le 0){throw "Invalid frame $name"}
    $format=if($name -in 'tabs','coast','editor'){'Format32bppPArgb'}else{'Format32bppRgb'}
    $image=[Drawing.Bitmap]::new($w,$height,[Drawing.Imaging.PixelFormat]$format)
    try{
        $pixels=$image.LockBits([Drawing.Rectangle]::new(0,0,$w,$height),'WriteOnly',$image.PixelFormat)
        try{[Runtime.InteropServices.Marshal]::Copy($bytes,8,$pixels.Scan0,($bytes.Length-8))}
        finally{$image.UnlockBits($pixels)}
        $image.Save("$out/$name.png",[Drawing.Imaging.ImageFormat]::Png)
    }finally{$image.Dispose()}
}
Copy-Item "$dir/studio*.png" $out
Write-Host "PASS isolated captures $out"
