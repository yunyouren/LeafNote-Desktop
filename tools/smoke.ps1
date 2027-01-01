param($root,$id,$seconds,$engine)
$env:LEAF_ENGINE=$engine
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
function Set-Panel([string]$t){
 if(![LeafWin]::IsWindowVisible($e)){throw "no editor $t"}
 [void][LeafWin]::SendMessage($e,12,0,$t)
 Start-Sleep -Milliseconds 50
 [void][LeafWin]::SendMessage($h,6,0,0)
}
function Read-TestData {
 Start-Sleep -Milliseconds 900
 if($p.HasExited){throw 'crashed'}
 (Get-Content $file -Encoding utf8 -Raw|ConvertFrom-Json)[0]
}
function Assert-Check($ok,$description){
 if(!$ok){throw "$description failed"}
 "PASS $description"
}
$note=@{x=40;y=80;width=[int](520*$zoom);height=[int](360*$zoom);text='原来的笔记';top=$true;fold=$false;color=0;alpha=255;font=16;todo=$false;markdown=$true;title='测试便签'}
$legacy=New-Item -ItemType Directory "$root/LeafNote"
$source="$legacy/notes.json"
ConvertTo-Json -InputObject @($note) -Depth 6|Set-Content $source -Encoding utf8NoBOM
$sourceHash=(Get-FileHash $source).Hash
Start-TestNotes
try{
 $d=Read-TestData
 Assert-Check ($d.text -eq '原来的笔记' -and $d.markdown -and (Get-FileHash $source).Hash -eq $sourceHash -and (Test-Path "$dir/notes.bak")) 'legacy migration keeps source'
 Select-Form 150
 $deadline=[DateTime]::UtcNow.AddSeconds(20)
 while(!(Test-Path "$dir/center-ok")){
    if(Test-Path "$dir/center-error"){throw (Get-Content "$dir/center-error" -Raw)}
    if([DateTime]::UtcNow -gt $deadline){throw 'Settings center timeout'}
    Start-Sleep -Milliseconds 50
 }
 Assert-Check ((Read-TestData).text -eq '原来的笔记') 'settings center five DPI scales, atomic defaults, mix, lock, undo and cancel'
 Assert-Check (@(Get-Content "$dir/center-export.leafnotes" -Raw|ConvertFrom-Json)[0].text -eq '原来的笔记') 'settings center isolated native backup export'
 Select-Form 401
 Invoke-Point 90 90
 Set-Panel "第一项`r`n第二项"
 Invoke-Point 54 128
 $caret=[LeafWin]::SendMessage($e,176,0,0).ToInt32() -band 65535
 Assert-Check ([LeafWin]::IsWindowVisible($e) -and $caret -ge 4 -and $caret -le 6) 'quadrant second task caret'
 [void][LeafWin]::SendMessage($h,6,0,0)
 Invoke-Point 28 101
 Invoke-Point 320 51
 Set-Panel '长期目标'
 Invoke-Point 260 113 513
 Invoke-Point 290 113 512
 Invoke-Point 290 113
 $d=Read-TestData

 Assert-Check ($d.pages[0].texts[0].StartsWith('☑ 第一项') -and $d.text -eq '原来的笔记') 'checkbox and original'
 Assert-Check ($d.pages[0].form.root.second.first.title -eq '长期目标' -and $d.pages[0].form.root.ratio -gt 50) 'title and divider'
 Select-Form 402
 Invoke-Point 240 105
 Set-Panel "- [ ] 阅读`r`n**记录**"
 Invoke-Point 188 129
 $caret=[LeafWin]::SendMessage($e,176,0,0).ToInt32() -band 65535
 Assert-Check ([LeafWin]::IsWindowVisible($e) -and $caret -ge 11 -and $caret -le 13) 'Cornell bold caret'
 [void][LeafWin]::SendMessage($h,6,0,0)
 Invoke-Point 184 100
 $d=Read-TestData
 Assert-Check ($d.pages[1].texts[1].StartsWith('- [x]')) 'markdown'
 Select-Form 403
 Invoke-Point 65 103 513
 Invoke-Point 65 103
 Set-Panel "检查`r`n绘图"
 Invoke-Point 65 102 513
 Invoke-Point 240 90 512
 Invoke-Point 240 90
 $d=Read-TestData
 Assert-Check ($d.pages[2].texts[0] -eq '绘图' -and $d.pages[2].texts[1] -eq '检查') 'board drag'
 Select-Form 404
 Invoke-Point 125 117
 Set-Panel '复习'
 Invoke-Point 85 105
 $d=Read-TestData
 Assert-Check ($d.pages[3].texts[1] -eq '☑ 复习') 'week check'
 Select-Form 401
 Select-Form 412
 Select-Form 411
 Set-Panel '追加内容'
 Select-Form 414
 $d=Read-TestData
 Assert-Check ($d.pages[0].texts.Count -eq 4 -and ($d.pages[0].texts -join '') -match '追加内容') 'split merge'
 Select-Form 403
 [void][LeafWin]::SetWindowPos($h,[IntPtr]::Zero,0,0,[int](300*$zoom),[int](220*$zoom),6)
 Invoke-Point 280 51
 Invoke-Point 95 111
 if(![LeafWin]::IsWindowVisible($e)){throw 'no tab editor'}
 [void][LeafWin]::SendMessage($e,12,0,'保存中')
 $d=Read-TestData
 Assert-Check ($d.pages[2].texts[2] -eq '保存中' -and $d.text -eq '原来的笔记') 'live edit save in tabs'
}finally{Stop-TestNotes}
Start-TestNotes
try{
 Select-Form 400
 $d=Read-TestData
 Assert-Check ($d.active -eq 0 -and $d.pages[2].texts[2] -eq '保存中' -and $d.text -eq '原来的笔记' -and $d.markdown) 'restart'
}finally{Stop-TestNotes}
$bak="$dir/notes.bak"
$pending="$dir/notes.pending"
Start-TestNotes
try {
 [void][LeafWin]::SetWindowPos($h,[IntPtr]::Zero,-20000,-20000,0,0,21)
 Start-Sleep -Milliseconds 900
 $before=(Get-FileHash $file).Hash
 $lock=[IO.File]::Open($file,'Open','Read','Read')
 try {
    Select-Form 402
    $wait=[Diagnostics.Stopwatch]::StartNew()
    while(!(Test-Path "$dir/warning.txt") -and $wait.Elapsed.TotalSeconds -lt 10){Start-Sleep -Milliseconds 50}
    Assert-Check ((Get-Content "$dir/warning.txt" -Raw).StartsWith("保存失败")) 'silent warning recorded'
    Assert-Check ((Test-Path $pending) -and (Get-FileHash $file).Hash -eq $before) 'locked primary retained with pending snapshot'
    [void][LeafWin]::SendMessage($win,32768,7,0)
    Assert-Check (!$p.WaitForExit(250)) 'failed save blocks exit'
    $retryStart=[Diagnostics.Stopwatch]::StartNew()
    $cpuStart=$p.TotalProcessorTime
    $samples=foreach($i in 0..11){
        if($i){Start-Sleep -Seconds 1}
        $p.Refresh()
        [pscustomobject]@{ms=$retryStart.ElapsedMilliseconds;cpuMs=($p.TotalProcessorTime-$cpuStart).TotalMilliseconds;private=$p.PrivateMemorySize64;ws=$p.WorkingSet64;gdi=[LeafWin]::GetGuiResources($p.Handle,0);pendingTicks=(Get-Item $pending).LastWriteTimeUtc.Ticks}
    }
    $samples|Export-Csv "$root/retry.csv" -NoTypeInformation
    Assert-Check (($samples.pendingTicks|Sort-Object -Unique).Count -ge 3) 'two retries while locked'
 } finally {$lock.Dispose()}
 $deadline=[DateTime]::UtcNow.AddSeconds(10)
 while((Test-Path $pending) -and [DateTime]::UtcNow -lt $deadline){Start-Sleep -Milliseconds 100}
 $d=Read-TestData
 Assert-Check ($d.active -eq 2 -and !(Test-Path $pending) -and (Get-FileHash $bak).Hash -eq $before) 'automatic retry and exact backup'
}finally{Stop-TestNotes}

$backupHash=(Get-FileHash $bak).Hash
$expected=(Get-Content $bak -Raw|ConvertFrom-Json)[0]
[IO.File]::WriteAllText($file,'[{"broken":')
$broken=(Get-FileHash $file).Hash
$p=Start-Process $exe -WindowStyle Hidden -PassThru
try {

 Assert-Check ($p.WaitForExit(3000) -and (Test-Path "$dir/asked-$($p.Id)") -and (Get-FileHash $file).Hash -eq $broken -and (Get-FileHash $bak).Hash -eq $backupHash) 'decline recovery preserves both files'
}finally{if(!$p.HasExited){$p.Kill()}}
Start-TestNotes 6
try{
 $d=Read-TestData
 Assert-Check ((Get-FileHash "$dir/notes.saved-1").Hash -eq $broken -and $d.pages[2].texts[2] -eq '保存中' -and $d.pages[1].texts[1].StartsWith('- [x]') -and $d.style.bg -eq $expected.style.bg -and $d.markdown) 'restore sections, checks, theme and retain damaged original'
}finally{Stop-TestNotes}
Start-TestNotes
try{
 $d=Read-TestData
 Assert-Check ($d.pages[2].texts[2] -eq '保存中' -and $d.text -eq '原来的笔记') 'restart after recovery'
}finally{Stop-TestNotes}

# Simulate interruption after flushing the pending file, before replacing the primary.
$before=(Get-FileHash $file).Hash
$latest=(Get-Content $file -Raw|ConvertFrom-Json)[0]
$latest.text='中断前的正文'
$latest.style.kind=4
$latest.style.image="$root\assets\sea.jpg"
ConvertTo-Json -InputObject @($latest) -Depth 32|Set-Content $pending -Encoding utf8NoBOM
Start-TestNotes 6
try{
 $d=Read-TestData
 Assert-Check ($d.text -eq $latest.text -and $d.style.image -eq $latest.style.image -and $d.pages[2].texts[2] -eq '保存中' -and (Get-FileHash "$dir/notes.saved-2").Hash -eq $before) 'pending recovery retains image path, sections and previous primary'
}finally{Stop-TestNotes}
Start-TestNotes
try{
 $d=Read-TestData
 Assert-Check ($d.text -eq $latest.text -and $d.style.image -eq $latest.style.image -and $d.style.kind -eq 4 -and !(Test-Path $pending)) 'recovered photo theme survives restart'
}finally{Stop-TestNotes}


# Deliberately stall the first write. Exercise the real message loop and storage.
$env:LEAF_SLOW_SAVE='1'
Start-TestNotes
try{
    Select-Form 400
    Invoke-Point 100 100
    if(![LeafWin]::IsWindowVisible($e)){throw 'Missing editor'}
    [void][LeafWin]::SendMessage($e,12,0,'第一份')
    [void][LeafWin]::SendMessage($win,275,1,0)
    foreach($i in 1..30){
        [void][LeafWin]::SendMessage($e,12,0,"连续编辑$i")
        [void][LeafWin]::SendMessage($win,275,1,0)
    }
    Assert-Check ([LeafWin]::SendMessage($win,32768,502,0).ToInt32() -eq 1) 'newer edit still pending'
    $wait=[Diagnostics.Stopwatch]::StartNew()
    while([LeafWin]::SendMessage($win,32768,502,0).ToInt32()){
        if($wait.Elapsed.TotalSeconds -gt 8){throw 'Queue timeout'}
        Start-Sleep -Milliseconds 20
    }
    $d=(Get-Content $file -Raw|ConvertFrom-Json)[0]
    $prev=(Get-Content $bak -Raw|ConvertFrom-Json)[0]
    Assert-Check ($d.text -eq '连续编辑30' -and $prev.text -eq '第一份') 'coalesced writes preserve newest and exact prior version'
    [void][LeafWin]::SendMessage($e,12,0,'正在写入')
    [void][LeafWin]::SendMessage($win,275,1,0)
    [void][LeafWin]::SendMessage($e,12,0,'退出前的最新正文')
}finally{Stop-TestNotes}
$env:LEAF_SLOW_SAVE=''
$exitCopy=(Get-Content $file -Raw|ConvertFrom-Json)[0]
$prev=(Get-Content $bak -Raw|ConvertFrom-Json)[0]
Assert-Check ($exitCopy.text -eq '退出前的最新正文' -and $prev.text -eq '正在写入' -and !(Test-Path $pending)) 'exit waits for active write then persists newest'
Start-TestNotes
try{
    $d=Read-TestData
    Assert-Check ($d.text -eq '退出前的最新正文' -and $d.pages[2].texts[2] -eq '保存中') 'restart after concurrent edits'
}finally{Stop-TestNotes}


Start-TestNotes
try{
    [void][LeafWin]::SendMessage($win,32768,1,0)
    $fresh=[IntPtr][LeafWin]::SendMessage($win,32768,510,0)
    $body=[LeafWin]::GetWindow($fresh,5)
    Assert-Check ($fresh -ne $h -and [LeafWin]::IsWindowVisible($body)) 'new note opens directly in editor'
    [void][LeafWin]::SendMessage($body,12,0,'新建即写')
}finally{Stop-TestNotes}
Start-TestNotes
try{
    $last=[IntPtr][LeafWin]::SendMessage($win,32768,510,0)
    $saved=(Get-Content $file -Raw|ConvertFrom-Json)[-1]
    Assert-Check ($saved.text -eq '新建即写' -and ![LeafWin]::IsWindowVisible([LeafWin]::GetWindow($last,5))) 'new text persists and restarts in reading mode'
}finally{Stop-TestNotes}

# Destructive operations are restricted to this run's synthetic notes.
Start-TestNotes
try{
    $last=[IntPtr][LeafWin]::SendMessage($win,32768,510,0)
    $export="$dir/notes.leafnotes"
    [void][LeafWin]::SendMessage($win,32768,912,0)
    $copy=@(Get-Content $export -Raw|ConvertFrom-Json)
    Assert-Check ($copy.Count -eq 2 -and $copy[-1].text -eq '新建即写') 'full export includes newest note'
    # A conflicting file blocks creation of the synthetic recovery directory.
    $blocker=Join-Path $dir 'notes.trash'
    [void](New-Item -ItemType File -Path $blocker -ErrorAction Stop)
    [void][LeafWin]::SendMessage($last,32768,25,0)
    Assert-Check ([LeafWin]::SendMessage($win,32768,501,0).ToInt32() -eq 2) 'failed archive keeps original window'
    Rename-Item -LiteralPath $blocker -NewName 'qa-blocker'
    [void][LeafWin]::SendMessage($last,32768,25,0)
    $bin=@(Get-ChildItem "$dir/notes.trash" -Filter '*.json')
    Assert-Check ($bin.Count -eq 1 -and [LeafWin]::SendMessage($win,32768,501,0).ToInt32() -eq 1) 'delete archives before closing'
    [void][LeafWin]::SendMessage($win,32768,912,0)
    Assert-Check (@(Get-Content $export -Raw|ConvertFrom-Json).Count -eq 2) 'export never overwrites'
}finally{Stop-TestNotes}
Start-TestNotes
try{
    [void][LeafWin]::SendMessage($win,32768,910,0)
    $restored=@(Get-Content $file -Raw|ConvertFrom-Json)
    Assert-Check ($restored.Count -eq 2 -and $restored[-1].text -eq '新建即写' -and !(Test-Path $bin[0].FullName)) 'restore after restart consumes trash only after save'
    [void][LeafWin]::SendMessage($win,32768,913,0)
    $items=@(Get-Content $file -Raw|ConvertFrom-Json)
    Assert-Check ($items.Count -eq 3 -and $items[-1].text -eq $copy[0].text -and $items[-1].pages[2].texts[2] -eq '保存中') 'backup restores full sections as a new note'
    [void][LeafWin]::SendMessage($win,32768,911,0)
    $items=@(Get-Content $file -Raw|ConvertFrom-Json)
    Assert-Check ($items.Count -eq 4 -and $items[1].text -eq '新建即写') 'historical restore keeps existing notes'
}finally{Stop-TestNotes}

Start-TestNotes
try{
    Assert-Check ([LeafWin]::SendMessage($win,32768,520,0).ToInt32() -eq 1) 'shortcut changes retain old key on conflict'
}finally{Stop-TestNotes}
Start-TestNotes
try{
    $count=[LeafWin]::SendMessage($win,32768,501,0).ToInt32()
    [void][LeafWin]::SendMessage($win,786,101,0)
    Assert-Check (![LeafWin]::IsWindowVisible($h)) 'restored shortcut hides notes'
    [void][LeafWin]::SendMessage($win,786,101,0)
    Assert-Check ([LeafWin]::IsWindowVisible($h)) 'restored shortcut shows notes'
    [void][LeafWin]::SendMessage($win,786,102,0)
    $panel=[LeafWin]::FindWindow("$c.Pop",'轻笺便签管理中心')
    Assert-Check ($panel -ne [IntPtr]::Zero) 'global search opens manager'
    [void][LeafWin]::SendMessage($win,786,100,0)
    $last=[LeafWin]::SendMessage($win,32768,510,0)
    Assert-Check ([LeafWin]::SendMessage($win,32768,501,0).ToInt32() -eq ($count+1) -and [LeafWin]::IsWindowVisible([LeafWin]::GetWindow($last,5))) 'quick capture starts editing'
}finally{Stop-TestNotes}

$original=@(Get-Content $file -Raw|ConvertFrom-Json)
Start-TestNotes
try{
    @{width=356;height=272;top=$true;markdown=$true;snap=$false}|ConvertTo-Json|Set-Content "$dir/preferences.json" -Encoding utf8NoBOM
    [void][LeafWin]::SendMessage($win,32768,1,0)
    $last=[LeafWin]::SendMessage($win,32768,510,0)
    $editor=[LeafWin]::GetWindow($last,5)
    [void][LeafWin]::SendMessage($editor,12,0,'资源与默认值检查')
    [void][LeafWin]::SendMessage($last,6,0,0)
    Assert-Check ([LeafWin]::SendMessage($last,32768,522,9).ToInt32() -gt 100) 'resource center loads layout templates'
    # A failed Studio commit must never enter the active note or recovery queue.
    Start-Sleep -Milliseconds 950
    $baseline=(Get-FileHash $file).Hash
    $lock=[IO.File]::Open($file,'Open','Read','Read')
    try{
        $rejected=[LeafWin]::SendMessage($last,32768,522,22).ToInt32()
        $active=[LeafWin]::SendMessage($last,32768,522,8).ToInt32()
        Assert-Check ($active -eq 1 -and $rejected -eq -1) "locked layout stays unapplied (active=$active result=$rejected)"
        Assert-Check (!(Test-Path "$dir/notes.pending") -and (Get-FileHash $file).Hash -eq $baseline) 'failed layout excluded from recovery'
    }finally{$lock.Dispose()}
    Assert-Check ([LeafWin]::SendMessage($last,32768,522,22).ToInt32() -eq 1) 'resource center applies Cornell'
    $all=@(Get-Content $file -Raw|ConvertFrom-Json)
    $new=$all[-1]
    Assert-Check ($new.top -and $new.markdown -and $new.pages[0].texts[1] -eq '资源与默认值检查') 'new defaults and layout preserve source'
    Assert-Check ($original[0].text -eq $all[0].text -and $original[0].top -eq $all[0].top) 'preferences leave existing notes alone'
    [void][LeafWin]::SendMessage($last,32768,522,20)
    [void][LeafWin]::SendMessage($last,32768,522,22)
    Assert-Check ([LeafWin]::SendMessage($last,32768,522,8).ToInt32() -eq 3) 'resource center remembers selected layout'
}finally{Stop-TestNotes}
$stored=@(Get-Content $file -Raw|ConvertFrom-Json)[-1]
Assert-Check ($stored.pages.Count -eq 1 -and $stored.text -eq '资源与默认值检查') 'layout reselect does not duplicate sections'

function Invoke-WorkspaceTest([int]$op){[LeafWin]::SendMessage($win,32768,530,$op)}
Start-TestNotes
try{
    $first=Invoke-WorkspaceTest 0
    $last=[LeafWin]::SendMessage($win,32768,510,0)
    Assert-Check ($first -ne $last -and (Invoke-WorkspaceTest 1).ToInt32() -eq 1 -and (Invoke-WorkspaceTest 2).ToInt32() -eq 1) 'assign and rename group'
    $baseline=(Get-FileHash $file).Hash
    $lock=[IO.File]::Open($file,'Open','Read','Read')
    try{
        Assert-Check ((Invoke-WorkspaceTest 3).ToInt32() -eq 0 -and [LeafWin]::IsWindowVisible($last) -and (Get-FileHash $file).Hash -eq $baseline -and !(Test-Path "$dir/notes.pending")) 'locked workspace switch leaves desktop and recovery intact'
    }finally{$lock.Dispose()}
    [void][LeafWin]::SendMessage($win,786,102,0)
    Assert-Check ((Invoke-WorkspaceTest 4).ToInt32() -eq 1) 'manager search matches group'
    Assert-Check ((Invoke-WorkspaceTest 920).ToInt32() -eq 1 -and (Invoke-WorkspaceTest 5).ToInt32() -eq 1 -and [LeafWin]::IsWindowVisible($first) -and ![LeafWin]::IsWindowVisible($last)) 'manager clicks isolate workspace'
}finally{Stop-TestNotes}
Start-TestNotes
try{
    $first=Invoke-WorkspaceTest 0
    $last=[LeafWin]::SendMessage($win,32768,510,0)
    Assert-Check ([LeafWin]::IsWindowVisible($first) -and ![LeafWin]::IsWindowVisible($last)) 'workspace survives restart'
    1..2|ForEach-Object{[void][LeafWin]::SendMessage($win,786,101,0)}
    Assert-Check ([LeafWin]::IsWindowVisible($first) -and ![LeafWin]::IsWindowVisible($last)) 'hide and reveal respect workspace'
    [void][LeafWin]::SendMessage($win,786,100,0)
    [void][LeafWin]::SendMessage($win,32768,4,0)
    $notes=@(Get-Content $file -Raw|ConvertFrom-Json)
    Assert-Check ($notes[-1].group -eq '论文' -and !$notes[-1].in_workspace -and [LeafWin]::IsWindowVisible($last) -and $notes[-2].text -eq $stored.text) 'capture inherits group and show all restores other notes'
}finally{Stop-TestNotes}

Add-Type @'
using System;
using System.Runtime.InteropServices;
public class LeafWorkspaceWin {
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int m,int w,int l);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr h,IntPtr after,string c,IntPtr t);
}
'@
$workspaceFailures=[Collections.Generic.List[string]]::new()
function Check-Workspace($ok,[string]$description){
    if($ok){Write-Host "PASS $description"}
    else{$workspaceFailures.Add($description); Write-Host "FAIL $description"}
}
function Get-WorkspaceMenu {
    $popup=Invoke-WorkspaceTest 6
    if($popup -eq [IntPtr]::Zero){throw 'Expected an open workspace menu'}
    $menu=Get-Content "$dir/workspace-menu.json" -Raw | ConvertFrom-Json
    $menu | Add-Member -NotePropertyName hwnd -NotePropertyValue $popup -PassThru
}
function Click-WorkspaceRow($menu,$row,[string]$mode='click'){
    if(!$row){return $false}
    $x=switch($mode){'next' {$menu.nextX}; 'status' {$menu.statusX}; default {$menu.x}}
    if($menu.page -eq 3 -and $row.id -in 920,922){$x=$menu.statusX}
    $point=[int]$x+65536*[int]$row.y
    if($mode -eq 'post'){
        return [LeafWorkspaceWin]::PostMessage($menu.hwnd,514,0,$point)
    }
    [void][LeafWin]::SendMessage($menu.hwnd,$(if($mode -eq 'right'){517}else{514}),0,$point)
    return $true
}
function Click-WorkspaceId([int]$rowId,[string]$mode='click'){
    $menu=Get-WorkspaceMenu
    Click-WorkspaceRow $menu ($menu.rows | Where-Object id -eq $rowId | Select-Object -First 1) $mode
}
function Open-WorkspaceManager([string]$query=''){
    [void][LeafWin]::SendMessage($win,32771,0,517)
    if(!(Click-WorkspaceId 903)){throw 'Missing native manager entry'}
    $panel=Get-WorkspaceMenu
    $search=[LeafWorkspaceWin]::FindWindowEx($panel.hwnd,[IntPtr]::Zero,'Edit',[IntPtr]::Zero)
    if($search -eq [IntPtr]::Zero){throw 'Missing native workspace search control'}
    [void][LeafWin]::SendMessage($search,12,0,$query)
}
function Open-WorkspaceSwitch([switch]$FromManager){
    if($FromManager){Open-WorkspaceManager}
    else{[void][LeafWin]::SendMessage($win,32771,0,517)}
    if(!(Click-WorkspaceId 920)){throw 'Missing native workspace switch entry'}
}
function Choose-Workspace([string]$name){
    while($true){
        $menu=Get-WorkspaceMenu
        $row=$menu.rows | Where-Object { $_.id -ge 925 -and $_.name -eq $name } | Select-Object -First 1
        if(Click-WorkspaceRow $menu $row){return}
        if(!(Click-WorkspaceId 927)){throw "Missing native workspace row $name"}
    }
}
function Select-Workspace([string]$name){
    Open-WorkspaceSwitch
    Choose-Workspace $name
}
function Get-PreviousWorkspace {
    Open-WorkspaceSwitch -FromManager
    (Get-WorkspaceMenu).rows | Where-Object id -eq 929
}
function Complete-WorkspacePrompt([string]$title,[string]$name,[switch]$Optional){
    $deadline=[DateTime]::UtcNow.AddSeconds($(if($Optional){1}else{5}))
    do{
        $dialog=[LeafWin]::FindWindow($c,$title)
        if($dialog -ne [IntPtr]::Zero){
            $input=[LeafWorkspaceWin]::FindWindowEx($dialog,[IntPtr]::Zero,'Edit',[IntPtr]::Zero)
            $button=[LeafWorkspaceWin]::FindWindowEx($dialog,[IntPtr]::Zero,'Button',[IntPtr]::Zero)
            if($input -ne [IntPtr]::Zero -and $button -ne [IntPtr]::Zero){break}
        }
        if([DateTime]::UtcNow -ge $deadline){
            if($Optional){return $false}
            throw "Missing native prompt $title"
        }
        Start-Sleep -Milliseconds 20
    }while($true)
    $owner=0
    [void][LeafWin]::GetWindowThreadProcessId($dialog,[ref]$owner)
    if($owner -ne $p.Id){throw 'Wrong QA prompt owner'}
    if($Optional){[void][LeafWorkspaceWin]::PostMessage($input,256,27,0)}
    else{
        [void][LeafWin]::SendMessage($input,12,0,$name)
        [void][LeafWorkspaceWin]::PostMessage($button,514,0,0)
    }
    $deadline=[DateTime]::UtcNow.AddSeconds(5)
    while([LeafWin]::FindWindow($c,$title) -ne [IntPtr]::Zero){
        if([DateTime]::UtcNow -ge $deadline){throw "Native prompt did not close $title"}
        Start-Sleep -Milliseconds 20
    }
    # Drain the action after the modal window has been destroyed.
    [void](Invoke-WorkspaceTest 6)
    return $true
}
function New-WorkspaceNote([string]$title,[string]$body,[string]$group=''){
    $seed=$note.Clone()
    $seed.title=$title
    $seed.text=$body
    $seed.group=$group
    $seed.markdown=$false
    return $seed
}
function Save-WorkspaceFixture($fixture){
    ConvertTo-Json -InputObject @($fixture) -Depth 6 -Compress | Set-Content $file -Encoding utf8NoBOM -NoNewline
}
function Read-WorkspaceFixture { Get-Content $file -Encoding utf8 -Raw | ConvertFrom-Json }

Save-WorkspaceFixture @()
Start-TestNotes
try{
    # Empty startup creates one fresh note. Remove it through the real trash handler.
    [void][LeafWin]::SendMessage($h,32768,25,0)
    Open-WorkspaceManager
    Check-Workspace ((Get-WorkspaceMenu).rows.name -contains '还没有便签') 'empty manager describes the absence of notes'
    Open-WorkspaceSwitch
    $menu=Get-WorkspaceMenu
    Check-Workspace ($menu.rows.name -contains '暂无便签可切换。' -and $menu.rows.name -notcontains '未分组') 'empty workspace menu explains no notes are available'
}finally{Stop-TestNotes}
Save-WorkspaceFixture @(New-WorkspaceNote '未归档便签' '单张合成便签')
Start-TestNotes
try{
    Open-WorkspaceSwitch
    $menu=Get-WorkspaceMenu
    Check-Workspace ($menu.rows.name -contains '便签尚未分组。' -and $menu.rows.name -contains '未分组') 'ungrouped notes retain a usable workspace row and clear empty-group copy'
    Open-WorkspaceManager
    [void](Click-WorkspaceId 1000 'right')
    Check-Workspace ((Get-WorkspaceMenu).rows.name -contains '暂无其他分组。') 'assignment menu describes no other groups'
}finally{Stop-TestNotes}

$fixture=@(
    (New-WorkspaceNote '甲组便签' '工作区甲合成便签' '项目甲'),
    (New-WorkspaceNote '乙组便签' '工作区乙合成便签' '阅读乙'),
    (New-WorkspaceNote '未归档便签' '未分组合成便签'),
    (New-WorkspaceNote '验收-保留' '独立控制文本' '源组')
)
$fixture+=@(1..11 | ForEach-Object {New-WorkspaceNote ('验收-{0:D2}' -f $_) "待移动条目 $_" '源组'})
Save-WorkspaceFixture $fixture
Start-TestNotes
try{
    $a=Invoke-WorkspaceTest 100
    $b=Invoke-WorkspaceTest 101
    $ungrouped=Invoke-WorkspaceTest 102
    Open-WorkspaceManager
    $before=(Get-FileHash $file).Hash
    $panel=Get-WorkspaceMenu
    $tabY=($panel.rows | Where-Object id -eq 922).y
    $headerY=($panel.rows | Where-Object id -eq 920).y
    [void][LeafWin]::SendMessage($panel.hwnd,514,0,[int]($panel.x+65536*$headerY))
    Check-Workspace ((Get-WorkspaceMenu).page -eq 3) 'manager title is inert outside the switcher button'
    $more=($panel.tabs | Where-Object index -eq -1).x
    [void][LeafWin]::SendMessage($panel.hwnd,514,0,[int]($more+65536*$tabY))
    $page=Get-WorkspaceMenu
    Check-Workspace ($page.filter -eq 4 -and $page.matches -gt 0) 'more groups advances to the fourth group'
    [void](Invoke-WorkspaceTest 224)
    Check-Workspace ((Get-WorkspaceMenu).filter -eq 0) 'Ctrl+Tab wraps the list filter to all groups'
    [void](Invoke-WorkspaceTest 225)
    Check-Workspace ((Get-WorkspaceMenu).filter -eq 4) 'Ctrl+Shift+Tab wraps in reverse'
    [void](Invoke-WorkspaceTest 222)
    $tab=($panel.tabs | Where-Object index -eq 1).x
    [void][LeafWin]::SendMessage($panel.hwnd,514,0,[int]($tab+65536*$tabY))
    $page=Get-WorkspaceMenu
    $expected=@($fixture | Where-Object group -eq $panel.groups[0]).Count
    Check-Workspace ($page.filter -eq 1 -and $page.matches -eq $expected -and !($page.rows | Where-Object id -eq 922).enabled) 'group filter limits the list and leaves empty-query batch disabled'
    [void](Invoke-WorkspaceTest 223)
    Check-Workspace ((Get-WorkspaceMenu).selected -eq 1000) 'Down selects the first result'
    $search=[LeafWorkspaceWin]::FindWindowEx($page.hwnd,[IntPtr]::Zero,'Edit',[IntPtr]::Zero)
    [void][LeafWin]::SendMessage($search,12,0,'绝无匹配')
    Check-Workspace ((Get-WorkspaceMenu).matches -eq 0) 'query intersects the group filter'
    [void](Invoke-WorkspaceTest 222)
    $page=Get-WorkspaceMenu
    Check-Workspace ($page.filter -eq 1 -and $page.matches -eq $expected) 'first Escape clears search and preserves group'
    [void](Invoke-WorkspaceTest 222)
    $page=Get-WorkspaceMenu
    Check-Workspace ($page.filter -eq 0 -and $page.matches -eq $fixture.Count -and (Get-FileHash $file).Hash -eq $before -and [LeafWin]::IsWindowVisible($a) -and [LeafWin]::IsWindowVisible($b) -and [LeafWin]::IsWindowVisible($ungrouped)) 'second Escape restores all results without changing the desktop or data'
    Select-Workspace '项目甲'
    $previous=Get-PreviousWorkspace
    $clicked=Click-WorkspaceId 929
    Check-Workspace ($previous.name -eq '恢复上次 · 全部便签' -and $clicked -and [LeafWin]::IsWindowVisible($a) -and [LeafWin]::IsWindowVisible($b) -and [LeafWin]::IsWindowVisible($ungrouped)) 'restore previous from a named group returns to all notes'

    Select-Workspace '项目甲'
    Select-Workspace '阅读乙'
    # Selecting the same group again must keep the previous group available.
    Select-Workspace '阅读乙'
    $previous=Get-PreviousWorkspace
    $clicked=Click-WorkspaceId 929
    Check-Workspace ($previous.name -eq '恢复上次 · 项目甲' -and $previous.icon -ne '' -and $clicked -and [LeafWin]::IsWindowVisible($a) -and ![LeafWin]::IsWindowVisible($b)) 'restore previous opens the other named group after repeated selection'
    $previous=Get-PreviousWorkspace
    $clicked=Click-WorkspaceId 929
    Check-Workspace ($previous.name -eq '恢复上次 · 阅读乙' -and $clicked -and ![LeafWin]::IsWindowVisible($a) -and [LeafWin]::IsWindowVisible($b)) 'restore previous toggles back to the named group it left'

    Select-Workspace '项目甲'
    Select-Workspace '阅读乙'
    $baseline=(Get-FileHash $file).Hash
    $lock=[IO.File]::Open($file,'Open','Read','Read')
    try{
        Open-WorkspaceManager '甲组便签'
        [void](Click-WorkspaceId 1000 'right')
        if(!(Click-WorkspaceId 924 'post')){throw 'Missing rename entry'}
        [void](Complete-WorkspacePrompt '重命名整个分组' '项目拒绝')
        Select-Workspace '未分组'
        $previous=Get-PreviousWorkspace
        Check-Workspace ($previous.name -eq '恢复上次 · 项目甲' -and ![LeafWin]::IsWindowVisible($a) -and [LeafWin]::IsWindowVisible($b) -and ![LeafWin]::IsWindowVisible($ungrouped) -and (Get-FileHash $file).Hash -eq $baseline -and !(Test-Path "$dir/notes.pending")) "locked rename and switch keep the desktop, file and previous group (observed '$($previous.name)')"
    }finally{$lock.Dispose()}
    $clicked=Click-WorkspaceId 929
    Check-Workspace ($clicked -and [LeafWin]::IsWindowVisible($a) -and ![LeafWin]::IsWindowVisible($b)) 'native click on visible 929 restores the workspace after unlock'

    Select-Workspace '项目甲'
    Select-Workspace '阅读乙'
    Open-WorkspaceManager '独立控制文本'
    [void](Click-WorkspaceId 1000 'right')
    Choose-Workspace '项目甲'
    $previous=Get-PreviousWorkspace
    Check-Workspace ($previous.name -eq '恢复上次 · 项目甲') 'moving one note does not rewrite the previous workspace'
    Open-WorkspaceManager '甲组便签'
    [void](Click-WorkspaceId 1000 'right')
    if(!(Click-WorkspaceId 924 'post')){throw 'Missing rename entry'}
    [void](Complete-WorkspacePrompt '重命名整个分组' '项目甲改')
    $previous=Get-PreviousWorkspace
    Check-Workspace ($previous.name -eq '恢复上次 · 项目甲改' -and (Read-WorkspaceFixture | Where-Object title -eq '甲组便签').group -eq '项目甲改') 'renaming the previous workspace maintains its entry'

    # Move the other member away, then delete the last note in the previous group.
    Open-WorkspaceManager '独立控制文本'
    [void](Click-WorkspaceId 1000 'right')
    Choose-Workspace '源组'
    [void][LeafWin]::SendMessage($a,165,2,0)
    if(!(Click-WorkspaceId 905) -or !(Click-WorkspaceId 25)){throw 'Missing native delete confirmation'}
    Check-Workspace (!(Get-PreviousWorkspace) -and !(Read-WorkspaceFixture | Where-Object title -eq '甲组便签')) 'deleting the last member clears the previous workspace'
    Open-WorkspaceManager '独立控制文本'
    [void](Click-WorkspaceId 1000 'right')
    if(!(Click-WorkspaceId 922 'post')){throw 'Missing create group entry'}
    [void](Complete-WorkspacePrompt '新建或移入分组' '项目甲改')
    Check-Workspace (!(Get-PreviousWorkspace) -and (Read-WorkspaceFixture | Where-Object title -eq '验收-保留').group -eq '项目甲改') 'recreating a deleted group does not resurrect workspace history'

    Select-Workspace '未分组'
    $previous=Get-PreviousWorkspace
    $clicked=Click-WorkspaceId 929
    Check-Workspace ($previous.name -eq '恢复上次 · 阅读乙' -and $clicked -and [LeafWin]::IsWindowVisible($b) -and ![LeafWin]::IsWindowVisible($ungrouped)) 'ungrouped workspace returns to the named group'
    $previous=Get-PreviousWorkspace
    $clicked=Click-WorkspaceId 929
    Check-Workspace ($previous.name -eq '恢复上次 · 未分组' -and $clicked -and ![LeafWin]::IsWindowVisible($b) -and [LeafWin]::IsWindowVisible($ungrouped)) 'previous-workspace entry distinguishes ungrouped from all notes'
    Select-Workspace '全部便签'

    foreach($query in @('','   ','绝无匹配')){
        Open-WorkspaceManager $query
        $before=(Get-FileHash $file).Hash
        if(!(Click-WorkspaceId 922 'post')){throw 'Missing manager batch row'}
        $prompt=Complete-WorkspacePrompt '批量移动搜索结果' '' -Optional
        Check-Workspace (!$prompt -and (Get-FileHash $file).Hash -eq $before) "batch movement disabled for query '$query'"
        if($query -eq '绝无匹配'){
            if($prompt){Open-WorkspaceManager $query}
            Check-Workspace ((Get-WorkspaceMenu).rows.name -contains '未找到匹配的便签') 'manager shows the no-match state'
        }
    }

    Open-WorkspaceManager '验收 移动'
    $menu=Get-WorkspaceMenu
    $batch=$menu.rows | Where-Object id -eq 922
    Check-Workspace ($batch.hint -eq '11 张') "batch control displays all 11 matches before the move (observed '$($batch.hint)')"
    if(!(Click-WorkspaceId -6 'next')){throw 'Missing manager pager'}
    $page=Get-WorkspaceMenu
    if($page.offset -le 0){throw 'Native next-page click did not advance'}
    $pageFirst=Invoke-WorkspaceTest (103+$page.offset)
    [void](Click-WorkspaceId 1000 'status')
    Check-Workspace (![LeafWin]::IsWindowVisible($pageFirst) -and [LeafWin]::IsWindowVisible((Invoke-WorkspaceTest 103))) 'second-page visibility click targets the displayed note'
    [void](Click-WorkspaceId 1000 'status')
    [void](Click-WorkspaceId 1000 'right')
    Check-Workspace ((Get-WorkspaceMenu).owner -eq $pageFirst.ToInt64()) 'second-page context click targets the displayed note'

    Open-WorkspaceManager '验收 移动'
    [void](Click-WorkspaceId -6 'next')
    $baseline=(Get-FileHash $file).Hash
    $lock=[IO.File]::Open($file,'Open','Read','Read')
    try{
        [void](Click-WorkspaceId 922 'post')
        [void](Complete-WorkspacePrompt '批量移动搜索结果' '批量归档')
        Check-Workspace ((Get-FileHash $file).Hash -eq $baseline -and !(Test-Path "$dir/notes.pending") -and [LeafWin]::IsWindowVisible($pageFirst) -and !(Get-ChildItem "$dir/notes.json.*.tmp")) 'locked second-page batch leaves all notes and the recovery queue unchanged'
    }finally{$lock.Dispose()}
    Open-WorkspaceManager '验收 移动'
    [void](Click-WorkspaceId -6 'next')
    [void](Click-WorkspaceId 922 'post')
    [void](Complete-WorkspacePrompt '批量移动搜索结果' '批量归档')
    $data=@(Read-WorkspaceFixture)
    $moved=@($data | Where-Object group -eq '批量归档')
    $unmatched=$data | Where-Object title -eq '验收-保留'
    Check-Workspace ($moved.Count -eq 11 -and $unmatched.group -eq '项目甲改' -and $unmatched.text -eq '独立控制文本' -and $data.Count -eq 14) "second-page batch moves every result and preserves nonmatches (moved $($moved.Count)/11)"
}finally{Stop-TestNotes}

function Open-WorkspaceHotkey {
    [void][LeafWin]::SendMessage($win,786,103,0)
    $menu=Get-WorkspaceMenu
    if($menu.page -ne 9){throw "Expected workspace page from hotkey, got $($menu.page)"}
    $menu
}
function Get-WorkspaceGroupRows($menu){$menu.rows | Where-Object {$_.id -ge 930 -and $_.id -le 937}}
function Get-WorkspaceGroupRow($menu,[string]$name){Get-WorkspaceGroupRows $menu | Where-Object name -eq $name}
function Open-WorkspaceGroupOptions($menu,[string]$name,[switch]$Keyboard){
    while(!($row=Get-WorkspaceGroupRow $menu $name)){
        if(!(Click-WorkspaceId 927)){throw "Missing workspace group $name"}
        $menu=Get-WorkspaceMenu
    }
    if($Keyboard){
        # Navigate without a pointer. The offscreen popup receives WM_MOUSELEAVE immediately.
        foreach($entry in $menu.rows){
            if($entry.id -gt 0 -and $entry.enabled){
                [void][LeafWin]::SendMessage($menu.hwnd,256,40,0)
            }
            if($entry.id -eq $row.id){break}
        }
        if((Invoke-WorkspaceTest 220).ToInt32() -ne 1){throw 'Workspace did not handle the Menu key'}
    }else{[void](Click-WorkspaceRow $menu $row 'right')}
    $options=Get-WorkspaceMenu
    if($options.page -ne 11){throw "Expected workspace group options, got page $($options.page)"}
    $options
}
function Invoke-WorkspaceDrag($menu,$source,$target,[int]$cancel=0){
    if(!$source -or !$target){throw 'Missing drag source or target row'}
    $from=[int]$menu.x+65536*[int]$source.y
    $to=[int]$menu.x+65536*[int]$target.y
    [void][LeafWin]::SendMessage($menu.hwnd,513,1,$from)
    [void][LeafWin]::SendMessage($menu.hwnd,512,1,$to)
    if($cancel -eq 533){
        if((Invoke-WorkspaceTest 221).ToInt32() -ne 1){throw 'Workspace did not own mouse capture'}
    }elseif($cancel){[void][LeafWin]::SendMessage($menu.hwnd,$cancel,0,0)}
    [void][LeafWin]::SendMessage($menu.hwnd,514,0,$to)
}

$fixture=@(New-WorkspaceNote '未分组样本' '待定便签')
$fixture+=@(1..11 | ForEach-Object {
    $name='组 {0:D2}' -f $_
    New-WorkspaceNote $name "分组合成便签 $_" $name
})
$fixture+=@(New-WorkspaceNote '组 11 副本' '同组第二张便签' '组 11')
Save-WorkspaceFixture $fixture
Start-TestNotes
try{
    $ungrouped=Invoke-WorkspaceTest 100
    $firstGroup=Invoke-WorkspaceTest 101
    $favorite=Invoke-WorkspaceTest 111
    $names=@(Get-Content "$dir/hotkeys.json" -Encoding utf8 -Raw | ConvertFrom-Json)
    $menu=Open-WorkspaceHotkey
    Check-Workspace ($names.Count -eq 4 -and $names[3] -eq 'Ctrl+Alt+G' -and $menu.page -eq 9) 'saved fourth hotkey opens workspace directly after restart'
    $before=@(Get-WorkspaceGroupRows $menu)
    if($before.Count -lt 2){throw 'Workspace drag test requires at least two rows per page'}
    $ignored=(Invoke-WorkspaceTest 209).ToInt32()
    Check-Workspace ($ignored -eq 0 -and [LeafWin]::IsWindowVisible($ungrouped) -and [LeafWin]::IsWindowVisible($firstGroup)) 'number 9 without previous workspace leaves all notes visible'
    Check-Workspace ((Invoke-WorkspaceTest 201).ToInt32() -eq 1 -and [LeafWin]::IsWindowVisible($ungrouped) -and ![LeafWin]::IsWindowVisible($firstGroup)) 'number 1 switches to the first visible workspace including ungrouped'
    $null=Open-WorkspaceHotkey
    Check-Workspace ((Invoke-WorkspaceTest 219).ToInt32() -eq 1 -and [LeafWin]::IsWindowVisible($ungrouped) -and [LeafWin]::IsWindowVisible($firstGroup)) 'numpad 9 restores the previous workspace'
    $menu=Open-WorkspaceHotkey
    if(!(Click-WorkspaceId 927)){throw 'Missing second workspace page'}
    $page=Get-WorkspaceMenu
    $pageGroup=@(Get-WorkspaceGroupRows $page)[0].name
    $index=[Array]::IndexOf([string[]]$fixture.title,[string]$pageGroup)
    if($index -lt 1){throw "Unexpected second-page group $pageGroup"}
    $pageNote=Invoke-WorkspaceTest (100+$index)
    Check-Workspace ((Invoke-WorkspaceTest 211).ToInt32() -eq 1 -and [LeafWin]::IsWindowVisible($pageNote) -and ![LeafWin]::IsWindowVisible($ungrouped)) 'numpad 1 switches to the first workspace on the current page'
    $null=Open-WorkspaceHotkey
    Check-Workspace ((Invoke-WorkspaceTest 200).ToInt32() -eq 1 -and [LeafWin]::IsWindowVisible($ungrouped) -and [LeafWin]::IsWindowVisible($firstGroup)) 'number 0 switches to all notes'

    $menu=Open-WorkspaceHotkey
    $original=@(Get-WorkspaceGroupRows $menu)
    $originalNames=$original.name -join '|'
    foreach($cancel in @(31,533)){
        Invoke-WorkspaceDrag $menu $original[0] $original[1] $cancel
        $menu=Get-WorkspaceMenu
        Check-Workspace (((Get-WorkspaceGroupRows $menu).name -join '|') -eq $originalNames -and [LeafWin]::IsWindowVisible($firstGroup)) "drag cancellation message $cancel preserves order and workspace"
    }
    Invoke-WorkspaceDrag $menu $original[0] @{y=-4}
    $menu=Get-WorkspaceMenu
    Check-Workspace (((Get-WorkspaceGroupRows $menu).name -join '|') -eq $originalNames -and [LeafWin]::IsWindowVisible($firstGroup)) 'dropping outside the menu leaves order and workspace intact'
    Invoke-WorkspaceDrag $menu $original[0] $original[1]
    $menu=Get-WorkspaceMenu
    $reordered=@(Get-WorkspaceGroupRows $menu)
    Check-Workspace ($reordered[0].name -eq $original[1].name -and $reordered[1].name -eq $original[0].name -and [LeafWin]::IsWindowVisible($firstGroup)) 'dragging inside the page reorders adjacent groups and keeps all notes visible'

    $lastOnPage=$reordered[-1].name
    $null=Open-WorkspaceGroupOptions $menu $lastOnPage
    if(!(Click-WorkspaceId 945)){throw 'Missing move-down workspace command'}
    $menu=Open-WorkspaceHotkey
    $after=@(Get-WorkspaceGroupRows $menu)
    Check-Workspace ($after[-1].name -eq $pageGroup -and $after.name -notcontains $lastOnPage) 'moving down crosses the visible page boundary'
    $null=Open-WorkspaceGroupOptions $menu $lastOnPage
    if(!(Click-WorkspaceId 944)){throw 'Missing move-up workspace command'}
    $menu=Open-WorkspaceHotkey
    Check-Workspace (((Get-WorkspaceGroupRows $menu).name -join '|') -eq ($reordered.name -join '|')) 'moving up across the boundary restores the first-page order'

    $null=Open-WorkspaceGroupOptions $menu '未分组' -Keyboard
    if(!(Click-WorkspaceId 940) -or (Get-WorkspaceMenu).page -ne 12 -or !(Click-WorkspaceId 952)){
        throw 'Missing ungrouped color selection'
    }
    $menu=Open-WorkspaceHotkey
    $ungroupedRow=Get-WorkspaceGroupRow $menu '未分组'
    Check-Workspace ($ungroupedRow.tone -eq 2 -and (Read-WorkspaceFixture | Where-Object title -eq '未分组样本').group_meta.color -eq 2) 'keyboard context menu customizes and saves the ungrouped workspace'

    $null=Open-WorkspaceGroupOptions $menu '组 11'
    if(!(Click-WorkspaceId 940) -or !(Click-WorkspaceId 954)){throw 'Missing named workspace color selection'}
    $menu=Open-WorkspaceHotkey
    $null=Open-WorkspaceGroupOptions $menu '组 11'
    if(!(Click-WorkspaceId 941) -or (Get-WorkspaceMenu).page -ne 13){throw 'Missing named workspace icon page'}
    $icon=(Get-WorkspaceMenu).rows | Where-Object id -eq 963
    if(!(Click-WorkspaceId 963)){throw 'Missing named workspace icon option'}
    $menu=Open-WorkspaceHotkey
    $null=Open-WorkspaceGroupOptions $menu '组 11'
    if(!(Click-WorkspaceId 942)){throw 'Missing workspace favorite command'}
    $menu=Open-WorkspaceHotkey
    $pinned=@(Get-WorkspaceGroupRows $menu)
    $named=@(Read-WorkspaceFixture | Where-Object group -eq '组 11')
    $saved=@($named | Where-Object {$_.group_meta.favorite -and $_.group_meta.color -eq 4 -and $_.group_meta.icon -eq 3})
    Check-Workspace ($pinned[0].name -eq '组 11' -and $pinned[0].tone -eq 4 -and $pinned[0].icon -eq $icon.icon -and $saved.Count -eq 2) 'favorite leads the first page and both group members persist its badge'
    Invoke-WorkspaceDrag $menu $pinned[0] $pinned[1]
    $menu=Get-WorkspaceMenu
    Check-Workspace (((Get-WorkspaceGroupRows $menu).name -join '|') -eq ($pinned.name -join '|') -and [LeafWin]::IsWindowVisible($ungrouped)) 'drag across the favorite boundary preserves order and workspace'
    Check-Workspace ((Invoke-WorkspaceTest 201).ToInt32() -eq 1 -and [LeafWin]::IsWindowVisible($favorite) -and ![LeafWin]::IsWindowVisible($ungrouped)) 'number 1 follows the new favorite order'
}finally{Stop-TestNotes}

Start-TestNotes
try{
    $ungrouped=Invoke-WorkspaceTest 100
    $favorite=Invoke-WorkspaceTest 111
    $menu=Open-WorkspaceHotkey
    $restored=@(Get-WorkspaceGroupRows $menu)
    Check-Workspace (($restored.name -join '|') -eq ($pinned.name -join '|') -and $restored[0].tone -eq 4 -and $restored[0].icon -eq $icon.icon -and [LeafWin]::IsWindowVisible($favorite) -and ![LeafWin]::IsWindowVisible($ungrouped)) 'restart restores workspace selection, order, favorite, color and icon'
    $null=Open-WorkspaceGroupOptions $menu '组 11'
    if(!(Click-WorkspaceId 943)){throw 'Missing reset workspace style command'}
    $menu=Open-WorkspaceHotkey
    $reset=@(Read-WorkspaceFixture | Where-Object group -eq '组 11' | Where-Object {$_.group_meta.favorite -and !$_.group_meta.color -and !$_.group_meta.icon})
    Check-Workspace ($reset.Count -eq 2 -and (Get-WorkspaceGroupRow $menu '组 11').icon -ne $icon.icon) 'reset restores automatic style for both notes and retains favorite'
    $null=Open-WorkspaceGroupOptions $menu '组 11'
    if(!(Click-WorkspaceId 942)){throw 'Missing workspace unfavorite command'}
    $menu=Open-WorkspaceHotkey
    $unfavorited=@(Read-WorkspaceFixture | Where-Object group -eq '组 11' | Where-Object {!$_.group_meta.favorite})
    Check-Workspace ($unfavorited.Count -eq 2 -and @(Get-WorkspaceGroupRows $menu)[0].name -ne '组 11') 'unfavorite removes the group from the pinned order and saves the change'
    $null=Open-WorkspaceGroupOptions $menu '未分组'
    if(!(Click-WorkspaceId 940) -or !(Click-WorkspaceId 950)){throw 'Missing automatic ungrouped color option'}
    $menu=Open-WorkspaceHotkey
    $null=Open-WorkspaceGroupOptions $menu '未分组'
    if(!(Click-WorkspaceId 946)){throw 'Missing workspace options back command'}
    Check-Workspace ((Get-WorkspaceMenu).page -eq 9 -and !(Read-WorkspaceFixture | Where-Object title -eq '未分组样本').group_meta.color) 'automatic color and Back return to the workspace list with the default saved'
}finally{Stop-TestNotes}

function Wait-LinkedText([int]$op,[string]$label){
    $until=[datetime]::UtcNow.AddSeconds(10)
    do{
        if((Invoke-WorkspaceTest $op).ToInt32() -eq 1){Write-Host "PASS $label";return}
        Start-Sleep -Milliseconds 100
    }while([datetime]::UtcNow -lt $until)
    throw "File preview timeout $label"
}
$project=New-Item -ItemType Directory "$dir/项目"
$todo=Join-Path $project 'TODO.md'
$done=Join-Path $project 'DONE.md'
[IO.File]::WriteAllText($todo,"# 合成任务")
[IO.File]::WriteAllText($done,"- [x] 合成完成")
$sourceHash=(Get-FileHash $todo).Hash
Save-WorkspaceFixture @(New-WorkspaceNote '文档窗' '原便签')
Start-TestNotes
try{
    [void](Invoke-WorkspaceTest 230)
    Wait-LinkedText 231 'folder links TODO first'
    $handle=Invoke-WorkspaceTest 100
    [void][LeafWin]::SendMessage($handle,514,0,[int](340*$zoom)+65536*[int](51*$zoom))
    Wait-LinkedText 232 'native tab click shows DONE'
    [void](Invoke-WorkspaceTest 235)
    Wait-LinkedText 231 'previous tab reads original file'
    [void](Invoke-WorkspaceTest 237)
    $share=Get-Content "$dir/分享.json" -Raw
    Assert-Check ($share -notmatch 'TODO.md|合成任务|项目' -and $share.Contains("原便签")) 'share excludes external content and file paths'
    [void](Invoke-WorkspaceTest 238)
    Assert-Check ((Click-WorkspaceId 869) -and (Click-WorkspaceId 879)) 'file menu moves active tab right'
}finally{Stop-TestNotes}
$state=@(Read-WorkspaceFixture)[0]
Assert-Check ($state.files.selected -eq 1 -and $state.files.paths[1].EndsWith("TODO.md") -and $state.text -eq "原便签" -and (Get-FileHash $todo).Hash -eq $sourceHash) 'reorder persists without replacing original note or file'
Start-TestNotes
try{
    Wait-LinkedText 231 'restart restores selected file'
    Assert-Check ((Invoke-WorkspaceTest 240).ToInt32() -eq 1) 'linked editor snapshot preserves local note'
    Assert-Check ((Invoke-WorkspaceTest 241).ToInt32() -eq 1 -and [IO.File]::ReadAllText($todo) -eq '合成任务 · 已编辑') 'linked write restores local editor and updates only the file'
    . "$PSScriptRoot/linked-checks.ps1"
    [IO.File]::WriteAllText("$project/临时.md","外部更新")
    [IO.File]::Move("$project/临时.md",$todo,$true)
    Wait-LinkedText 233 'directory notification observes atomic replacement'
    [IO.File]::Move($todo,"$project/移走.md")
    Wait-LinkedText 234 'missing file shows explicit status'
    [IO.File]::Move("$project/移走.md",$todo)
    Wait-LinkedText 233 'restored path automatically reloads'
    [void][LeafWin]::SendMessage($win,32768,5,0)
    [IO.File]::WriteAllText($todo,"合成任务 · 隐藏期间修改")
    [void][LeafWin]::SendMessage($win,32768,4,0)
    Wait-LinkedText 231 'show reloads a document modified while hidden'
    [void](Invoke-WorkspaceTest 238)
    Assert-Check (Click-WorkspaceId 871) 'return to original note keeps the document list'
    Wait-LinkedText 236 'local view still reads original note'
    [void](Invoke-WorkspaceTest 235)
    Wait-LinkedText 232 'keyboard cycle reopens a linked file from local view'
    [void](Invoke-WorkspaceTest 235)
    Wait-LinkedText 231 'cycle returns to updated document after hiding'
    [void](Invoke-WorkspaceTest 238)
    Assert-Check ((Click-WorkspaceId 869) -and (Click-WorkspaceId 873)) 'close tab through file menu'
    Wait-LinkedText 232 'close chooses remaining document'
    [void](Invoke-WorkspaceTest 238)
    Assert-Check ((Click-WorkspaceId 869) -and (Click-WorkspaceId 873)) 'close last file'
    Wait-LinkedText 236 'local text survives closing every tab'
    Assert-Check ((Test-Path $done) -and [IO.File]::ReadAllText($todo) -eq "合成任务 · 隐藏期间修改") 'closing never deletes or rewrites external documents'
}finally{Stop-TestNotes}

if($workspaceFailures.Count){throw "Workspace regression: $($workspaceFailures.Count) checks failed"}
