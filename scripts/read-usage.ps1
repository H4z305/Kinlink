# One-shot owner-side adapter. The daemon and MCP server never invoke this.
[CmdletBinding(DefaultParameterSetName='StatusLine')]
param(
 [Parameter(Mandatory)][string]$ProfileDir,
 [Parameter(Mandatory,ParameterSetName='AppServer')][string]$CodexExe,
 [Parameter(Mandatory,ParameterSetName='StatusLine')][ValidateSet('claude','codex')][string]$FromStdin
)
$ErrorActionPreference='Stop'
function Read-Reply($process,$id){
 $timer=[Diagnostics.Stopwatch]::StartNew()
 while($timer.ElapsedMilliseconds -lt 10000){
  $line=$process.StandardOutput.ReadLineAsync()
  if(!$line.Wait([math]::Max(1,[int](10000-$timer.ElapsedMilliseconds))) -or $null -eq $line.Result){break}
  $message=$line.Result | ConvertFrom-Json
  if($message.id -eq $id){
   if($message.error){throw 'Provider rejected request'}
   return $message
  }
 }
 throw 'No app-server reply'
}
function Read-CodexStatus {
 if(![IO.Path]::IsPathRooted($CodexExe) -or !(Test-Path -LiteralPath $CodexExe -PathType Leaf)){throw 'Specify absolute codex.exe path'}
 $p=[Diagnostics.Process]::new()
 $p.StartInfo.FileName=$CodexExe
 $p.StartInfo.Arguments='app-server'
 $p.StartInfo.UseShellExecute=$false
 $p.StartInfo.CreateNoWindow=$true
 $p.StartInfo.RedirectStandardInput=$true
 $p.StartInfo.RedirectStandardOutput=$true
 $p.StartInfo.RedirectStandardError=$true
 try{
  if(!$p.Start()){throw 'Cannot start app-server'}
  $started=$true; $p.BeginErrorReadLine()
  $p.StandardInput.WriteLine('{"method":"initialize","id":1,"params":{"clientInfo":{"name":"kinlink","version":"0.1.0"}}}')
  $null=Read-Reply $p 1
  $p.StandardInput.WriteLine('{"method":"initialized"}')
  $p.StandardInput.WriteLine('{"method":"account/rateLimits/read","id":2,"params":{}}')
  return Read-Reply $p 2
 }finally{
  if($started -and !$p.HasExited){$p.StandardInput.Close();if(!$p.WaitForExit(1000)){$p.Kill()}}
  $p.Dispose()
 }
}
if($CodexExe){$provider='codex';$data=Read-CodexStatus}
else{$provider=$FromStdin;$data=[Console]::ReadLine() | ConvertFrom-Json}
$sample=@{observed_at=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()}
if($provider -eq 'codex'){
 $source=$data.result.rateLimits
 $windows=@('primary','secondary')
 $keys=@('usedPercent','windowDurationMins','resetsAt')
 $limits=@{}
 $sample.result=@{rateLimits=$limits}
}else{
 $source=$data.rate_limits
 $windows=@('five_hour','seven_day')
 $keys=@('used_percentage','resets_at')
 $limits=@{}
 $sample.rate_limits=$limits
}
foreach($window in $windows){
 $limits[$window]=@{}
 foreach($key in $keys){
  $value=$source.$window.$key
  if($value -is [int] -or $value -is [long] -or $value -is [double]){$limits[$window][$key]=$value}
 }
}
$sample | ConvertTo-Json -Depth 8 -Compress | Set-Content -LiteralPath (Join-Path $ProfileDir "usage-$provider.json") -Encoding ascii
