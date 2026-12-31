$ErrorActionPreference='Stop'
if(!$id -or (Split-Path $root -Leaf) -ne $id){throw 'Bad QA root'}
$env:LEAF_QA=$id
$env:APPDATA=$env:LOCALAPPDATA=$env:LEAF_QA_ROOT=$root
$dir=New-Item -ItemType Directory "$root/LeafNote2"
$file="$dir/notes.json"
$exe="$root/LeafNote.exe"
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class LeafWin {
[DllImport("user32.dll")] public static extern int GetGuiResources(IntPtr h,int flags);
[DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h,out int pid);
[DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr x);
[DllImport("user32.dll")] public static extern int GetDpiForSystem();
[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string t);
[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h,int m,int w,int l);
[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h,int m,int w,string l);
[DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h,int c);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int ht,int flags);
}
"@
$c="LeafNote.QA.$id"
[void][LeafWin]::SetThreadDpiAwarenessContext([IntPtr](-2))
$zoom=[LeafWin]::GetDpiForSystem()/96
Write-Host $zoom
