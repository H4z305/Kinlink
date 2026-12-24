# Builds the app and runs its unit tests. Temporary profiles, this PC only. -Page adds the connection screens in Chrome.
param([switch]$Page)
$ErrorActionPreference='Stop'
Push-Location "$PSScriptRoot\.."
$oldPath=$env:Path;$env:Path="$HOME\.cargo\bin;$env:Path"
function Step([scriptblock]$run,$what){
 $ErrorActionPreference='Continue'
 & $run
 if($LASTEXITCODE){throw "$what failed"}
 Write-Host "OK $what"
}
try{
 # The window build expects the sandbox image beside it only when it is packaged, so nothing is downloaded here.
 Step {cargo build --locked -p kinlink-core -p kinlink -p fake-orca} 'build'
 Step {cargo test --locked -p kinlink-core -p kinlink-notifier -p kinlink-onboard --lib --bins --tests -- --test-threads=4} 'unit tests'
 if($Page){
  if(!(Test-Path desktop\node_modules)){Step {npm.cmd ci --prefix desktop --ignore-scripts} 'page test tools'}
  Step {node desktop/reach-ui.cjs} 'connection screens'
 }
}finally{$env:Path=$oldPath;Pop-Location}
