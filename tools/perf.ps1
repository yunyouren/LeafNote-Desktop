param($root,$id,[int]$Seconds)
. "$PSScriptRoot/common.ps1"
$clock=[Diagnostics.Stopwatch]::new()
function Measure-Note($process,$phase){
    $process.Refresh()
    if($process.HasExited){throw "Unexpected exit in $phase"}
    [pscustomobject]@{
        case=$case;phase=$phase;ms=$clock.ElapsedMilliseconds
        cpuMs=$process.TotalProcessorTime.TotalMilliseconds
        private=$process.PrivateMemorySize64;ws=$process.WorkingSet64
        gdi=[LeafWin]::GetGuiResources($process.Handle,0)
        user=[LeafWin]::GetGuiResources($process.Handle,1)
        handles=$process.HandleCount
    }|Export-Csv "$root/samples.csv" -Append
}
function Test-Studio {
    [void][LeafWin]::SendMessage($h,32768,150,0)
    $studio=$null
    for($i=0;$i -lt 100;$i++){
        Start-Sleep -Milliseconds 100
        $studio=Get-Process -Name 外观设置 -ErrorAction SilentlyContinue |Where-Object {$_.Path -eq "$root\外观设置.exe"}
        if($studio -and $studio.MainWindowHandle){break}
    }
    if(!$studio -or !$studio.MainWindowHandle){throw 'Studio unavailable'}
    try{
        Start-Sleep -Seconds 2
        Measure-Note $studio studio
        Measure-Note $p during
        if(!$studio.CloseMainWindow() -or !$studio.WaitForExit(5000) -or $studio.ExitCode){throw 'Studio exit'}
    }finally{if(!$studio.HasExited){$studio.Kill()}}
    Start-Sleep -Seconds 1
    Measure-Note $p after
}
@{os=[Environment]::OSVersion.VersionString;cpu=$env:PROCESSOR_IDENTIFIER;threads=[Environment]::ProcessorCount
  dpi=96*$zoom;rust=(rustc -V);shell="$($PSVersionTable.PSVersion)";date=(Get-Date -Format s)
  seconds=$Seconds;version=(Select-String '^version' "$root/Cargo.toml").Line
}|ConvertTo-Json|Set-Content "$root/machine.json"
foreach($case in 'plain1','plain5','plain20','glass5','photo5','md5'){
    $n=[int]($case -replace '\D','')
    $style=@{kind=0}
    if($case -eq 'glass5'){$style.kind=2}
    if($case -eq 'photo5'){$style.kind=4;$style.image="$root\assets\sea.jpg"}
    $notes=@(foreach($i in 1..$n){
        @{x=40;y=80;width=[int](360*$zoom);height=[int](260*$zoom);text="# 轻笺测试
- [ ] 阅读记录
- [x] 记录 **重点**";top=$true;fold=$false;color=0;alpha=255;font=16;todo=$false;markdown=($case -eq 'md5');title="测试 $i";style=$style}
    })
    ConvertTo-Json -InputObject $notes -Depth 6|Set-Content $file -Encoding utf8NoBOM
    $clock.Restart()
    $p=Start-Process $exe -WindowStyle Hidden -PassThru
    try{
        do{
            $win=[LeafWin]::FindWindow($c,'LeafNoteHost')
            if($p.HasExited -or $clock.ElapsedMilliseconds -gt 15000){throw 'Host unavailable'}
            [Threading.Thread]::Sleep(2)
        }until($win -and [IO.File]::Exists("$root/ready-$($p.Id)"))
        $owner=0
        [void][LeafWin]::GetWindowThreadProcessId($win,[ref]$owner)
        if($owner -ne $p.Id -or [LeafWin]::SendMessage($win,32768,501,0).ToInt32() -ne $n){throw 'Wrong instance/count'}
        Remove-Item -LiteralPath "$root/ready-$($p.Id)"
        Measure-Note $p ready
        $h=[LeafWin]::FindWindow($c,'轻笺')
        if(!$h){throw 'Missing note'}
        Start-Sleep -Seconds 3
        Write-Host "Sampling $case"
        Measure-Note $p idle
        $duration=if($case.StartsWith('plain')){$Seconds}else{[Math]::Min($Seconds,10)}
        for($j=1;$j -le $duration;$j++){
            Start-Sleep -Seconds 1
            Measure-Note $p idle
        }
        if($case -eq 'plain5'){
            1..3|ForEach-Object {Test-Studio}
            for($j=0;$j -lt 100;$j++){
                [void][LeafWin]::SendMessage($h,32768,(170+$j%5),0)
                if($j%10 -eq 9){Measure-Note $p palette}
            }
            Start-Sleep -Seconds 2
            Measure-Note $p settled
        }
        [void][LeafWin]::SendMessage($win,32768,7,0)
        if(!$p.WaitForExit(5000) -or $p.ExitCode){throw 'Exit failed'}
    }finally{if(!$p.HasExited){$p.Kill()}}
}
