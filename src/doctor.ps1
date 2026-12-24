$ErrorActionPreference='Stop'
$me=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
function Test-Private($path){
 try{
  $item=Get-Item -LiteralPath $path -Force
  if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){return $false}
  $acl=Get-Acl -LiteralPath $path
  if($acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -ne $me){return $false}
  $rules=$acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])
  $extra=@($rules | Where-Object {$_.AccessControlType -eq 'Allow' -and $_.IdentityReference.Value -notin $me,'S-1-3-4','S-1-5-18','S-1-5-32-544'})
  if($extra.Count -and $env:KL_FIX -eq '1'){
   if(!($rules | Where-Object {$_.IdentityReference.Value -in $me,'S-1-3-4' -and $_.AccessControlType -eq 'Allow' -and ($_.FileSystemRights -band [Security.AccessControl.FileSystemRights]::FullControl) -eq [Security.AccessControl.FileSystemRights]::FullControl})){return $false}
   $acl.SetAccessRuleProtection($true,$true)
   foreach($rule in $acl.GetAccessRules($true,$false,[Security.Principal.SecurityIdentifier])){
    if($rule.AccessControlType -eq 'Allow' -and $rule.IdentityReference.Value -in $extra.IdentityReference){$acl.RemoveAccessRuleSpecific($rule)}
   }
   Set-Acl -LiteralPath $path -AclObject $acl
   'tightened'
   $env:KL_FIX='0'
   $ok=Test-Private $path
   $env:KL_FIX='1'
   return $ok
  }
  return ($rules.Count -gt 0 -and !$extra.Count)
 }catch{return $false}
}
if($env:KL_PART -eq 'files'){
$dir=Test-Private $env:KL_PROFILE
if($dir -contains $true){'private'}
# A plain -contains would call the boolean true equal to any word.
if(@($dir|Where-Object{$_ -is [string]}) -contains 'tightened'){'fixed-directory'}
foreach($key in 'identity.key','history.key','state.sqlite'){
 $result=Test-Private (Join-Path $env:KL_PROFILE $key)
 if($result -contains $true){$key}
 if(@($result|Where-Object{$_ -is [string]}) -contains 'tightened'){"fixed-$key"}
}
exit}
if($env:KL_PART -eq 'orca'){
try{
 $cmd=Get-Command orca -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
 if(!$cmd){'absent';exit}
 $status=(& $cmd.Source status --environment local 2>$null | Out-String)
 $code=$LASTEXITCODE
 $flags=Get-CimInstance Win32_Process -Filter "Name='orca.exe'" | Where-Object {$_.CommandLine -match '\bserve\b'} | ForEach-Object {$_.CommandLine}
 $detail="$status $flags"
 if($detail -match '--allow-public|(?:--bind|--host|--listen|bind|listen|listening)[ =:"]+(?:https?://)?(?!127\.0\.0\.1\b|localhost\b|\[?::1\]?)[\w\[\*]|0\.0\.0\.0:'){'public'}
 elseif($code -eq 0 -and $status.Trim()){'local'}
}catch{}
exit}
try{
 if(!(Test-Path "$env:SystemRoot\System32\wsl.exe")){'absent';exit}
 $v=(& "$env:SystemRoot\System32\wsl.exe" --list --verbose 2>$null | Out-String).Replace([string][char]0,'')
 if($LASTEXITCODE -eq 0 -and $v -match '(?m)\s2\s*$'){'wsl2'}else{'absent'}
}catch{}
