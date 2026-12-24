# Looks into finished programs for what only the builder's PC knows: the account name, the user folder, the folder of the
# sources and, where the maintainer keeps such a list, private names. One line per finding, none when clean.
function Find-InProgram([string[]]$programs){
 $words=@($env:USERNAME,$HOME,"$PWD",$env:COMPUTERNAME)
 $list="$PSScriptRoot\..\..\owner\private-words.txt"
 if(Test-Path -LiteralPath $list -PathType Leaf){$words+=Get-Content -LiteralPath $list -Encoding UTF8|ForEach-Object{$_.Trim()}|Where-Object{$_ -and !$_.StartsWith('#')}}
 # Shorter words turn up in compressed bytes by chance.
 $words=@($words|Where-Object{$_ -and $_.Length -ge 5}|Sort-Object -Unique)
 $latin=[Text.Encoding]::GetEncoding(28591)
 $forms=foreach($w in $words){foreach($v in @($w,$w.Replace('\','/'))|Sort-Object -Unique){
  [pscustomobject]@{word=$w;raw=$latin.GetString([Text.Encoding]::UTF8.GetBytes($v))}
  [pscustomobject]@{word=$w;raw=$latin.GetString([Text.Encoding]::Unicode.GetBytes($v))}
 }}
 foreach($p in $programs){
  $text=$latin.GetString([IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $p).Path))
  foreach($f in $forms){
   $at=$text.IndexOf($f.raw,[StringComparison]::OrdinalIgnoreCase)
   if($at -ge 0){
    $near=$text.Substring([Math]::Max(0,$at-40),[Math]::Min(120,$text.Length-[Math]::Max(0,$at-40))) -replace '[^\x20-\x7e]','.'
    "$(Split-Path $p -Leaf): $($f.word): $near"
   }
  }
 }
}
