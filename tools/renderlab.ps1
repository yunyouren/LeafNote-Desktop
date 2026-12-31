param($root,$id)
. "$PSScriptRoot/common.ps1"
$timer=[Diagnostics.Stopwatch]::new()
$w=[int](384*$zoom)
$height=[int](284*$zoom)
$body=@"
## 今天要做的事
- [ ] 阅读文献，整理 **实验数据**
- [x] 对照图表 / Aa 123
> 记录细节，保持好奇。
比较 ==高亮== 和 *斜体* 的边缘。
中文长句在窄窗口中如何自然换行，观察最后的标点。
"@
function Invoke-Frame([int]$cmd){
    $value=[LeafWin]::SendMessage($h,32768,$cmd,0).ToInt32()
    if($value -ne $expected){throw "Frame failure $value"}
}
foreach($count in 1,5,20,2){
    foreach($engine in 'gdi','dw','dw2'){
        $env:LEAF_ENGINE=$engine
        $expected=@{gdi=0;dw=1;dw2=2}[$engine]
        $notes=@(foreach($j in 1..$count){
            @{x=40;y=80;width=$w;height=$height;text=$body;top=$true;fold=$false;color=0;alpha=255;font=16;title='轻笺 · 文字实验';markdown=$true;style=@{kind=0;bg=16775918;ink=2764086;size=16;opacity=100;face='Microsoft YaHei UI'}}
        })
        $variants=if($count -eq 2){'same','mixed','large'}else{'paper','glass'}
        foreach($variant in $variants){
            if($variant -eq 'mixed'){$notes[1].width=[int](480*$zoom);$notes[1].height=[int](360*$zoom)}
            if($variant -eq 'large'){
                foreach($note in $notes){$note.width=[int](480*$zoom);$note.height=[int](360*$zoom)}
            }
            if($variant -eq 'glass'){
                if($count -ne 1){continue}
                $notes[0].style.kind=2
                $notes[0].style.opacity=68
            }
            ConvertTo-Json -InputObject $notes -Depth 6|Set-Content $file -Encoding utf8NoBOM
            $timer.Restart()
            $p=Start-Process $exe -WindowStyle Hidden -PassThru
            try{
                while(![IO.File]::Exists("$root/ready-$($p.Id)")){
                    if($p.HasExited -or $timer.Elapsed.TotalSeconds -gt 20){throw 'QA startup failed'}
                    Start-Sleep -Milliseconds 10
                }
                $win=[LeafWin]::FindWindow($c,'LeafNoteHost')
                $h=[LeafWin]::FindWindow($c,'轻笺')
                $owner=0
                [void][LeafWin]::GetWindowThreadProcessId($h,[ref]$owner)
                if($owner -ne $p.Id -or [LeafWin]::SendMessage($win,32768,501,0).ToInt32() -ne $count){throw 'QA ownership/count'}
                Start-Sleep -Milliseconds 650
                Invoke-Frame 505
                if($count -eq 1){
                    $frame="$dir/qa.bgra"
                    if((Get-Item $frame).Length -ne $w*$height*4){throw 'Unexpected dimensions'}
                    Copy-Item $frame "$root/$variant-$engine.bgra"
                }
                $targets=@($h)
                if($count -eq 2){
                    $targets=@(foreach($index in 0,1){
                        $h=[LeafWin]::SendMessage($win,32768,(600+$index),0)
                        [void][LeafWin]::GetWindowThreadProcessId($h,[ref]$owner)
                        if(!$h -or $owner -ne $p.Id){throw 'Pair ownership failed'}
                        Invoke-Frame 505
                        if((Get-Item "$dir/qa.bgra").Length -ne $notes[$index].width*$notes[$index].height*4){throw 'Pair dimensions'}
                        $h
                    })
                    if($targets[0] -eq $targets[1]){throw 'Duplicate target'}
                }
                1..10 |ForEach-Object {$h=$targets[$_%$targets.Count];Invoke-Frame 504}
                $before=[LeafWin]::GetGuiResources($p.Handle,0)
                $times=foreach($k in 1..60){
                    $index=$k%$targets.Count
                    $h=$targets[$index]
                    $timer.Restart()
                    $value=[LeafWin]::SendMessage($h,32768,504,0).ToInt32()
                    $elapsed=$timer.Elapsed.TotalMilliseconds
                    if($value -ne $expected){throw 'Draw failed'}
                    [pscustomobject]@{ms=$elapsed;width=$notes[$index].width;height=$notes[$index].height}
                }
                $p.Refresh()
                $after=[LeafWin]::GetGuiResources($p.Handle,0)
                $times|ForEach-Object {
                    [pscustomobject]@{engine=$engine;variant=$variant;notes=$count;ms=$_.ms;private=$p.PrivateMemorySize64;ws=$p.WorkingSet64;gdiStart=$before;gdiEnd=$after;dpi=96*$zoom;width=$_.width;height=$_.height}
                }|Export-Csv "$root/windows.csv" -NoTypeInformation -Append
                Write-Host "$engine $variant $count"
                [void][LeafWin]::SendMessage($win,32768,7,0)
                if(!$p.WaitForExit(5000) -or $p.ExitCode){throw 'Exit failed'}
            }finally{if(!$p.HasExited){$p.Kill()}}
        }
    }
}
