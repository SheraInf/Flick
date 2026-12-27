$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class FlickWindows {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr prev,string cls,string name);
 [DllImport("user32.dll")]public static extern int GetWindowThreadProcessId(IntPtr hwnd,out int id);
 [DllImport("user32.dll")]public static extern bool IsWindowVisible(IntPtr hwnd);
 [DllImport("user32.dll")]public static extern bool PostMessageW(IntPtr hwnd,int message,IntPtr w,IntPtr l);
 public static IntPtr Owned(string title,int pid){
   int id;IntPtr h=IntPtr.Zero;
   while((h=FindWindowEx(IntPtr.Zero,h,null,title))!=IntPtr.Zero){GetWindowThreadProcessId(h,out id);if(id==pid)return h;}
   return IntPtr.Zero;
 }
}
'@
$p=Start-Process -FilePath (Resolve-Path dist/Rust/Flick.exe) -ArgumentList '--check-ui' -WorkingDirectory $pwd -WindowStyle Hidden -PassThru
$until=[DateTime]::Now.AddSeconds(18)
do {
  $root=[FlickWindows]::Owned('Flick',$p.Id)
  $tray=[FlickWindows]::Owned('Flick Wheel',$p.Id)
  Start-Sleep -Milliseconds 30
} until (($root -ne 0 -and $tray -ne 0 -and [FlickWindows]::IsWindowVisible($root)) -or $p.HasExited -or [DateTime]::Now -gt $until)
if ($root -eq 0 -or $tray -eq 0 -or $p.HasExited){throw "Test window unavailable"}
if (![FlickWindows]::PostMessageW($root,16,0,0)){throw 'WM_CLOSE failed'}
$until=[DateTime]::Now.AddSeconds(2)
while ([FlickWindows]::IsWindowVisible($root) -and [DateTime]::Now -lt $until) {Start-Sleep -Milliseconds 10}
$hidden=![FlickWindows]::IsWindowVisible($root) -and !$p.HasExited
if (![FlickWindows]::PostMessageW($tray,0x8021,1,0x202)){throw 'Tray event failed'}
$until=[DateTime]::Now.AddSeconds(2)
while (![FlickWindows]::IsWindowVisible($root) -and [DateTime]::Now -lt $until){Start-Sleep -Milliseconds 10}
$restored=[FlickWindows]::IsWindowVisible($root)
"Close to tray: $hidden, tray restore: $restored"
if ($p.WaitForExit(15000)){"Check UI exit $($p.ExitCode)"}else{throw "Test PID $($p.Id) still active"}
if (!$hidden -or !$restored -or $p.ExitCode){throw 'Restore check failed'}
