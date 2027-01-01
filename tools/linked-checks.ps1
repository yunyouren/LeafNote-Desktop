# Run inside the isolated linked-document fixture from smoke.ps1.
function Test-LinkedState([int]$operation) {
    (Invoke-WorkspaceTest $operation).ToInt32() -eq 1
}
function Set-FileDecision([string]$choice) {
    [IO.File]::WriteAllText("$dir/decision",$choice)
}
$docWindow=Invoke-WorkspaceTest 100
$docsEditor=[LeafWin]::GetWindow($docWindow,5)
$original='合成任务 · 已编辑'
$external='外部更新'
$utf8=[Text.UTF8Encoding]::new($true)
$source="第一行`r`n第二行"
[IO.File]::WriteAllText($todo,$source,$utf8)
[void](Invoke-WorkspaceTest 248)
$sourceHash=(Get-FileHash $todo).Hash
$sourceAcl=(Get-Acl -LiteralPath $todo).Sddl
[void](Invoke-WorkspaceTest 238)
Assert-Check ((Click-WorkspaceId 881) -and (Test-LinkedState 245)) 'read lock rejects editing and keeps original'
[void](Invoke-WorkspaceTest 238)
Assert-Check (Click-WorkspaceId 881) 'read lock can be disabled'
[void][LeafWin]::SendMessage($docWindow,514,0,[int](452*$zoom)+65536*[int](51*$zoom))
Assert-Check (Test-LinkedState 243) 'tab action opens a clean editor with file status'
[void][LeafWin]::SendMessage($docsEditor,12,0,"本地一`r`n本地二")
Assert-Check (Test-LinkedState 244) 'file edit is dirty independently of note autosave'
Assert-Check ((Test-LinkedState 246) -and (Test-LinkedState 247)) 'save as rejects original and context menu does not write'
Assert-Check ((Click-WorkspaceId 883) -and ((Get-FileHash $todo).Hash -eq $sourceHash)) 'save as keeps the original bytes'
$bytes=[IO.File]::ReadAllBytes("$dir/copy.md")
Assert-Check (($bytes[0..2] -join ',') -eq '239,187,191' -and [IO.File]::ReadAllText("$dir/copy.md") -ceq "本地一`r`n本地二") 'save as copies BOM and CRLF without duplicate CR'
Set-FileDecision 'discard'
[void](Invoke-WorkspaceTest 247)
Assert-Check ((Click-WorkspaceId 884) -and (Test-LinkedState 249) -and (Get-FileHash $todo).Hash -eq $sourceHash) 'discard returns to the note without writing the original'
Assert-Check (Test-LinkedState 240) 'fresh edit starts after discard'
[IO.File]::WriteAllText($todo,$external,$utf8)
Set-FileDecision 'cancel'
[void](Invoke-WorkspaceTest 235)
Assert-Check ((Test-LinkedState 242) -and [IO.File]::ReadAllText($todo) -ceq $external) 'conflict cancellation prevents tab switch and preserves both versions'
[void][LeafWin]::SendMessage($docWindow,16,0,0)
Assert-Check ([LeafWin]::IsWindowVisible($docWindow) -and (Test-LinkedState 242)) 'cancelled close keeps the editing window visible'
[void][LeafWin]::SendMessage($win,32768,7,0)
Assert-Check (!$p.HasExited -and (Test-LinkedState 242)) 'cancelled exit keeps the editor alive'
Set-FileDecision 'changed-again'
Assert-Check (!(Test-LinkedState 241) -and (Test-LinkedState 242) -and [IO.File]::ReadAllText($todo) -ceq '第二次外部更新') 'a second change during confirmation blocks overwrite'
Set-FileDecision 'merge'
Assert-Check ((Test-LinkedState 241) -and [IO.File]::ReadAllText($todo) -ceq "第二次外部更新`n`n<!-- 轻笺本地编辑 -->`n$original") 'merge preserves external and local versions in order'
[void](Invoke-WorkspaceTest 240)
[IO.File]::WriteAllText($todo,"外部更新`r`n另一行",$utf8)
Set-FileDecision 'overwrite'
Assert-Check ((Test-LinkedState 241) -and [IO.File]::ReadAllText($todo) -ceq $original -and (Get-Acl -LiteralPath $todo).Sddl -ceq $sourceAcl) 'confirmed overwrite preserves destination permissions'
[IO.File]::WriteAllText($todo,'保存前')
[void](Invoke-WorkspaceTest 248)
[void](Invoke-WorkspaceTest 240)
$blocked=[IO.File]::Open($todo,'Open','Read','Read')
try {
    Assert-Check (!(Test-LinkedState 241) -and (Test-LinkedState 242) -and [IO.File]::ReadAllText($todo) -ceq '保存前' -and !(Get-ChildItem "$project/*.tmp")) 'replacement failure preserves draft and removes temporary file'
}finally{$blocked.Dispose()}
Assert-Check ((Test-LinkedState 241) -and [IO.File]::ReadAllText($todo) -ceq $original) 'retry writes the same draft after unlock'
[IO.File]::WriteAllText($todo,'移走前')
[void](Invoke-WorkspaceTest 248)
[void](Invoke-WorkspaceTest 240)
[IO.File]::Move($todo,"$project/missing.md")
Assert-Check (!(Test-LinkedState 241) -and (Test-LinkedState 242) -and !(Test-Path $todo)) 'missing original is not recreated'
[void](Invoke-WorkspaceTest 247)
Assert-Check ((Click-WorkspaceId 883) -and [IO.File]::ReadAllText("$dir/copy.md") -ceq $original) 'a draft can be copied after the original disappears'
[IO.File]::Move("$project/missing.md",$todo)
Assert-Check (Test-LinkedState 241) 'recovered original accepts retry'
Set-FileDecision 'cancel'
