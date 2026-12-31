param($root,$id)
. "$PSScriptRoot/common.ps1"
$note=@{x=40;y=80;width=[int](310*$zoom);height=[int](252*$zoom);text='合成正文';top=$false;fold=$false;color=0;alpha=255;font=16;title='设置检查'}
ConvertTo-Json -InputObject @($note)|Set-Content $file -Encoding utf8NoBOM
function Sample-Center($cycle,$bytes,$ms){
    $p.Refresh()
    if($p.HasExited){throw 'host exited'}
    [pscustomobject]@{cycle=$cycle;private=$p.PrivateMemorySize64;handles=$p.HandleCount;gdi=[LeafWin]::GetGuiResources($p.Handle,0);user=[LeafWin]::GetGuiResources($p.Handle,1);studioPrivate=$bytes;ms=$ms}|Export-Csv "$root/center.csv" -Append
}
$p=Start-Process $exe -WindowStyle Hidden -PassThru
try{
    $clock=[Diagnostics.Stopwatch]::StartNew()
    while(!(Test-Path "$root/ready-$($p.Id)")){
        if($p.HasExited -or $clock.Elapsed.TotalSeconds -gt 15){throw 'startup'}
        Start-Sleep -Milliseconds 20
    }
    $h=[LeafWin]::FindWindow($c,'轻笺')
    $hostWindow=[LeafWin]::FindWindow($c,'LeafNoteHost')
    foreach($window in $h,$hostWindow){
        $owner=0
        [void][LeafWin]::GetWindowThreadProcessId($window,[ref]$owner)
        if($owner -ne $p.Id){throw 'Wrong QA owner'}
    }
    Sample-Center 0 0 0
    foreach($cycle in 1..100){
        $clock.Restart()
        [void][LeafWin]::SendMessage($h,32768,150,0)
        do{
            Start-Sleep -Milliseconds 20
            if(Test-Path "$dir/center-error"){throw (Get-Content "$dir/center-error" -Raw)}
            if($p.HasExited -or $clock.Elapsed.TotalSeconds -gt 15){throw "Timeout $cycle"}
            $marker=Get-ChildItem $dir -Filter 'child-*'|Where-Object Length -gt 0|Select-Object -First 1
        }until($marker)
        while([LeafWin]::SendMessage($h,32768,523,0).ToInt32() -ne 0){
            if($clock.Elapsed.TotalSeconds -gt 20){throw "Child did not exit $cycle"}
            Start-Sleep -Milliseconds 20
        }
        $bytes=[long](Get-Content $marker.FullName -Raw)
        Rename-Item -LiteralPath $marker.FullName -NewName "completed-$cycle"
        Sample-Center $cycle $bytes $clock.ElapsedMilliseconds
    }
    [void][LeafWin]::SendMessage($hostWindow,32768,7,0)
    if(!$p.WaitForExit(5000) -or $p.ExitCode){throw 'Exit failed'}
    'PASS 100 isolated settings launches and exits'
}finally{if(!$p.HasExited){$p.Kill()}}
