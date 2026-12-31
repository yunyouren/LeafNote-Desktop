param($root,$id)
. "$PSScriptRoot/common.ps1"
$note=@{x=50;y=80;width=[int](420*$zoom);height=[int](360*$zoom);text="# 阅读计划`n- [ ] 整理笔记`n**重点**  复习第一章";top=$false;fold=$false;color=0;alpha=255;font=16;title='阅读计划';markdown=$true;style=@{kind=0;bg=0xfff9ef;ink=0x262334;size=16;face='Microsoft YaHei UI';heading_color=@(0x49309a,0x49309a,0x49309a,0x49309a,0x49309a,0x49309a)}}
ConvertTo-Json -InputObject @($note) -Depth 6|Set-Content $file -Encoding utf8NoBOM
$p=Start-Process $exe -WindowStyle Hidden -PassThru
try {
    $wait=[Diagnostics.Stopwatch]::StartNew()
    while(![IO.File]::Exists("$root/ready-$($p.Id)")){
        if($p.HasExited -or $wait.Elapsed.TotalSeconds -gt 10){throw 'QA startup failed'}
        Start-Sleep -Milliseconds 15
    }
    $h=[LeafWin]::FindWindow($c,'轻笺')
    $owner=0
    [void][LeafWin]::GetWindowThreadProcessId($h,[ref]$owner)
    if($owner -ne $p.Id){throw 'Wrong QA instance'}
    $result=[LeafWin]::SendMessage($h,32768,515,0).ToInt32()
    if($result -ne 1){throw "Markdown preview validation $result"}
    if((Get-FileHash "$dir/preview-before.bin").Hash -eq (Get-FileHash "$dir/preview-live.bin").Hash){throw 'Live frame did not update'}
    Write-Host 'PASS Markdown preview layout, edit, selection, independent wheel, small window, toggle, edit reentry, and section exclusion'
} finally {
    if(!$p.HasExited){Stop-Process -Id $p.Id}
}
