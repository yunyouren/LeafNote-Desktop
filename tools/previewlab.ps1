param($root,$id)
. "$PSScriptRoot/common.ps1"
$note=@{x=50;y=80;width=[int](420*$zoom);height=[int](360*$zoom);text="# 阅读计划`n- [ ] 整理笔记`n**重点**  复习第一章";top=$false;fold=$false;color=0;alpha=255;font=16;title='阅读计划';markdown=$true;style=@{kind=0;bg=0xfff9ef;ink=0x262334;size=16;face='Microsoft YaHei UI';heading_color=@(0x49309a,0x49309a,0x49309a,0x49309a,0x49309a,0x49309a)}}
ConvertTo-Json -InputObject @($note) -Depth 6|Set-Content $file -Encoding utf8NoBOM
python -B -X utf8 "$PSScriptRoot/desktoplab.py" $root $id --preview
if($LASTEXITCODE){throw 'Native split preview failed'}
if((Get-FileHash "$dir/preview-before.bin").Hash -eq (Get-FileHash "$dir/preview-live.bin").Hash){throw 'Live frame did not update'}
Write-Host 'PASS Markdown preview layout, edit, selection, independent wheel, small window, toggle, edit reentry, and section exclusion'
