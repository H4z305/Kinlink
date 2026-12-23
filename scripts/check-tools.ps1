# Preflight for the release gate: compares this PC's build tools with the versions the app is pinned to, before
# hours of tests run. Reads versions only and installs nothing. Every failure says what to do about it.
# -Only runs some of the checks: go,python,rust,node
param([ValidateSet('go','python','rust','node')][string[]]$Only=@('go','python','rust','node'))
$ErrorActionPreference='Continue'
$app=(Resolve-Path "$PSScriptRoot\..").Path
$oldPath=$env:Path
$oldGo=$env:GOTOOLCHAIN
$env:Path="$HOME\.cargo\bin;$env:Path"
$bad=0
function Tool($ok,$name,$todo){
 if($ok){Write-Output "PASS tool $name"}else{$script:bad++;Write-Output "FAIL tool $name";Write-Output "     What to do: $todo"}
}
Push-Location $app
try{
 if($Only -contains 'go'){
  # The guest image hash in src/sandbox/wsl.rs depends on this exact compiler.
  $pin=[regex]::Match([IO.File]::ReadAllText("$app\scripts\prepare-sandbox.py"),'GO = "(go[0-9.]+)"').Groups[1].Value
  $env:GOTOOLCHAIN=$pin
  $have=if(Get-Command go -ErrorAction SilentlyContinue){"$(& go version 2>&1)"}else{'not installed'}
  Tool ($pin -and $have -match [regex]::Escape(" $pin ")) "Go $pin for the sandbox image (found: $have)" "install any Go 1.21 or later from https://go.dev/dl and go online once, so it can fetch $pin itself. Do not change the pin to match a newer Go."
 }
 if($Only -contains 'python'){
  # 3.10, 3.12, 3.14 and 3.15 were checked to write the same image, so only the major version and age matter.
  $have=if(Get-Command python -ErrorAction SilentlyContinue){"$(& python -c 'import sys;print(sys.version.split()[0])' 2>&1)"}else{'not installed'}
  $v=$have -as [version]
  Tool ($v -and $v.Major -eq 3 -and $v.Minor -ge 10) "Python 3.10 or later for the sandbox image and tests (found: $have)" 'install Python 3.10 or later and make sure "python" on PATH is that one, not the Microsoft Store shortcut.'
 }
 if($Only -contains 'rust'){
  $lint="$(& powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\clippy.ps1" -Which 2>&1 | Out-String)".Trim()
  Tool ($LASTEXITCODE -eq 0) 'clippy for the pinned Rust' "run 'rustup component add clippy --toolchain <the pinned version>'. The pin brings the compiler, not the linter."
  # rust-toolchain.toml pins the compiler; RUSTUP_TOOLCHAIN or a rustc outside rustup would silently win over it.
  $pin=[regex]::Match([IO.File]::ReadAllText("$app\rust-toolchain.toml"),'channel\s*=\s*"([0-9.]+)"').Groups[1].Value
  $have=if(Get-Command rustc -ErrorAction SilentlyContinue){"$(& rustc --version 2>&1)"}else{'not installed'}
  Tool ($pin -and $have -match "^rustc $([regex]::Escape($pin)) ") "Rust $pin (found: $have)" "run 'rustup toolchain install $pin', and clear RUSTUP_TOOLCHAIN if it is set. To move to a newer Rust, change rust-toolchain.toml and run the release gate."
 }
 if($Only -contains 'node'){
  $have=if(Get-Command node -ErrorAction SilentlyContinue){"$(& node --version 2>&1)"}else{'not installed'}
  Tool ($have -match '^v(\d+)\.' -and [int]$Matches[1] -ge 22) "Node 22 or later (found: $have)" 'install a current Node LTS from https://nodejs.org.'
  # A package folder left behind by an older lock file would test, or ship (qr.js), something the lock does not name.
  foreach($dir in 'desktop','relay-worker'){
   $off=& node -e @'
const fs=require("fs"),d=process.argv[1],read=f=>{try{return JSON.parse(fs.readFileSync(d+"/"+f,"utf8")).packages}catch{return null}};
const want=read("package-lock.json"),have=read("node_modules/.package-lock.json");
if(!want||!have)console.log("nothing installed");
else{const o=Object.keys(have).filter(k=>k&&want[k]?.integrity!==have[k].integrity).concat(Object.keys(want).filter(k=>k&&!want[k].optional&&!have[k]));if(o.length)console.log(o.length+" packages differ, first "+o[0])}
'@.Replace('"','\"') $dir
   Tool (!$off) "$dir packages match their lock file$(if($off){" ($off)"})" "run 'npm.cmd ci --prefix $dir --ignore-scripts'."
  }
 }
}finally{$env:Path=$oldPath;$env:GOTOOLCHAIN=$oldGo;Pop-Location}
if($bad){exit 1}
