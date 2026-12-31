# Only patch the QA copy, leaving the shipped renderer and settings untouched.
$vs=Get-ChildItem 'C:/Program Files*/Microsoft Visual Studio/*/*/Common7/Tools/VsDevCmd.bat'|Select-Object -First 1
if(!$vs){throw 'MSVC not found'}
Copy-Item "$PSScriptRoot/bridge.cpp" $run
Push-Location $run
try{
    cmd.exe /d /c "call `"$($vs.FullName)`" -arch=x64 >nul && cl /nologo /LD /utf-8 /O2 /EHsc /std:c++17 bridge.cpp user32.lib gdi32.lib d2d1.lib dwrite.lib"
    if($LASTEXITCODE){throw 'Bridge build failed'}
}finally{Pop-Location}
'fn main(){println!("cargo:rustc-link-search=native={}",env!("CARGO_MANIFEST_DIR"));}'|Set-Content "$run/build.rs"
$hooks=@"
#[link(name="bridge")]
extern "C" {
    fn draw_run(dc:HDC,x:i32,y:i32,text:*const u16,len:i32,w:i32,h:i32,scale:i32);
    fn finish_runs(p:*mut u32,w:i32,h:i32);
}
thread_local! {
    static SIZE_QA: Cell<(i32,i32)> = const { Cell::new((0,0)) };
    static CAPTURE_QA: Cell<bool> = const { Cell::new(false) };
    static SCALE_QA: Cell<i32> = Cell::new(match std::env::var("LEAF_ENGINE").as_deref(){
        Ok("dw")=>1,Ok("dw2")=>2,_=>0
    });
}
pub unsafe fn lab_render(h:HWND,capture:bool)->isize {
    CAPTURE_QA.set(capture);
    render(h);
    CAPTURE_QA.set(false);
    if with(h,|v|v.failed){-1}else{SCALE_QA.get() as isize}
}
unsafe fn lab_text(dc:HDC,x:i32,y:i32,text:*const u16,len:i32) {
    let (w,h)=SIZE_QA.get();
    if SCALE_QA.get()==0 || w==0 {TextOutW(dc,x,y,text,len);}
    else {draw_run(dc,x,y,text,len,w,h,SCALE_QA.get());}
}
"@
Add-Content "$run/src/theme.rs" $hooks
Edit-Stage src/theme/markdown.rs 'TextOutW(' 'super::lab_text('
Edit-Stage src/theme.rs 'let mask = mask_surface(w, ht);' 'let mask=mask_surface(w,ht);SIZE_QA.set(if mask.is_some(){(w,ht)}else{(0,0)});'
Edit-Stage src/theme.rs 'resolve_mask(data, pitch, w as usize, p);' 'resolve_mask(data,pitch,w as usize,p);finish_runs(p.as_mut_ptr(),w,ht);'
Edit-Stage src/theme.rs 'let result = UpdateLayeredWindow(' 'if CAPTURE_QA.get(){fs::write(path().with_file_name("qa.bgra"),std::slice::from_raw_parts(p.as_ptr().cast::<u8>(),p.len()*4)).unwrap();}let result = UpdateLayeredWindow('
Edit-Stage src/main.rs 'WM_APP if w==500' 'WM_APP if w==504||w==505=>return lab_render(h,w==505), WM_APP if w==500'
