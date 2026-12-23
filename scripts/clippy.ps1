# Lints the desktop window glue, warnings denied, with the exact Rust version the app is pinned to. rust-toolchain.toml makes rustup fetch the
# compiler but not clippy, so on a fresh pin "cargo clippy" fails. Another installed toolchain is used only when it
# is the same build of the same version. Installs nothing; says what to do when there is no match.
# -Which only prints the toolchain it would use.
param([switch]$Which)
$ErrorActionPreference='Continue'
$pin=[regex]::Match([IO.File]::ReadAllText("$PSScriptRoot\..\rust-toolchain.toml"),'channel\s*=\s*"([0-9.]+)"').Groups[1].Value
$old=$env:RUSTUP_TOOLCHAIN
$oldPath=$env:Path
$env:Path="$HOME\.cargo\bin;$env:Path"
try{
 $want="$(& rustc "+$pin" --version 2>$null)"
 $found=$null
 foreach($t in @($pin)+@(& rustup toolchain list 2>$null | ForEach-Object{($_ -split ' ')[0]})){
  if($want -and "$(& rustc "+$t" --version 2>$null)" -ceq $want -and (& rustup component list --toolchain $t --installed 2>$null) -match '^clippy'){$found=$t;break}
 }
 if(!$found){Write-Output "FAIL no clippy for Rust $pin";Write-Output "     What to do: run 'rustup component add clippy --toolchain $pin'.";exit 1}
 if($Which){Write-Output $found;exit 0}
 $env:RUSTUP_TOOLCHAIN=$found
 Push-Location "$PSScriptRoot\.."
 & cargo clippy --locked -p kinlink --features ui-test --bins -- -D warnings
 exit $LASTEXITCODE
}finally{if(!$Which -and $found){Pop-Location};$env:RUSTUP_TOOLCHAIN=$old;$env:Path=$oldPath}
