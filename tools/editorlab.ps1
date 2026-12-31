param($root,$id)
. "$PSScriptRoot/common.ps1"
$fonts=[ordered]@{ui='Microsoft YaHei UI';medium='Microsoft YaHei UI';restart='Microsoft YaHei UI';reset='Microsoft YaHei UI';custom='DengXian'}
$fonts.transition=$fonts.ui
$fonts.heading=$fonts.ui
$fonts.toolbar=$fonts.ui
$fonts.mark=$fonts.ui
$fonts.tasks=$fonts.ui
$fonts.wrapped=$fonts.ui
$fonts.dark=$fonts.ui
$fonts.darkDpi=$fonts.ui
0..3|ForEach-Object {$fonts["photo$_"]=$fonts.ui}
foreach($key in $fonts.Keys){
 foreach($size in 13,16,18){
    if($key -in 'transition','heading','toolbar','mark','tasks','wrapped','dark','darkDpi' -and $size -ne 16){continue}
    if($key -like 'photo*' -and $size -ne 16){continue}
    $case="$key-$size"
    $note=@{x=50;y=80;width=480;height=274;text="核对实验图表，记录每一条结论。
细节 / 文字 / 2026 · 12.24
窗口边缘和斜线是否自然？
阅读中文 Aa 123，保持清晰。";top=$true;fold=$false;color=0;alpha=255;font=$size;title='编辑对照';style=@{kind=0;bg=16775918;ink=2764086;size=$size;face=$fonts[$key]}}
    if($key -like 'photo*'){
        $note.style.kind=4
        $note.style.image="$root/assets/sea.jpg"
        $note.style.fit=[int]$key.Substring(5)
    }
    if($key -in 'dark','darkDpi'){
        $note.style.bg=0x20243b
        $note.style.ink=0xf5f5fa
    }
    if($key -eq 'transition'){
        $note.width=[int](384*$zoom)
        $note.height=[int](220*$zoom)
        $note.style+=@{opacity=84;layout=2;cover_height=64;depth=2}
        $note.text=(1..24|ForEach-Object {"第 $_ 行 · 核对位置"}) -join "`n"
    }
    if($key -eq 'heading'){
        $note.markdown=$true
        $note.text='## 甲乙丙丁戊己庚'
        $note.style.heading_size=@(0,36,0,0,0,0)
    }
    if($key -eq 'wrapped'){
        $note.text='长段落位置核对，中文自动换行。' * 80
        $note.width=[int](384*$zoom)
        $note.height=[int](220*$zoom)
    }
    if($key -in 'mark','tasks'){
        $note.width=[int](384*$zoom)
        $note.height=[int](220*$zoom)
        if($key -eq 'mark'){
            $note.title=''
            $note.markdown=$true
            $note.text="# 📚" + "`r`n上一行`r`n**正文定位**"
        }else{
            $note.todo=$true
            $note.text="☐ 一`r`n`r`n☑ 第二项`r`n" + ((1..24|ForEach-Object {"☐ 任务 $_"}) -join "`r`n")
        }
    }
    if($key -eq 'toolbar'){
        $note.markdown=$true
        $note.width=[int](384*$zoom)
        $note.height=[int](220*$zoom)
    }
    if($key -in 'restart','reset'){
        Copy-Item "$root/medium-$size.json" $file -Force
    }else{
        ConvertTo-Json -InputObject @($note) -Depth 6|Set-Content $file -Encoding utf8NoBOM
    }
    $p=Start-Process $exe -WindowStyle Hidden -PassThru
    try{
        $wait=[Diagnostics.Stopwatch]::StartNew()
        while(![IO.File]::Exists("$root/ready-$($p.Id)")){
            if($p.HasExited -or $wait.Elapsed.TotalSeconds -gt 10){throw 'QA startup failed'}
            Start-Sleep -Milliseconds 15
        }
        $win=[LeafWin]::FindWindow($c,'LeafNoteHost')
        $h=[LeafWin]::FindWindow($c,'轻笺')
        $owner=0
        [void][LeafWin]::GetWindowThreadProcessId($h,[ref]$owner)
        if($owner -ne $p.Id){throw 'Wrong QA instance'}
        if($key -in 'medium','reset'){[void][LeafWin]::SendMessage($h,32768,143,0)}
        $e=[LeafWin]::GetWindow($h,5)
        if($key -like 'photo*'){
            $before=(Get-FileHash "$dir/reading.bin").Hash
            [void][LeafWin]::SendMessage($h,561,0,0)
            foreach($width in 510,530,480){
                if(![LeafWin]::SetWindowPos($h,[IntPtr]::Zero,0,0,$width,274,22)){throw 'Resize'}
            }
            $bytes=[LeafWin]::SendMessage($h,32768,513,0).ToInt32()
            if($bytes -gt 4194304 -or ($bytes -gt 0) -ne ($key -ne 'photo3')){throw "Unexpected preview bytes $bytes"}
            Copy-Item "$dir/reading.bin" "$root/$key-drag.bin"
            [void][LeafWin]::SendMessage($h,562,0,0)
            if([LeafWin]::SendMessage($h,32768,513,0).ToInt32()){throw 'Retained preview'}
            if($before -ne (Get-FileHash "$dir/reading.bin").Hash){throw "Final pixels changed $key"}
            Copy-Item "$dir/reading.bin" "$root/$key-final.bin"
        }
        if($key -in 'mark','toolbar'){
            Copy-Item "$dir/reading.bin" "$root/$case-before.bin"
        }
        if($key -eq 'darkDpi' -or $case -eq 'ui-16'){
            $result=[LeafWin]::SendMessage($h,32768,512,0).ToInt32()
            if($result -ne 1){throw "Fold, resize or DPI check $result"}
            if($case -eq 'ui-16'){Write-Host "PASS folded window geometry"}
        }
        if($key -eq 'transition'){
            [void][LeafWin]::SendMessage($h,514,0,[int](30*$zoom)+65536*[int](114*$zoom))
            $result=[LeafWin]::SendMessage($h,32768,511,0).ToInt32()
            if($result -ne 1){throw "Editing transition $result"}
        }elseif($key -eq 'heading'){
            foreach($dpi in 96,120,144,168,192){
                if([LeafWin]::SendMessage($h,32768,509,$dpi).ToInt32() -ne $dpi){throw "Heading scale $dpi"}
                # Reading text starts at 16 DIP. Three 36 DIP Chinese characters follow the hidden Markdown prefix.
                $point=[int](124*$dpi/96)+65536*[int](54*$dpi/96)
                [void][LeafWin]::SendMessage($h,514,0,$point)
                $pos=[LeafWin]::SendMessage($e,176,0,0).ToInt32() -band 65535
                if($pos -ne 6){throw "Heading caret at $dpi DPI expected 6, got $pos"}
                if($dpi -ne 192){[void][LeafWin]::SendMessage($h,6,0,0)}
            }
        }elseif($key -eq 'wrapped'){
            $point=[int](36*$zoom)+65536*[int](54*$zoom)
            [void][LeafWin]::SendMessage($h,514,0,$point)
            [void][LeafWin]::SendMessage($e,182,0,12)
            $first=[LeafWin]::SendMessage($e,206,0,0).ToInt32()
            [void][LeafWin]::SendMessage($h,6,0,0)
            [void][LeafWin]::SendMessage($h,514,0,$point)
            $again=[LeafWin]::SendMessage($e,206,0,0).ToInt32()
            if($first -lt 8 -or $again -ne $first){throw "Wrapped viewport $first -> $again"}
        }elseif($key -in 'mark','tasks'){
            $x=if($key -eq 'mark'){24}else{51}
            $point=[int]($x*$zoom)+65536*[int](83*$zoom)
            [void][LeafWin]::SendMessage($h,514,0,$point)
            $pos=[LeafWin]::SendMessage($e,176,0,0).ToInt32() -band 65535
            if($key -eq 'mark' -and ($pos -lt 11 -or $pos -gt 13)){throw "Markdown caret $pos"}
            if($key -eq 'tasks'){
                if($pos -lt 7 -or $pos -gt 9){throw "Checklist caret $pos"}
                [void][LeafWin]::SendMessage($e,182,0,8)
                $first=[LeafWin]::SendMessage($e,206,0,0).ToInt32()
                [void][LeafWin]::SendMessage($h,6,0,0)
                [void][LeafWin]::SendMessage($h,514,0,$point)
                $again=[LeafWin]::SendMessage($e,206,0,0).ToInt32()
                if($first -lt 5 -or $again -ne $first){throw "Checklist viewport $first -> $again"}
            }
        }else{
            [void][LeafWin]::SendMessage($h,514,0,100+65536*120)
        }
        if([LeafWin]::SendMessage($h,32768,507,0).ToInt32() -ne 1){throw 'No editor'}
        if($case -eq 'ui-16'){
            $sel=[LeafWin]::SendMessage($e,176,0,0).ToInt32()
            $pos=$sel -band 65535
            if($zoom -eq 1.25 -and ($pos -lt 39 -or $pos -gt 51)){throw "Expected third line, got $pos"}
            if(!$pos -or $pos -ne ($sel -shr 16)){throw 'Click placement'}
            [void][LeafWin]::SendMessage($e,269,0,0)
            if(![LeafWin]::SendMessage($h,32768,508,0).ToInt32()){throw 'Composition start'}
            if([LeafWin]::SendMessage($h,32768,516,0).ToInt32() -or ![LeafWin]::IsWindowVisible($e)){throw 'IME interrupted'}
            [void][LeafWin]::SendMessage($e,270,0,0)
            if([LeafWin]::SendMessage($h,32768,508,0).ToInt32()){throw 'Composition end'}
        }
        if($key -eq 'transition'){
            $coverBefore=(Get-FileHash "$dir/editor.bin").Hash
            [void][LeafWin]::SendMessage($win,32768,5,0)
            if([LeafWin]::IsWindowVisible($h)){throw 'Editing hide failed'}
            [void][LeafWin]::SendMessage($win,32768,4,0)
            if(![LeafWin]::IsWindowVisible($h)){throw 'Editing restore failed'}
            if([LeafWin]::SendMessage($h,32768,507,0).ToInt32() -ne 1){throw 'Editor lost on restore'}
            if($coverBefore -ne (Get-FileHash "$dir/editor.bin").Hash){throw 'Editor pixels changed across hide and show'}
            Write-Host 'PASS editing cover retained identical pixels across hide and show'
        }
        Copy-Item "$dir/editor.bin" "$root/$case.bin"
        if($key -eq 'darkDpi' -and (Get-FileHash "$root/dark-16.bin").Hash -ne (Get-FileHash "$root/$case.bin").Hash){
            throw 'Dark editor pixels changed after returning to the initial DPI'
        }
        $observed=(Get-Content "$dir/font.txt" -Raw).Split(',')[0]
        if($key -in 'medium','restart' -and $observed -ne 'Noto Sans SC Medium'){throw 'Cannot verify medium font on this system'}
        if($key -eq 'reset' -and $observed -ne $fonts[$key]){throw 'Font reset failed'}
        if($key -in 'restart','reset'){
            $ref=if($key -eq 'restart'){'medium'}else{'ui'}
            if((Get-FileHash "$root/$ref-$size.bin").Hash -ne (Get-FileHash "$root/$case.bin").Hash){throw 'Pixel mismatch'}
        }
        "$case,$(Get-Content "$dir/font.txt" -Raw),$($zoom*96)" |Add-Content "$root/fonts.csv"
        [void][LeafWin]::SendMessage($e,177,2,6)
        if([LeafWin]::SendMessage($e,176,0,0).ToInt32() -ne 393218){throw 'Selection'}
        if($case -eq 'ui-16'){
            foreach($dpi in 96,144,168,192,120){
                if([LeafWin]::SendMessage($h,32768,509,$dpi).ToInt32() -ne $dpi){throw "Scale $dpi"}
                if([LeafWin]::SendMessage($e,176,0,0).ToInt32() -ne 393218){throw "Selection at $dpi"}
            }
        }
        [void][LeafWin]::SendMessage($e,194,1,'替换')
        if([LeafWin]::SendMessage($e,176,0,0).ToInt32() -ne 262148){throw 'Caret'}
        if($case -eq 'transition-16'){
            foreach($dpi in 144,120){
                if([LeafWin]::SendMessage($h,32768,509,$dpi).ToInt32() -ne $dpi){throw 'Edited scale'}
            }
        }
        if(![LeafWin]::SendMessage($e,199,0,0)){throw 'Undo'}
        if($case -eq 'transition-16'){
            if(![LeafWin]::SendMessage($e,1108,0,0)){throw 'Redo after DPI change'}
            if(![LeafWin]::SendMessage($e,199,0,0)){throw 'Undo after DPI redo'}
            # A new edit must still be recorded after the formatting guard exits.
            [void][LeafWin]::SendMessage($e,177,0,0)
            [void][LeafWin]::SendMessage($e,194,1,'新')
            if(![LeafWin]::SendMessage($e,199,0,0)){throw 'Undo recording not resumed'}
        }
        if($key -eq 'toolbar'){
            [void][LeafWin]::SendMessage($e,177,2,6)
            $button=[int](22*$zoom)+65536*[int](201*$zoom)
            [void][LeafWin]::SendMessage($h,513,0,$button)
            [void][LeafWin]::SendMessage($h,514,0,($button+[int](36*$zoom)))
            if([LeafWin]::SendMessage($e,176,0,0).ToInt32() -ne 393218){throw 'Drag off changed selection'}
            [void][LeafWin]::SendMessage($h,512,0,$button)
            [void][LeafWin]::SendMessage($h,513,0,$button)
            [void][LeafWin]::SendMessage($h,514,0,$button)
            if([LeafWin]::SendMessage($e,176,0,0).ToInt32() -ne (4+8*65536)){throw 'Bold selection'}
            if(![LeafWin]::SendMessage($e,199,0,0).ToInt32()){throw 'Undo bold'}
            if(![LeafWin]::SendMessage($e,1108,0,0).ToInt32()){throw 'Redo bold'}
            if(![LeafWin]::SendMessage($e,199,0,0).ToInt32()){throw 'Undo after redo'}
            [void][LeafWin]::SendMessage($h,514,0,[int](348*$zoom)+65536*[int](18*$zoom))
            if([LeafWin]::IsWindowVisible($e)){throw 'Done did not close the editor'}
        }
        if($key -in 'mark','toolbar'){
            if([LeafWin]::IsWindowVisible($e)){[void][LeafWin]::SendMessage($h,6,0,0)}
            Copy-Item "$dir/reading.bin" "$root/$case-after.bin"
            if((Get-FileHash "$root/$case-before.bin").Hash -ne (Get-FileHash "$root/$case-after.bin").Hash){throw "$case changed reading pixels"}
        }
        if($case -in 'ui-16','heading-16'){
            foreach($modifier in 1,2,3){
                [void][LeafWin]::SendMessage($h,32768,516,$modifier)
                if(![LeafWin]::IsWindowVisible($e)){throw 'Modifier or repeat closed editor'}
            }
            if(![LeafWin]::SendMessage($h,32768,516,0).ToInt32() -or [LeafWin]::IsWindowVisible($e)){throw 'Finish key failed'}
            Write-Host "PASS $case Ctrl+Enter handler"
        }
        if($case -in 'ui-16','mark-16','dark-16','transition-16'){
            if([LeafWin]::IsWindowVisible($e)){[void][LeafWin]::SendMessage($h,6,0,0)}
            $result=[LeafWin]::SendMessage($h,32768,514,0).ToInt32()
            if($result -ne 1){throw "Visual matrix $case failed at checkpoint $result"}
            Move-Item "$dir/visual" "$root/visual-$case"
            Write-Host "PASS $case visual matrix at 96, 120, 144, 168 and 192 DPI"
        }
        [void][LeafWin]::SendMessage($win,32768,7,0)
        if(!$p.WaitForExit(4000) -or $p.ExitCode){throw 'Exit'}
        $saved=(Get-Content $file -Raw|ConvertFrom-Json)[0]
        if(-not [string]::Equals($saved.text,$note.text,[StringComparison]::Ordinal)){throw 'Roundtrip'}
        if($saved.style.face -ne $fonts[$key] -or [bool]$saved.smooth_edit -ne ($key -in 'medium','restart')){throw 'Font setting changed'}
        if($key -eq 'medium'){Copy-Item $file "$root/$case.json"}
        Write-Host "PASS $case"
    }finally{if(!$p.HasExited){$p.Kill()}}
 }
}
