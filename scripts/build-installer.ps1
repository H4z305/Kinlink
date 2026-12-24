# Builds the release binaries and the per-user installer. Internal step: use build-release.ps1 for a real
# release (it checks the release gate first and signs the update manifest).
# -PubKey is for test installers only: it embeds a throwaway update key instead of the real one.
# -FeedbackTo pins every tester's feedback to this endpoint id. Such a build cannot have the public page: it would not compile.
# -RepoUrl is the public page for the star and feedback buttons. Leave it out until that page exists: the buttons stay hidden.
# -Friends marks a build for the developer's own circle, which may have a built-in relay and feed beside the public page.
# -Public is the edition on GitHub: that page, updates from its latest release, no built-in relay and no pinned feedback.
param([Parameter(Mandatory)][string]$Version,[Parameter(Mandatory)][string]$OutDir,[string]$PubKey,[string]$FeedbackTo,[string]$RelayUrl,[string]$FeedUrl,[string]$RepoUrl,[switch]$Public,[switch]$Friends)
$ErrorActionPreference='Stop'
if($Version -notmatch '^\d{1,6}\.\d{1,6}\.\d{1,6}$'){throw 'version must be x.y.z'}
if($Public){
 if($RelayUrl -or $FeedUrl -or $FeedbackTo -or $RepoUrl -or $Friends){throw '-Public sets its own addresses: leave out RelayUrl, FeedUrl, FeedbackTo, RepoUrl and Friends'}
 $RepoUrl='https://github.com/H4z305/Kinlink'
 $FeedUrl="$RepoUrl/releases/latest/download/latest.json"
}
if($RepoUrl -and $FeedbackTo){throw 'feedback goes to the public page or to one PC, not both'}
if($RepoUrl -and !$Friends -and ($RelayUrl -or $FeedUrl -match '\.workers\.dev')){throw 'a build with the public page has no built-in relay or private feed; a build for friends needs -Friends'}
if($RepoUrl -and $RepoUrl -cnotmatch '^https://github\.com/[A-Za-z0-9-]{1,39}/[A-Za-z0-9_-][A-Za-z0-9._-]{0,99}$'){throw 'RepoUrl must be exactly https://github.com/OWNER/NAME'}
Push-Location "$PSScriptRoot\.."
$oldPath=$env:Path;$oldVersion=$env:KINLINK_VERSION;$oldFlags=$env:RUSTFLAGS;$oldKey=$env:KINLINK_PUBKEY_OVERRIDE;$oldFb=$env:KINLINK_FEEDBACK_TO
$previousRelay=$env:KINLINK_RELAY_URL
$previousFeed=$env:KINLINK_FEED_URL
$previousRepo=$env:KINLINK_REPO_URL
$previousFriends=$env:KINLINK_FRIENDS
$previousEncoded=$env:CARGO_ENCODED_RUSTFLAGS
try{
 foreach($url in $RelayUrl,$FeedUrl){
  if($url -and ($url -cnotmatch '^https://[A-Za-z0-9.-]+(:[0-9]+)?(/[A-Za-z0-9._/-]*)?$' -or ![Uri]::IsWellFormedUriString($url,'Absolute'))){throw 'Expected an HTTPS URL without credentials, query or fragment'}
 }
 if($RelayUrl -and ([uri]$RelayUrl).AbsolutePath -ne '/'){throw 'Use the relay origin'}
 $env:KINLINK_RELAY_URL=$RelayUrl
 $env:KINLINK_FEED_URL=$FeedUrl
 $env:KINLINK_FRIENDS=if($Friends){'1'}else{$null}
 if($RepoUrl){$env:KINLINK_REPO_URL=$RepoUrl}else{Remove-Item Env:KINLINK_REPO_URL -ErrorAction SilentlyContinue}
 $env:Path="$HOME\.cargo\bin;$env:Path"
 $env:KINLINK_VERSION=$Version
 if($PubKey){if($PubKey -notmatch '^[0-9a-f]{64}$'){throw 'bad public key'};$env:KINLINK_PUBKEY_OVERRIDE=$PubKey}else{Remove-Item Env:KINLINK_PUBKEY_OVERRIDE -ErrorAction SilentlyContinue}
 # Static CRT: the installed app must not need the Visual C++ runtime on a friend's PC.
 # Folders of this PC are replaced by plain words, or panic messages and the linker would carry the builder's user name.
 $flags=@('-Ctarget-feature=+crt-static','-Clink-arg=/PDBALTPATH:%_PDB%')
 foreach($m in @{"$HOME\.cargo"='cargo';"$HOME\.rustup"='rustup';"$PWD"='kinlink'}.GetEnumerator()){$flags+="--remap-path-prefix=$($m.Key)=$($m.Value)"}
 # This form takes folders with spaces.
 $env:CARGO_ENCODED_RUSTFLAGS=$flags -join [char]0x1f
 $env:RUSTFLAGS=$null
 if($FeedbackTo){if($FeedbackTo -notmatch '^[0-9a-f]{64}$'){throw 'bad feedback endpoint id'};$env:KINLINK_FEEDBACK_TO=$FeedbackTo}else{Remove-Item Env:KINLINK_FEEDBACK_TO -ErrorAction SilentlyContinue}
 $ErrorActionPreference='Continue'
 # Never relink the running desktop or replace its bundled guest image.
 & cargo build --target-dir target/installer --release --locked -p kinlink-core -p kinlink
 if($LASTEXITCODE){throw 'cargo build --release'}
 $ErrorActionPreference='Stop'
 # The finished programs, not only the sources: nothing in them may name the builder or this PC.
 . "$PSScriptRoot\scan-program.ps1"
 $found=@(Find-InProgram @('target\installer\release\kinlink.exe','target\installer\release\kl.exe'))
 if($found){$found|ForEach-Object{Write-Output "PRIVATE $_"};throw 'the finished programs hold private words; no installer was made'}
 $stage=Join-Path ([IO.Path]::GetTempPath()) ("kinlink-stage-"+[guid]::NewGuid())
 New-Item -ItemType Directory $stage,$OutDir -Force | Out-Null
 & python -X utf8 scripts/prepare-sandbox.py --installer
 if($LASTEXITCODE){throw 'sandbox image'}
 Copy-Item target\installer\release\kinlink.exe,target\installer\release\kl.exe,target\installer\release\kinlink-box.tar $stage
 # The licences ask for their texts to travel with the program. In the public tree they lie in the top folder.
 $docs=if(Test-Path public\LICENSE){'public'}else{'.'}
 Copy-Item "$docs\LICENSE" "$stage\LICENSE.txt";Copy-Item "$docs\NOTICE" "$stage\NOTICE.txt"
 $ErrorActionPreference='Continue'
 & python -X utf8 scripts/third-party.py "$stage\THIRD-PARTY-NOTICES.md"|Write-Verbose
 if($LASTEXITCODE){throw 'third-party notices'}
 $ErrorActionPreference='Stop'
 $setup=Join-Path (Resolve-Path $OutDir) "Kinlink-$Version-setup.exe"
 & .\installer\nsis\makensis.exe /V1 "/DVERSION=$Version" "/DSRC=$stage" "/DOUT=$setup" .\installer\kinlink.nsi
 if($LASTEXITCODE){throw 'makensis'}
 Remove-Item $stage -Recurse -Force
 & "$PSScriptRoot\sign-installer.ps1" $setup
 Write-Output $setup
}finally{$env:KINLINK_FRIENDS=$previousFriends;$env:KINLINK_RELAY_URL=$previousRelay;$env:KINLINK_FEED_URL=$previousFeed;$env:KINLINK_REPO_URL=$previousRepo;$env:Path=$oldPath;$env:KINLINK_VERSION=$oldVersion;$env:RUSTFLAGS=$oldFlags;$env:CARGO_ENCODED_RUSTFLAGS=$previousEncoded;$env:KINLINK_PUBKEY_OVERRIDE=$oldKey;$env:KINLINK_FEEDBACK_TO=$oldFb;Pop-Location}
