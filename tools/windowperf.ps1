param($root,$id,[int]$Seconds)
. "$PSScriptRoot/common.ps1"
# A completed resize includes the synchronous Win32 call and a message barrier.
# It measures application response, not the display refresh rate.
$watch=[Diagnostics.Stopwatch]::new()
$run=[Diagnostics.Stopwatch]::new()
$records=[Collections.Generic.List[object]]::new()
function Add-Sample($phase,$value){
    $p.Refresh()
    if($p.HasExited){throw 'Unexpected exit'}
    $records.Add([pscustomobject]@{
        scenario=$scenario;round=$round;phase=$phase;elapsedMs=$run.ElapsedMilliseconds
        valueMs=$value;cpuMs=$p.TotalProcessorTime.TotalMilliseconds
        private=$p.PrivateMemorySize64;ws=$p.WorkingSet64;handles=$p.HandleCount
        gdi=[LeafWin]::GetGuiResources($p.Handle,0);user=[LeafWin]::GetGuiResources($p.Handle,1)
    })
}
function Set-SampleSize([int]$i){
    $delta=[Math]::Abs(($i%40)-20)
    $w=[int]((360+6*$delta)*$zoom)
    $height=[int]((260+4*$delta)*$zoom)
    $watch.Restart()
    if(![LeafWin]::SetWindowPos($h,[IntPtr]::Zero,0,0,$w,$height,22)){throw 'Resize failed'}
    [void][LeafWin]::SendMessage($h,0,0,0)
    $watch.Stop()
}
@{dpi=96*$zoom;seconds=$Seconds;version=(Select-String '^version' "$root/Cargo.toml").Line
  date=(Get-Date -Format s);threads=[Environment]::ProcessorCount;rust=(rustc -V)
}|ConvertTo-Json|Set-Content "$root/window-machine.json"
foreach($scenario in 'plain1','plain5','plain20','glass1','photo1','md1','cycle20'){
    $n=[int]($scenario -replace '\D','')
    $cycles=$scenario -eq 'cycle20'
    $style=@{kind=0}
    if($scenario -eq 'glass1'){$style.kind=2;$style.opacity=82}
    if($scenario -eq 'photo1'){$style.kind=4;$style.image="$root\assets\sea.jpg"}
    $notes=@(foreach($i in 1..$n){
        @{x=40;y=80;width=[int](360*$zoom);height=[int](260*$zoom);text="# 轻笺测试
- [ ] 阅读记录
- [x] 记录 **重点**";top=$true;fold=$false;color=0;alpha=255;font=16;todo=$false;markdown=($scenario -eq 'md1');title="测试 $i";style=$style}
    })
    $rounds=if($cycles){1}else{7}
    for($round=1;$round -le $rounds;$round++){
        ConvertTo-Json -InputObject $notes -Depth 6|Set-Content $file -Encoding utf8NoBOM
        $run.Restart()
        $p=Start-Process $exe -WindowStyle Hidden -PassThru
        try{
            while(![IO.File]::Exists("$root/ready-$($p.Id)")){
                if($p.HasExited -or $run.ElapsedMilliseconds -gt 15000){throw 'Startup timeout'}
                [Threading.Thread]::Sleep(2)
            }
            $win=[LeafWin]::FindWindow($c,'LeafNoteHost')
            $h=[LeafWin]::FindWindow($c,'轻笺')
            foreach($window in $win,$h){
                $owner=0
                [void][LeafWin]::GetWindowThreadProcessId($window,[ref]$owner)
                if($owner -ne $p.Id){throw 'Wrong process'}
            }
            if([LeafWin]::SendMessage($win,32768,501,0).ToInt32() -ne $n){throw 'Wrong count'}
            Remove-Item -LiteralPath "$root/ready-$($p.Id)"
            Add-Sample ready $run.Elapsed.TotalMilliseconds
            if($cycles){
                $clock=[Diagnostics.Stopwatch]::StartNew()
                $i=0
                do{
                    for($j=0;$j -lt 10;$j++){Set-SampleSize $i;$i++}
                    [void][LeafWin]::SendMessage($h,32768,3,0)
                    [void][LeafWin]::SendMessage($h,32768,3,0)
                    if($i%100 -eq 0){
                        [void][LeafWin]::SendMessage($h,514,0,100+65536*120)
                        if(![LeafWin]::IsWindowVisible([LeafWin]::GetWindow($h,5))){throw 'Edit failed'}
                        [void][LeafWin]::SendMessage($h,6,0,0)
                    }
                    if($i%100 -eq 10){Add-Sample cycling 0}
                    Start-Sleep -Milliseconds 110
                }while($clock.Elapsed.TotalSeconds -lt $Seconds)
                Write-Host "Stress: $i resizes, $($i/10) fold cycles"
                Start-Sleep -Seconds 2
                Add-Sample settled 0
                $i|Set-Content "$root/resize-count.txt"
            }elseif($scenario -notin 'plain5','plain20'){
                [void][LeafWin]::SendMessage($h,561,0,0)
                for($j=0;$j -lt 10;$j++){Set-SampleSize $j}
                for($j=10;$j -lt 90;$j++){
                    Set-SampleSize $j
                    Add-Sample resize $watch.Elapsed.TotalMilliseconds
                }
                [void][LeafWin]::SendMessage($h,562,0,0)
            }
            [void][LeafWin]::SendMessage($win,32768,7,0)
            if(!$p.WaitForExit(5000) -or $p.ExitCode){throw 'Exit failed'}
            $saved=@(Get-Content $file -Raw|ConvertFrom-Json)
            if($saved.Count -ne $n -or @($saved|Where-Object {$_.fold -or $_.text.Replace("`r",'') -ne $notes[0].text.Replace("`r",'')}).Count){throw 'Round trip failed'}
        }finally{if(!$p.HasExited){$p.Kill()};$p.Dispose()}
    }
    $records|Export-Csv "$root/windows.csv"
    Write-Host "PASS $scenario"
}
