<#
Measures what Kinlink costs on a PC, on disposable profiles that never touch the real one.

  tools\measure-memory.ps1                  every state, 3 copies side by side, about 14 minutes
  tools\measure-memory.ps1 -TrayMinutes 0   without the 10 minutes in the tray
  tools\measure-memory.ps1 -Gate            open, tray and reopening against the limits, under 2 minutes

The whole process tree is counted: Kinlink and the WebView2 processes it started, found by parent PID.
  ram       private memory held right now, the figure Task Manager shows
  reserved  private memory in total, in RAM or in the page file
Each copy has one paired friend, a small shelf and a finished setup. The friend's daemon is a separate
process and is not counted. Raw numbers of every sample go to -Out as JSON. docs/memory.md explains them.
#>
param(
 [string]$Exe='',
 # kl.exe and kinlinkd.exe of a debug build prepare the profiles; they are not measured.
 [string]$Tools='',
 [int]$Runs=3,
 [int]$TraySeconds=60,
 [double]$TrayMinutes=10,
 [int]$OpenSeconds=20,
 [int]$Reopens=5,
 [switch]$SkipBusy,
 [string]$Out='',
 [string]$Label='',
 [switch]$Gate,
 # Limits for -Gate, in MB and ms, against the median. docs/memory.md has the results they come from.
 [int]$MaxOpenRam=130,
 [int]$MaxTrayRam=50,
 [int]$MaxTrayReserved=380,
 [int]$MaxReopenMs=500
)
$ErrorActionPreference='Stop'
$app=Split-Path -Parent $PSScriptRoot
if(!$Tools){$Tools=Join-Path $app 'target\debug'}
if(!$Exe){$Exe=Join-Path $app 'target\release\kinlink.exe'}
$Exe=(Resolve-Path $Exe).Path;$Tools=(Resolve-Path $Tools).Path
if(!$Out){$Out=Join-Path $app 'target\memory.json'}
if($Gate){$SkipBusy=$true;$TrayMinutes=0;$TraySeconds=20;$OpenSeconds=10;$Reopens=2}

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class KlProbe
{
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, int m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);

    public static IntPtr Find(int pid)
    {
        IntPtr hit = IntPtr.Zero;
        EnumWindows((h, l) =>
        {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p != pid) return true;
            var s = new StringBuilder(64); GetWindowText(h, s, 64);
            if (s.ToString() == "Kinlink") { hit = h; return false; }
            return true;
        }, IntPtr.Zero);
        return hit;
    }
    public static bool OnScreen(IntPtr h) { return IsWindowVisible(h) && !IsIconic(h); }
    public static void Close(IntPtr h) { PostMessage(h, 0x0010, IntPtr.Zero, IntPtr.Zero); }

    // True once the page has drawn something: over 1% of a sample grid differs from the most common colour.
    public static bool Painted(IntPtr h)
    {
        RECT r; if (!GetWindowRect(h, out r)) return false;
        int w = r.R - r.L, ht = r.B - r.T;
        if (w < 100 || ht < 100) return false;
        using (var bmp = new Bitmap(w, ht, PixelFormat.Format32bppArgb))
        {
            using (var g = Graphics.FromImage(bmp))
            {
                var dc = g.GetHdc();
                bool ok = PrintWindow(h, dc, 2);
                g.ReleaseHdc(dc);
                if (!ok) return false;
            }
            var d = bmp.LockBits(new Rectangle(0, 0, w, ht), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var px = new int[w * ht];
            Marshal.Copy(d.Scan0, px, 0, px.Length);
            bmp.UnlockBits(d);
            var seen = new Dictionary<int, int>(); int n = 0, top = 0;
            // Below the title bar, which Windows draws before the page has anything.
            for (int y = 60; y < ht - 8; y += 3)
                for (int x = 8; x < w - 8; x += 3)
                {
                    int c = px[y * w + x] & 0xF0F0F0, k; seen.TryGetValue(c, out k); seen[c] = ++k;
                    if (k > top) top = k; n++;
                }
            return n - top > n / 100;
        }
    }
    // From the start of the second process, as Elauncher or a second click would do it.
    // Returns ms until the window is on screen and ms until its page is drawn (-1 = never within 15 s).
    public static double[] Reopen(IntPtr h, ProcessStartInfo second)
    {
        double shown = -1, drawn = -1;
        var sw = Stopwatch.StartNew();
        using (var p = Process.Start(second))
            while (sw.ElapsedMilliseconds < 15000)
            {
                if (shown < 0 && OnScreen(h)) shown = sw.Elapsed.TotalMilliseconds;
                if (shown >= 0 && Painted(h)) { drawn = sw.Elapsed.TotalMilliseconds; break; }
                Thread.Sleep(1);
            }
        return new[] { shown, drawn };
    }
}
'@

function Get-Tree([int]$RootPid){
 $all=@(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name,CreationDate)
 $first=$all|Where-Object{$_.ProcessId -eq $RootPid}
 if(!$first){return @()}
 $tree=New-Object System.Collections.ArrayList
 [void]$tree.Add($first)
 for($i=0;$i -lt $tree.Count;$i++){
  $parent=$tree[$i]
  # A PID can be reused, so a child must be younger than its parent.
  $all|Where-Object{$_.ParentProcessId -eq $parent.ProcessId -and $_.ProcessId -ne $parent.ProcessId -and $_.CreationDate -ge $parent.CreationDate}|ForEach-Object{[void]$tree.Add($_)}
 }
 $tree
}
function Read-Tree([int]$RootPid){
 $tree=@(Get-Tree $RootPid)
 $filter=($tree|ForEach-Object{"IDProcess=$($_.ProcessId)"}) -join ' OR '
 $perf=@{}
 Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter $filter|ForEach-Object{$perf[[int]$_.IDProcess]=$_}
 $procs=foreach($p in $tree){
  $m=$perf[[int]$p.ProcessId]
  if($m){[pscustomobject]@{id=[int]$p.ProcessId;name=$p.Name -replace '\.exe$','';ram=[math]::Round($m.WorkingSetPrivate/1MB,1);reserved=[math]::Round($m.PrivateBytes/1MB,1);cpuMs=[math]::Round(($m.PercentPrivilegedTime+$m.PercentUserTime)/10000)}}
 }
 [pscustomobject]@{ram=[math]::Round(($procs|Measure-Object ram -Sum).Sum,1);reserved=[math]::Round(($procs|Measure-Object reserved -Sum).Sum,1);processes=@($procs)}
}
function Get-Median($values){
 $s=@($values|Sort-Object)
 if(!$s.Count){return $null}
 $m=[int][math]::Floor($s.Count/2)
 if($s.Count%2){return $s[$m]}
 [math]::Round(($s[$m-1]+$s[$m])/2,1)
}
# Runs one expression in the page. The connection closes again, so it is not measured.
function Invoke-Page([int]$Port,[string]$Js){
 $page=(Invoke-RestMethod "http://127.0.0.1:$Port/json/list" -TimeoutSec 5)|Where-Object{$_.url -like 'http*://tauri.localhost/*'}|Select-Object -First 1
 if(!$page){throw 'The Kinlink page is not open'}
 $ws=New-Object Net.WebSockets.ClientWebSocket;$none=[Threading.CancellationToken]::None
 try{
  $ws.ConnectAsync([uri]$page.webSocketDebuggerUrl,$none).Wait()
  $body=@{id=1;method='Runtime.evaluate';params=@{expression=$Js;returnByValue=$true;awaitPromise=$true}}|ConvertTo-Json -Depth 5 -Compress
  $bytes=[Text.Encoding]::UTF8.GetBytes($body)
  $ws.SendAsync([ArraySegment[byte]]::new($bytes),'Text',$true,$none).Wait()
  $buf=New-Object byte[] 65536;$text=New-Object Text.StringBuilder
  do{$r=$ws.ReceiveAsync([ArraySegment[byte]]::new($buf),$none).Result;[void]$text.Append([Text.Encoding]::UTF8.GetString($buf,0,$r.Count))}until($r.EndOfMessage)
  ($text.ToString()|ConvertFrom-Json).result.result.value
 }finally{$ws.Dispose()}
}
function Wait-For([scriptblock]$Test,[int]$Seconds,[string]$What){
 $sw=[Diagnostics.Stopwatch]::StartNew()
 while($sw.Elapsed.TotalSeconds -lt $Seconds){try{if(& $Test){return}}catch{};Start-Sleep -Milliseconds 250}
 throw "Timed out after $Seconds s waiting for: $What"
}
# One owner command to a debug daemon, as the test suites do it.
function Send-Kl([string]$ProfileDir,[string[]]$Words){
 $old=$OutputEncoding;$OutputEncoding=New-Object Text.UTF8Encoding $false
 try{$raw=ConvertTo-Json -InputObject $Words -Compress|& "$Tools\kl.exe" --home $ProfileDir --stdin}finally{$OutputEncoding=$old}
 if($LASTEXITCODE){throw "kl $($Words[0])"}
 $raw|ConvertFrom-Json
}
function New-Info([string]$File,[string]$Arguments,[hashtable]$Env){
 $i=New-Object Diagnostics.ProcessStartInfo $File,$Arguments
 $i.UseShellExecute=$false;$i.CreateNoWindow=$true
 foreach($k in $Env.Keys){$i.EnvironmentVariables[$k]=$Env[$k]}
 $i
}
function Start-Copy([int]$Run){
 $work=Join-Path ([IO.Path]::GetTempPath()) ('kl-mem-'+[Guid]::NewGuid().ToString('N').Substring(0,8))
 $mine="$work\Roaming\Kinlink";$friend="$work\friend"
 New-Item -ItemType Directory -Force "$work\Roaming"|Out-Null
 $c=[pscustomobject]@{run=$Run;work=$work;friend=$friend;port=0;helpers=(New-Object System.Collections.ArrayList);process=$null;second=$null;hwnd=[IntPtr]::Zero;cpu=@{}}
 [void]$copies.Add($c)
 foreach($h in $mine,$friend){
  [void](Send-Kl $h 'init')
  [void]$c.helpers.Add([Diagnostics.Process]::Start((New-Info "$Tools\kinlinkd.exe" "--home `"$h`" --dev-owner" @{})))
  Wait-For {Send-Kl $h 'status' 2>$null} 20 'a daemon'
 }
 $reply=Send-Kl $friend 'redeem',(Send-Kl $mine 'invite').invite
 $got=Send-Kl $mine 'redeem',$reply.response
 $sas=(Send-Kl $friend 'reveal',$got.receipt).sas
 [void](Send-Kl $mine 'accept',$got.sas,'Sam');[void](Send-Kl $friend 'accept',$sas,'Noura')
 foreach($n in 1..12){[void](Send-Kl $mine 'shelf','add',"guide-$n",'listing','friend',"Trail guide $n")}
 # The window runs the owner's daemon itself.
 $d=$c.helpers[0];$d.Kill();$d.WaitForExit()
 [IO.File]::WriteAllText("$mine\wizard.json",'{"v":2,"status":"done","step":0,"answers":{"experience":"some"}}')
 $l=New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback),0;$l.Start();$c.port=$l.LocalEndpoint.Port;$l.Stop()
 $env=@{APPDATA="$work\Roaming";WEBVIEW2_USER_DATA_FOLDER="$work\wv";WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=$($c.port)"}
 $c.process=[Diagnostics.Process]::Start((New-Info $Exe '' $env))
 $c.second=New-Info $Exe '--open friends' $env
 Wait-For {Invoke-Page $c.port "!!(profile&&profile.id&&document.querySelector('#page > *')&&!document.body.hasAttribute('aria-busy'))"} 60 'the first page'
 $c.hwnd=[KlProbe]::Find($c.process.Id)
 if($c.hwnd -eq [IntPtr]::Zero){throw 'Kinlink window not found'}
}
function Stop-Copy($Copy){
 # Only this copy's own processes, by PID.
 if($Copy.process){foreach($p in @(Get-Tree $Copy.process.Id)){Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue};[void]$Copy.process.WaitForExit(5000)}
 foreach($h in $Copy.helpers){if(!$h.HasExited){$h.Kill();[void]$h.WaitForExit(5000)}}
 for($i=0;$i -lt 12 -and (Test-Path $Copy.work);$i++){Start-Sleep -Milliseconds 300;Remove-Item $Copy.work -Recurse -Force -ErrorAction SilentlyContinue}
}
function Add-Sample([string]$State,[switch]$Quiet){
 foreach($c in $copies){
  $now=Read-Tree $c.process.Id
  # Per process, so a helper that has exited never counts as negative time.
  $cpu=0;foreach($p in $now.processes){$cpu+=[math]::Max(0,$p.cpuMs-[double]$c.cpu[$p.id])}
  $c.cpu=@{};foreach($p in $now.processes){$c.cpu[$p.id]=$p.cpuMs}
  if($Quiet){continue}
  [void]$samples.Add([pscustomobject]@{run=$c.run;state=$State;ram=$now.ram;reserved=$now.reserved;cpuMs=$cpu;processes=@($now.processes|Select-Object name,ram,reserved)})
  Write-Host ("  run {0}  {1,-12} RAM {2,7:N1} MB   reserved {3,7:N1} MB   CPU {4,6:N0} ms   {5} processes" -f $c.run,$State,$now.ram,$now.reserved,$cpu,$now.processes.Count)
 }
}
# One copy at a time, so the timings do not disturb each other.
function Add-Open([string]$After){
 foreach($c in $copies){
  $t=[KlProbe]::Reopen($c.hwnd,$c.second)
  [void]$opens.Add([pscustomobject]@{run=$c.run;after=$After;visibleMs=[math]::Round($t[0]);drawnMs=[math]::Round($t[1])})
  Write-Host ("  run {0}  reopened after {1,-12} on screen {2,5:N0} ms   drawn {3,5:N0} ms" -f $c.run,$After,$t[0],$t[1])
 }
}
function Hide-Windows{
 foreach($c in $copies){[KlProbe]::Close($c.hwnd)}
 foreach($c in $copies){Wait-For {![KlProbe]::OnScreen($c.hwnd)} 5 'the window to hide in the tray'}
}

$samples=New-Object System.Collections.ArrayList;$opens=New-Object System.Collections.ArrayList;$copies=New-Object System.Collections.ArrayList
try{
 # The copies go through the states side by side, so the long waits are shared.
 for($r=1;$r -le $Runs;$r++){Start-Copy $r}
 Add-Sample 'opened'
 Start-Sleep -Seconds $OpenSeconds
 Add-Sample 'open'
 if(!$SkipBusy){
  # Busy: every page in turn, three rounds, with a ping to the friend at each step.
  foreach($c in $copies){[void](Invoke-Page $c.port "(async()=>{window.__rounds=0;for(let n=0;n<3;n++){for(const i of NAV){rpc('ping','Sam').catch(()=>{});await show(i).catch(()=>{});await new Promise(r=>setTimeout(r,150))}window.__rounds++}})(),1")}
  $peak=@{}
  for($i=0;$i -lt 40;$i++){
   $busy=$false
   foreach($c in $copies){
    $m=Read-Tree $c.process.Id;if(!$peak[$c.run] -or $m.ram -gt $peak[$c.run].ram){$peak[$c.run]=$m}
    if((Invoke-Page $c.port 'window.__rounds') -lt 3){$busy=$true}
   }
   if(!$busy){break}
  }
  foreach($c in $copies){$m=$peak[$c.run];[void]$samples.Add([pscustomobject]@{run=$c.run;state='busy';ram=$m.ram;reserved=$m.reserved;cpuMs=0;processes=@($m.processes|Select-Object name,ram,reserved)});Write-Host ("  run {0}  {1,-12} RAM {2,7:N1} MB   reserved {3,7:N1} MB   (highest sample)" -f $c.run,'busy',$m.ram,$m.reserved)}
  foreach($c in $copies){[void](Invoke-Page $c.port 'show(2).then(()=>1)')}
 }
 for($i=0;$i -lt $Reopens;$i++){Hide-Windows;Start-Sleep -Seconds 2;Add-Open 'a moment';Start-Sleep -Milliseconds 900}
 Hide-Windows
 Add-Sample '' -Quiet
 Start-Sleep -Seconds $TraySeconds
 Add-Sample 'tray'
 if($TrayMinutes -gt 0){Start-Sleep -Seconds ([int][math]::Max(0,60*$TrayMinutes-$TraySeconds));Add-Sample "tray-$($TrayMinutes)min"}
 Add-Open 'the tray wait'
 Start-Sleep -Seconds 5
 Add-Sample 'reopened'
}finally{foreach($c in $copies){Stop-Copy $c}}

$medians=@($samples|Group-Object state|ForEach-Object{[pscustomobject]@{state=$_.Name;ram=Get-Median $_.Group.ram;reserved=Get-Median $_.Group.reserved;cpuMs=Get-Median $_.Group.cpuMs}})
$openMedians=@($opens|Group-Object after|ForEach-Object{[pscustomobject]@{after=$_.Name;visibleMs=Get-Median $_.Group.visibleMs;drawnMs=Get-Median $_.Group.drawnMs}})
New-Item -ItemType Directory -Force (Split-Path $Out)|Out-Null
$report=[ordered]@{label=$Label;runs=$Runs;memoryGb=[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1GB);medians=$medians;reopen=$openMedians;samples=@($samples);opens=@($opens)}
[IO.File]::WriteAllText($Out,($report|ConvertTo-Json -Depth 6),(New-Object Text.UTF8Encoding $false))
Write-Host "  medians of $Runs run(s):"
$medians|ForEach-Object{Write-Host ("    {0,-12} RAM {1,7:N1} MB   reserved {2,7:N1} MB   CPU {3,6:N0} ms" -f $_.state,$_.ram,$_.reserved,$_.cpuMs)}
$openMedians|ForEach-Object{Write-Host ("    reopened after {0,-14} on screen {1,5:N0} ms   drawn {2,5:N0} ms" -f $_.after,$_.visibleMs,$_.drawnMs)}
Write-Host "  raw numbers: $Out"
if($Gate){
 $over=0
 foreach($check in @(
  @('RAM while open',($medians|Where-Object state -eq 'open').ram,$MaxOpenRam,'MB'),
  @('RAM in the tray',($medians|Where-Object state -eq 'tray').ram,$MaxTrayRam,'MB'),
  @('Reserved in the tray',($medians|Where-Object state -eq 'tray').reserved,$MaxTrayReserved,'MB'),
  @('Reopened and drawn',($openMedians|Where-Object after -eq 'the tray wait').drawnMs,$MaxReopenMs,'ms'))){
  $bad=!$check[1] -or $check[1] -le 0 -or $check[1] -gt $check[2]      # nothing measured is a failure too
  if($bad){$over++}
  Write-Host ("{0} {1}: {2:N0} {3}, limit {4} {3}" -f $(if($bad){'FAIL'}else{'PASS'}),$check[0],$check[1],$check[3],$check[2])
 }
 if($over){exit 1}
}
