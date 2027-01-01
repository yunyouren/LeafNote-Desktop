param([ValidateSet('smoke','showcase','desktoplab','perf','soak','windowperf','saving','renderlab','editorlab','previewlab','centerperf')]$Mode='smoke',
      [ValidateRange(1,86400)][int]$Seconds=60,
      [ValidateSet('gdi','dw','dw2')][string]$Engine='gdi',
      [ValidateSet('photo','solid','mixed')][string]$SoakStyle='mixed',
      [ValidateRange(1,3600)][int]$IntervalSeconds=10,
      [string]$Work="$PSScriptRoot/../target/qa",
      [ValidateRange(1,50)][int[]]$NoteCount=@(20))
$ErrorActionPreference='Stop'
if($Mode -eq 'soak' -and ($IntervalSeconds -gt $Seconds -or
        @($NoteCount | Sort-Object -Unique).Count -ne $NoteCount.Count)){
    throw 'Soak requires at least one repaint and distinct note counts'
}
if($Mode -ne 'soak' -and $Seconds -gt 3600){throw 'Only soak accepts more than 3600 seconds'}
$src=Resolve-Path "$PSScriptRoot/.."
$id=[guid]::NewGuid().ToString('N')
$run=(New-Item -ItemType Directory -Path "$Work/$id" -Force).FullName
$class="LeafNote.QA.$id"
Write-Host "QA $run"
function Edit-Stage($file,$from,$to){
    $s=Get-Content "$run/$file" -Raw -Encoding utf8
    if($s.Split([string[]]@($from),[StringSplitOptions]::None).Length -ne 2){throw "Check QA anchor $from"}
    $s.Replace($from,$to)|Set-Content "$run/$file" -Encoding utf8NoBOM
}
Copy-Item "$src/src","$src/Cargo.toml","$src/Cargo.lock","$src/Studio.cs","$src/GlobalSettings.cs" $run -Recurse
$layouts='leafnote-theme-creator/assets/layouts'
New-Item -ItemType Directory "$run/leafnote-theme-creator/assets"|Out-Null
Copy-Item "$src/$layouts" "$run/$layouts" -Recurse
Edit-Stage src/platform/windows.rs 'LeafNote.Desktop.2' $class
Edit-Stage src/app.rs 'LeafNote.Main.2' $class
Edit-Stage src/popup.rs 'LeafNote.Popover.6' "$class.Pop"
Edit-Stage Studio.cs 'Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)' 'Environment.GetEnvironmentVariable("LEAF_QA_ROOT")'
Edit-Stage src/main.rs 'fn main() {' ('fn main() { if std::env::var("LEAF_QA").as_deref()!=Ok("'+$id+'"){return;}')
if($Mode -in 'desktoplab','previewlab'){
    . "$PSScriptRoot/desktop-stage.ps1"
}else{
# The remaining modes park all test windows outside the virtual screen.
Edit-Stage src/platform/windows.rs 'ShowWindow(h, SW_SHOW);' 'ShowWindow(h, SW_SHOWNOACTIVATE);'
Edit-Stage src/platform/windows.rs '        SetForegroundWindow(h);' '        let _=h;'
Edit-Stage src/platform/windows.rs '30..=38|140' '30..=38|140|143|150|170..=174|400..=445|47'
Edit-Stage src/platform/windows.rs 'STUDIO => return exchange' 'WM_APP if w==500=>{popup::layouts(h);return 0;} STUDIO => return exchange'
Edit-Stage src/platform/windows.rs 'WM_APP if matches!(w, 1 | 4 | 5 | 7)' 'WM_APP if w==510=>return handles().last().copied().unwrap_or(nil()) as isize, WM_APP if w==502=>return PENDING.get() as isize, WM_APP if w==501=>return handles().len() as isize, WM_APP if matches!(w, 1 | 4 | 5 | 7)'
Edit-Stage src/app.rs 'if migrate {' 'std::fs::write(PathBuf::from(std::env::var_os("LEAF_QA_ROOT").unwrap()).join(format!("ready-{}",std::process::id())),b"ok").unwrap();if migrate {'
if($Mode -in 'soak','renderlab'){
    Edit-Stage src/platform/windows.rs 'WM_APP if w==510' 'WM_APP if w>=600 && w<650=>return handles().get(w-600).copied().unwrap_or(nil()) as isize, WM_APP if w==510'
}
if($Mode -eq 'centerperf'){
    Edit-Stage src/theme/studio.rs 'fn active(h:' 'pub(crate) fn active(h:'
    Edit-Stage src/platform/windows.rs 'STUDIO => return exchange' 'WM_APP if w==523=>return theme::active(h).unwrap_or(0) as isize, STUDIO => return exchange'
    Edit-Stage Studio.cs 'class Studio:Form {' 'class Studio:Form { protected override bool ShowWithoutActivation{get{return true;}}'
    Edit-Stage Studio.cs ' Disposed+=(a,b)=>{if(picture.Image' ((Get-Content "$PSScriptRoot/centerperf.cs" -Raw) + ' Disposed+=(a,b)=>{if(picture.Image')
    Edit-Stage Studio.cs 'MessageBox.Show(ex.Message,"轻笺 · 设置中心");' 'File.WriteAllText(Path.Combine(DataRoot(),"center-error"),ex.ToString());'
}
if($Mode -eq 'showcase'){
    Edit-Stage src/theme/frame.rs 'let mut pos = POINT::default();' 'fs::write(path().with_file_name("outline.bin"),std::slice::from_raw_parts(p.as_ptr().cast::<u8>(),p.len()*4)).unwrap(); let mut pos = POINT::default();'
    Edit-Stage src/theme/editor.rs 'pub(super) unsafe fn draw_editor(' 'pub(crate) unsafe fn draw_editor('
    Edit-Stage src/theme.rs 'let blend = BLENDFUNCTION {' 'let mut data=Vec::from(w.to_le_bytes());data.extend(ht.to_le_bytes());for value in p.iter(){data.extend(value.to_le_bytes());}fs::write(path().with_file_name("reading.bin"),data).unwrap();let blend = BLENDFUNCTION {'
    Edit-Stage src/popup.rs 'BitBlt(dc, 0, 0, w, r.bottom, md, 0, 0, SRCCOPY);' 'qa_capture(md,w,r.bottom,p.search,"popup.bin"); BitBlt(dc, 0, 0, w, r.bottom, md, 0, 0, SRCCOPY);'
    Add-Content "$run/src/popup.rs" -Value (Get-Content "$PSScriptRoot/showcase.rs" -Raw)
}
if($Mode -in 'smoke','showcase'){
    Edit-Stage src/theme/studio.rs 'unsafe fn process(h:' 'pub(crate) unsafe fn process(h:'
    Edit-Stage src/platform/windows.rs 'STUDIO => return exchange' 'WM_APP if w==522=>{let mut data=vec![0;65536];let s=theme::process(h,0,&mut data).unwrap();data[s as usize]=0;return theme::process(h,l as usize,&mut data).unwrap_or(0);} STUDIO => return exchange'
    # The helper is compiled from this isolated copy only.
    Edit-Stage Studio.cs 'class Studio:Form {' 'class Studio:Form { protected override bool ShowWithoutActivation{get{return true;}}'
    Edit-Stage Studio.cs ' Disposed+=(a,b)=>{if(picture.Image' ((Get-Content "$PSScriptRoot/centerlab.cs" -Raw) + ' Disposed+=(a,b)=>{if(picture.Image')
    Edit-Stage Studio.cs 'MessageBox.Show(ex.Message,"轻笺 · 设置中心");' 'File.WriteAllText(Path.Combine(DataRoot(),"center-error"),ex.ToString());'
    # Only in the isolated copy. Real system pickers and decisions are exercised
    # on a separate desktop, while smoke supplies deterministic answers.
    Edit-Stage src/theme/files/decision.rs 'let data = template(name(path), conflict);' 'if std::env::var_os("LEAF_QA").is_some(){let answer=fs::read_to_string(crate::path().with_file_name("decision")).unwrap_or_default();return match answer.trim(){"merge"=>MERGE,"overwrite"=>REPLACE,"discard"=>DISCARD,"changed-again"=>{fs::write(path,"第二次外部更新").unwrap();REPLACE},_=>IDCANCEL};} let data=template(name(path),conflict);'
    Edit-Stage src/theme/files.rs 'let Some(path) = super::pick_file(' 'let Some(path) = Some(crate::path().with_file_name("copy.md")).or_else(||super::pick_file('
    Edit-Stage src/theme/files.rs '            w!("md"),' '            w!("md"),)'
    # Simulate registration without reserving system keys in unattended tests.
    Edit-Stage src/hotkeys.rs 'RegisterHotKey, UnregisterHotKey,' ''
    Add-Content "$run/src/hotkeys.rs" -Value '#[allow(non_snake_case)] fn RegisterHotKey(_:HWND,_:i32,_:u32,key:u32)->i32{(key!=88)as i32} #[allow(non_snake_case)] fn UnregisterHotKey(_:HWND,_:i32)->i32{1} pub unsafe fn check(h: HWND)->bool {let k=Key::parse("Ctrl+Alt+N").unwrap();change(h,0,k).is_ok() && change(h,1,k).is_err() && change(h,0,Key::parse("Ctrl+Alt+X").unwrap()).is_err() && hint(0)=="Ctrl+Alt+N" && change(h,1,Key::parse("Ctrl+Alt+H").unwrap()).is_ok() && change(h,2,Key::parse("Ctrl+Alt+F").unwrap()).is_ok() && change(h,3,Key::parse("Ctrl+Alt+G").unwrap()).is_ok()}'
    Add-Content "$run/src/popup.rs" -Value @'
pub unsafe fn workspace_test(op:isize)->isize {
    use workspace::Change::*;
    let a=handles();
    match op {
        0=>return a[0] as isize,
        1=>return workspace::apply(Move(a[0],"实验".into())).is_ok() as isize,
        2=>return workspace::apply(Rename("实验".into(),"论文".into())).is_ok() as isize,
        3=>return workspace::apply(Switch(Some("论文".into()))).is_ok() as isize,
        4=>{let p=current().unwrap();SetWindowTextW(p.search,w!("论文"));return current().unwrap().items[0].hint.starts_with("匹配 1 /") as isize;}
        6=>{
            let Some(p)=current() else{return 0};
            let _scale=display::window(p.h);
            let width=rect(p.h).right;
            let mut y=px(8);
            let rows:Vec<_>=p.items.iter().map(|row|{
                let mid=y+row.height()/2;
                y+=row.height();
                serde_json::json!({"id":row.id,"y":mid,"name":row.name,"hint":row.hint,
                    "icon":row.icon,"tone":row.tone,"enabled":p.enabled(row.id)})
            }).collect();
            let tabs:Vec<_>=filter_tabs(width,p.groups.len(),p.group_filter).into_iter()
                .map(|(l,r,i)|serde_json::json!({"x":(l+r)/2,"index":i as isize})).collect();
            let menu=serde_json::json!({"page":p.page,"owner":p.owner as isize,"offset":p.offset,
                "tabs":tabs,"filter":p.group_filter,"groups":p.groups,"matches":p.targets.len(),"selected":p.selected,
                "x":px(60),"nextX":width-px(30),"statusX":width-px(55),"rows":rows});
            std::fs::write(path().with_file_name("workspace-menu.json"),menu.to_string()).unwrap();
            return p.h as isize;
        }
        100..=149=>return a.get((op-100) as usize).copied().unwrap_or(nil()) as isize,
        230..=249=>{
            let h=a[0];
            let _scale=display::window(h);
            let dir=path().with_file_name("项目");
            match op{
                230=>files::attach(h,vec![dir]),
                231=>return files::text(h).contains("合成任务") as isize,
                232=>return files::text(h).contains("合成完成") as isize,
                233=>return files::text(h).contains("外部更新") as isize,
                234=>return files::title(h).starts_with("未读取") as isize,
                235=>files::cycle(h,true),
                236=>return (!files::active(h) && contents(with(h,|v|v.edit))=="原便签") as isize,
                237=>return archive_ui::export(&path().with_file_name("分享.json"),&snapshot()).is_ok() as isize,
                238=>open(h,0,POINT{x:0,y:0}),
                240=>{
                    if !files::begin_edit(h){return 0;}
                    SetWindowTextW(with(h,|v|v.edit),wide("合成任务 · 已编辑").as_ptr());
                    return (snapshot()[0].text=="原便签" && files::editing(h)) as isize;
                }
                241=>{
                    theme::edit(h,false);
                    return (!files::editing(h) && contents(with(h,|v|v.edit))=="原便签" && snapshot()[0].text=="原便签") as isize;
                }
                242=>return (files::editing(h) && files::title(h).contains("TODO.md") && contents(with(h,|v|v.edit))=="合成任务 · 已编辑" && snapshot()[0].text=="原便签") as isize,
                243=>return (files::editing(h) && files::status(h).0=="编辑中" && !files::title(h).contains("只读")) as isize,
                244=>return (files::editing(h) && files::status(h).0=="未保存") as isize,
                245=>return (files::locked(h) && !files::begin_edit(h) && !files::editing(h)) as isize,
                246=>return (files::editing(h) && files::save_copy(h,&dir.join("TODO.md")).is_err()) as isize,
                247=>{menu(h);return files::editing(h) as isize;},
                248=>{files::command(h,872);return 1;},
                249=>return (!files::editing(h) && files::title(h).contains("TODO.md") && contents(with(h,|v|v.edit))=="原便签") as isize,
                _=>return files::active(h) as isize
            }
            return 1;
        }
        222..=225=>{
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardState,SetKeyboardState};
            let Some(p)=current() else{return 0};
            let mut state=[0u8;256];
            if GetKeyboardState(state.as_mut_ptr())==0{return 0;}
            let mut staged=state;
            staged[17]=if op>=224{128}else{0};
            staged[16]=if op==225{128}else{0};
            if SetKeyboardState(staged.as_ptr())==0{return 0;}
            let msg=MSG{hwnd:p.search,message:WM_KEYDOWN,wParam:match op{222=>27,223=>40,_=>9},..zeroed()};
            let ok=keys(&msg);
            SetKeyboardState(state.as_ptr());
            return ok as isize;
        }
        221=>{
            let Some(p)=current() else{return 0};
            // Release real capture on its owning thread so Windows sends WM_CAPTURECHANGED.
            return (GetCapture()==p.h && ReleaseCapture()!=0) as isize;
        }
        200..=220=>{
            let Some(p)=current() else{return 0};
            let key=match op {200..=209=>0x30+op-200,210..=219=>0x60+op-210,_=>0x5d};
            let msg=MSG{hwnd:p.h,message:WM_KEYDOWN,wParam:key as usize,..zeroed()};
            return keys(&msg) as isize;
        }
        _=>{}
    }
    let Some(p)=current() else{return -1};
    let _scale=display::window(p.h);
    let mut y=px(8);
    for row in &p.items {
        if row.id==op as i32 || (op==5 && row.name=="论文") {
            let x=if p.page==MANAGER && row.id==920{rect(p.h).right-px(55)}else{px(60)};
            SendMessageW(p.h,WM_LBUTTONUP,0,(((y+row.height()/2)<<16)|x) as isize);
            return 1;
        }
        y+=row.height();
    }
    0
}
'@
    if($Mode -eq 'showcase'){
        Edit-Stage src/popup.rs '100..=149=>return' '250..=255=>return qa_showcase(a[0],op),100..=149=>return'
    }
    Edit-Stage src/platform/windows.rs 'WM_APP if w==510' 'WM_APP if w==530=>return popup::workspace_test(l), WM_APP if w==510'
    Edit-Stage src/platform/windows.rs 'WM_APP if w==510' 'WM_APP if w==520=>return hotkeys::check(h) as isize, WM_APP if w==510'
    Edit-Stage src/platform/windows.rs 'if id == 4 { SW_RESTORE }' 'if id == 4 { SW_SHOWNOACTIVATE }'
    Edit-Stage src/popup.rs 'pt.x.min(a.right - w).max(a.left),' '-20000,'
    Edit-Stage src/popup.rs 'pt.y.min(a.bottom - height).max(a.top),' '-20000,'
    Edit-Stage src/popup.rs '    ShowWindow(h, SW_SHOW);' '    ShowWindow(h, SW_SHOWNOACTIVATE);'
    Edit-Stage src/popup.rs '    SetFocus(if page == MANAGER { search } else { h });' '    let _=search;'
    $popupSource="$run/src/popup.rs"
    (Get-Content $popupSource -Raw).Replace('SetForegroundWindow(h);','let _=h;') | Set-Content $popupSource -Encoding utf8NoBOM
    # Exercise real workspace prompts without placing or activating them on the user's desktop.
    Edit-Stage src/theme.rs '    let d = CreateWindowExW(' '    let _=(x,y); let (x,y)=(-20000,-20000); let d = CreateWindowExW('
    Edit-Stage src/theme.rs '    ShowWindow(d, SW_SHOW);' '    ShowWindow(d, SW_SHOWNOACTIVATE);'
    Edit-Stage src/theme.rs '    SetFocus(input);' '    let _=input;'
    Edit-Stage src/theme.rs '        SetForegroundWindow(h);' '        let _=h;'
    # Exercise the actual handlers with deterministic menu/file choices in the isolated build.
    Edit-Stage src/platform/windows.rs 'WM_APP if w==510' 'WM_APP if (910..=913).contains(&w)=>{action(h,w as i32);return 0;} WM_APP if w==510'
    Edit-Stage src/platform/windows.rs '30..=38|140|143' '25|30..=38|140|143'
    Edit-Stage src/archive_ui.rs 'let mut start = 0;' 'if count>0{return Some(0)} let mut start = 0;'
    Edit-Stage src/archive_ui.rs 'let Some(file) = pick_file(' 'let Some(file) = Some(path().with_extension("leafnotes")).or_else(||pick_file('
    Edit-Stage src/archive_ui.rs 'w!("leafnotes"),' 'w!("leafnotes")),'

    Edit-Stage src/autosave.rs 'let ok = storage::save(&file, &notes).is_ok();' 'if std::env::var("LEAF_SLOW_SAVE").as_deref()==Ok("1"){std::thread::sleep(std::time::Duration::from_millis(600));} let ok = storage::save(&file, &notes).is_ok();'
}
if($Mode -eq 'saving'){
    Edit-Stage src/autosave.rs 'pub unsafe fn request() {' 'pub static MICROS:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);pub unsafe fn request() {let started=std::time::Instant::now();'
    Edit-Stage src/autosave.rs 'let ok = storage::save(&file, &notes).is_ok();' 'let ok=storage::save(&file,&notes).is_ok();MICROS.store(started.elapsed().as_micros() as usize,std::sync::atomic::Ordering::Relaxed);'
    Edit-Stage src/platform/windows.rs 'WM_APP if w==502' 'WM_APP if w==503=>return autosave::MICROS.load(std::sync::atomic::Ordering::Relaxed) as isize, WM_APP if w==502'
}
# No modal warnings or foreground activation in unattended desktop tests.
Edit-Stage src/app.rs 'MessageBoxW(nil(), wide(s).as_ptr(), w!("轻笺"), MB_ICONWARNING);' 'let _=fs::write(path().with_file_name("warning.txt"),s);'
Edit-Stage src/main.rs 'fn recovery_choice(question: &str, has_alternative: bool) -> storage::Choice {' 'fn recovery_choice(_: &str,_:bool)->storage::Choice{let _=fs::write(path().with_file_name(format!("asked-{}",std::process::id())),b"asked");match std::env::var("LEAF_ANSWER").as_deref(){Ok("6")=>storage::Choice::Restore,Ok("keep")=>storage::Choice::Keep,_=>storage::Choice::Cancel}} #[cfg(any())] fn unused_recovery(question: &str, has_alternative: bool) -> storage::Choice {'
Edit-Stage src/platform/windows.rs 'WS_EX_TOOLWINDOW | WS_EX_LAYERED,' '{n.x=-20000;n.y=-20000;WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE},'
# Keep the test parking position even if Windows broadcasts a monitor change.
Edit-Stage src/display.rs 'let area = work_area(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST));' 'let area = if r.left < -15000 && r.top < -15000 { None } else { work_area(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) };'
Edit-Stage Studio.cs 'if(f.WindowState==FormWindowState.Minimized||f.IsDisposed)return false;' 'if(f.WindowState==FormWindowState.Minimized||f.IsDisposed||f.Left < -15000)return false;'
Edit-Stage Studio.cs 'MaximizeBox=false;StartPosition=FormStartPosition.CenterScreen;' 'MaximizeBox=false;StartPosition=FormStartPosition.Manual;Location=new Point(-20000,-20000);'
Edit-Stage Studio.cs 'Text="资源中心";StartPosition=FormStartPosition.CenterScreen;' 'Text="资源中心";StartPosition=FormStartPosition.Manual;Location=new Point(-20000,-20000);'
Edit-Stage src/platform/windows.rs 'unsafe fn tray() {' 'unsafe fn tray(){} #[allow(dead_code)] unsafe fn unused_tray(){'
Edit-Stage src/theme.rs 'SetFocus(e);' 'let _=e;'
Edit-Stage src/theme/editor.rs 'SetFocus(e);' 'let _=e;'
Edit-Stage src/theme/editor.rs 'SetForegroundWindow(h);' 'let _=h;'
Edit-Stage src/theme/editor.rs 'SetFocus(t);' 'let _=t;'

if($Mode -eq 'editorlab'){
    Edit-Stage src/theme.rs 'impl ResizeImage {' 'impl ResizeImage {pub fn bytes(&self)->usize{self.pixels.len()*4}'
    Copy-Item "$PSScriptRoot/text-lab/editor.rs" "$run/src/theme/editorlab.rs"
    Edit-Stage src/theme.rs 'let blend = BLENDFUNCTION {' 'editorlab::reading(w,ht,p);let blend = BLENDFUNCTION {'
    Edit-Stage src/theme.rs 'mod layers;' 'mod layers;pub(crate) mod editorlab;'
    Edit-Stage src/platform/windows.rs 'WM_APP if w==500' 'WM_APP if w==516=>return input::finish_key(h,with(h,|v|v.edit),l==1,l==2,if l==3 {1<<30} else {0}) as isize, WM_APP if w==514=>return theme::editorlab::visual_matrix(h), WM_APP if w==513=>return with(h,|v|v.source.as_ref().map_or(0,|s|s.bytes() as isize)), WM_APP if w==512=>return theme::editorlab::geometry(h), WM_APP if w==511=>return theme::editorlab::transition(h), WM_APP if w==508=>return input::composing(with(h, |v| v.edit)) as isize, WM_APP if w==509=>return theme::editorlab::scale(h,l as i32), WM_APP if w==507=>return theme::editorlab::capture(h), WM_APP if w==500'
}
if($Mode -eq 'renderlab' -or $Engine -ne 'gdi'){
    . "$PSScriptRoot/text-lab/stage.ps1"
}
}
$target=Join-Path (Split-Path $run) "cache-$Mode-$Engine"
cargo build --manifest-path "$run/Cargo.toml" --release --locked --target-dir $target
if($LASTEXITCODE){throw 'QA build failed'}
Copy-Item "$target/release/LeafNote.exe","$src/assets" $run -Recurse
if($Mode -ne 'soak'){
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /codepage:65001 /target:winexe /optimize+ /r:System.Web.Extensions.dll /r:System.IO.Compression.dll "/resource:$src\gallery.json,gallery.json" "/out:$run\外观设置.exe" "$run\Studio.cs" "$run\GlobalSettings.cs"
    if($LASTEXITCODE){throw 'QA Studio build failed'}
}
if($Mode -eq 'desktoplab'){
    python -B -X utf8 "$PSScriptRoot/desktoplab.py" $run $id
}elseif($Mode -eq 'soak'){
    if($NoteCount.Count -gt 1){
        ConvertTo-Json -InputObject $NoteCount | Set-Content "$run/soak-matrix.json"
    }
    foreach($count in $NoteCount){
        $scenario=$run
        if($NoteCount.Count -gt 1){
            $scenario=(New-Item -ItemType Directory "$run/$count/$id").FullName
            Copy-Item "$run/LeafNote.exe","$run/assets","$run/Cargo.toml" $scenario -Recurse
        }
        pwsh -NoProfile -File "$PSScriptRoot/soak.ps1" $scenario $id $Seconds $IntervalSeconds $SoakStyle $count $Engine
        if($LASTEXITCODE){throw "Soak failed with $count notes"}
    }
    python -X utf8 -B "$PSScriptRoot/soak-summary.py" $run
}else{
    pwsh -NoProfile -File "$PSScriptRoot/$Mode.ps1" $run $id $Seconds $Engine
}
if($LASTEXITCODE){throw "$Mode failed"}

if($Mode -eq 'perf'){
    python -X utf8 -B "$PSScriptRoot/summary.py" $run
    if($LASTEXITCODE){throw 'Incomplete samples'}
}
