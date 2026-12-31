param($root,$id)
. "$PSScriptRoot/common.ps1"
$rows=[Collections.Generic.List[object]]::new()
$timer=[Diagnostics.Stopwatch]::new()
foreach($case in 'one','five','twenty','long'){
    $n=@{one=1;five=5;twenty=20;long=20}[$case]
    $text='记录今天的任务，整理明天的计划。' * $(if($case -eq 'long'){500}else{3})
    $notes=@(foreach($i in 1..$n){
        @{x=80;y=80;width=[int](360*$zoom);height=[int](260*$zoom);text=$text;top=$true;fold=$false;color=0;alpha=255;font=16;title="轻笺测试 $i"}
    })
    ConvertTo-Json -InputObject $notes -Depth 5|Set-Content $file -Encoding utf8NoBOM
    $p=Start-Process $exe -WindowStyle Hidden -PassThru
    try{
        $timer.Restart()
        while(![IO.File]::Exists("$root/ready-$($p.Id)")){
            if($p.HasExited -or $timer.Elapsed.TotalSeconds -gt 15){throw 'Startup failed'}
            Start-Sleep -Milliseconds 20
        }
        $win=[LeafWin]::FindWindow($c,'LeafNoteHost')
        $h=[LeafWin]::FindWindow($c,'轻笺')
        $e=[LeafWin]::GetWindow($h,5)
        $owner=0
        [void][LeafWin]::GetWindowThreadProcessId($win,[ref]$owner)
        if($owner -ne $p.Id -or [LeafWin]::SendMessage($win,32768,501,0).ToInt32() -ne $n){throw 'Wrong host/count'}
        [void][LeafWin]::SendMessage($h,514,0,100+65536*120)
        if(![LeafWin]::IsWindowVisible($e)){throw 'Editor unavailable'}
        [void][LeafWin]::SendMessage($e,177,-1,-1)
        $cpu=$p.TotalProcessorTime
        for($j=0;$j -le 30;$j++){
            $slowest=0.0
            for($i=0;$i -lt 10;$i++){
                $timer.Restart()
                [void][LeafWin]::SendMessage($e,194,1,'笺')
                $slowest=[math]::Max($slowest,$timer.Elapsed.TotalMilliseconds)
            }
            $timer.Restart()
            [void][LeafWin]::SendMessage($win,275,1,0)
            $ms=$timer.Elapsed.TotalMilliseconds
            while([LeafWin]::SendMessage($win,32768,502,0).ToInt32()){
                if($timer.Elapsed.TotalSeconds -gt 5){throw 'Save never completed'}
                [Threading.Thread]::Sleep(1)
            }
            $completed=$timer.Elapsed.TotalMilliseconds
            $commit=[LeafWin]::SendMessage($win,32768,503,0).ToInt64()/1000.0
            if($commit -le 0){throw 'Missing write timing'}
            $p.Refresh()
            if($j){
                $rows.Add([pscustomobject]@{case=$case;batch=$j;dispatchMs=$ms;commitMs=$commit;confirmedMs=$completed;slowestInputMs=$slowest;private=$p.PrivateMemorySize64;ws=$p.WorkingSet64;cpuMs=($p.TotalProcessorTime-$cpu).TotalMilliseconds;gdi=[LeafWin]::GetGuiResources($p.Handle,0);bytes=(Get-Item $file).Length;dpi=96*$zoom})
            }
        }
        [void][LeafWin]::SendMessage($e,194,1,'验收')
        Start-Sleep -Milliseconds 950
        $saved=Get-Content $file -Raw|ConvertFrom-Json
        if($saved.Count -ne $n -or !(($saved.text -join '').Contains(('笺'*310)+'验收'))){throw 'Autosave mismatch'}
        [void][LeafWin]::SendMessage($win,32768,7,0)
        if(!$p.WaitForExit(5000) -or $p.ExitCode){throw 'Exit failed'}
        Write-Host "PASS $case"
    }finally{if(!$p.HasExited){$p.Kill()}}
}
$rows|Export-Csv "$root/saving.csv"
