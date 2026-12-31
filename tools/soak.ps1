param($root,$id,[int]$Seconds,[int]$IntervalSeconds,[string]$SoakStyle,[ValidateRange(1,50)][int]$NoteCount=20,[string]$Engine="gdi")
. "$PSScriptRoot/common.ps1"

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class LeafSoak {
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll", SetLastError=true)]
    public static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint msg, UIntPtr w,
        IntPtr l, uint flags, uint timeout, out IntPtr result);
}
"@
function Send-Checked([IntPtr]$Window,[int]$Message,[int]$W=0,[int]$L=0) {
    $result=[IntPtr]::Zero
    if([LeafSoak]::SendMessageTimeoutW($Window,$Message,[UIntPtr]::new([uint32]$W),
            [IntPtr]::new($L),0x22,10000,[ref]$result) -eq [IntPtr]::Zero) {
        throw "Message timed out or window closed ($Message/$W)"
    }
    $result
}
function Sample([string]$Phase,[double]$PaintMs=0,[long]$ElapsedMs=$clock.ElapsedMilliseconds) {
    $p.Refresh()
    if($p.HasExited){throw "Unexpected exit in $Phase"}
    [pscustomobject]@{
        phase=$Phase; elapsedMs=$ElapsedMs; checks=$checks
        repaintMs=$PaintMs; cpuMs=$p.TotalProcessorTime.TotalMilliseconds
        private=$p.PrivateMemorySize64; ws=$p.WorkingSet64; handles=$p.HandleCount
        gdi=[LeafWin]::GetGuiResources($p.Handle,0); user=[LeafWin]::GetGuiResources($p.Handle,1)
    }|Export-Csv "$root/soak.csv" -Append
}

$n=$NoteCount
$content="# 轻笺测试`n- [ ] 阅读记录`n- [x] 记录 **重点**"
$image=Join-Path $root 'assets/sea.jpg'
$notes=@(for($i=0;$i -lt $n;$i++){
    $style=@{kind=0}
    if($SoakStyle -eq 'photo' -or ($SoakStyle -eq 'mixed' -and $i%2 -eq 0)){
        $style=@{kind=4;image=$image}
    }
    @{x=40;y=80;width=[int]((720+12*$i)*$zoom);height=[int]((510+8*$i)*$zoom);
      text=$content;title="测试 $i";top=$true;fold=$false;color=0;alpha=255;
      font=16;todo=$false;markdown=$true;style=$style}
})
ConvertTo-Json -InputObject $notes -Depth 6|Set-Content $file -Encoding utf8NoBOM
$machine=@{os=[Environment]::OSVersion.VersionString;cpu=$env:PROCESSOR_IDENTIFIER;threads=[Environment]::ProcessorCount
  dpi=96*$zoom;rust=(rustc -V);date=(Get-Date -Format s);seconds=$Seconds;windows=$n
  intervalSeconds=$IntervalSeconds;style=$SoakStyle;engine=$Engine;visibility='off-screen, non-activating';build='release, locked'
  version=(Select-String '^version' "$root/Cargo.toml").Line
}

$clock=[Diagnostics.Stopwatch]::StartNew()
$checks=0
$p=Start-Process $exe -WindowStyle Hidden -PassThru
try {
    while(![IO.File]::Exists("$root/ready-$($p.Id)")){
        if($p.HasExited -or $clock.ElapsedMilliseconds -gt 30000){throw 'Startup timeout'}
        Start-Sleep -Milliseconds 25
    }
    $hostWindow=[LeafWin]::FindWindow($c,'LeafNoteHost')
    $owner=0
    [void][LeafWin]::GetWindowThreadProcessId($hostWindow,[ref]$owner)
    if($owner -ne $p.Id -or (Send-Checked $hostWindow 32768 501).ToInt32() -ne $n){
        throw 'Wrong QA instance or note count'
    }
    $windows=@(for($i=0;$i -lt $n;$i++){
        $handle=Send-Checked $hostWindow 32768 (600+$i)
        $owner=0
        [void][LeafWin]::GetWindowThreadProcessId($handle,[ref]$owner)
        if($owner -ne $p.Id){throw "Wrong owner for note $i"}
        $handle
    })
    $machine.windowDpi=@($windows | ForEach-Object {[LeafSoak]::GetDpiForWindow($_)} | Sort-Object -Unique)
    $machine|ConvertTo-Json|Set-Content "$root/soak-machine.json"
    Sample ready
    Start-Sleep -Seconds 3
    $started=$clock.ElapsedMilliseconds
    Sample idle 0 $started
    for($target=$IntervalSeconds; $target -le $Seconds; $target+=$IntervalSeconds){
        $wait=$started+$target*1000-$clock.ElapsedMilliseconds
        if($wait -gt 0){Start-Sleep -Milliseconds $wait}
        $note=$windows[$checks % $n]
        Sample idle
        $paint=[Diagnostics.Stopwatch]::StartNew()
        # One synchronous reading redraw without changing its backdrop key.
        [void](Send-Checked $note 30)
        $checks++
        Sample redraw $paint.Elapsed.TotalMilliseconds
        if($checks % $n -eq 0){Write-Host "Completed $checks redraws"}
    }
    $wait=$started+$Seconds*1000-$clock.ElapsedMilliseconds
    if($wait -gt 0){Start-Sleep -Milliseconds $wait}
    Sample settled
    # Normal close destroys the receiver before SendMessageTimeout reports a result.
    try {[void](Send-Checked $hostWindow 32768 7)}catch {if(!$p.WaitForExit(5000)){throw}}
    if(!$p.WaitForExit(5000) -or $p.ExitCode){throw 'Exit failed'}
    $saved=@(Get-Content $file -Raw|ConvertFrom-Json)
    if($saved.Count -ne $n -or @($saved|Where-Object {$_.fold -or $_.text.Replace("`r",'') -cne $content}).Count){
        throw 'Round trip failed'
    }
    if((@($saved.title | Sort-Object) -join '|') -cne (@($notes.title | Sort-Object) -join '|')){
        throw 'Saved note titles did not match the fixture'
    }
    $checks | Set-Content "$root/soak-completed.txt"
    Write-Host "PASS soak ($checks redraws)"
}finally{if(!$p.HasExited){$p.Kill()};$p.Dispose()}
