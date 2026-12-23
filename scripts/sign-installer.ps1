# Authenticode placeholder. The beta ships unsigned (Windows SmartScreen will warn; see README).
# When a real code-signing certificate exists and the owner has approved buying it, install it in the
# user's certificate store and set KINLINK_SIGN_THUMBPRINT. Nothing here buys or creates a certificate.
param([Parameter(Mandatory)][string]$Installer)
if(!$env:KINLINK_SIGN_THUMBPRINT){Write-Output 'unsigned build (no signing certificate configured)';return}
$tool=Get-Command signtool.exe -ErrorAction SilentlyContinue
if(!$tool){throw 'KINLINK_SIGN_THUMBPRINT is set but signtool.exe was not found'}
& $tool.Source sign /sha1 $env:KINLINK_SIGN_THUMBPRINT /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $Installer
if($LASTEXITCODE){throw 'signtool failed'}
