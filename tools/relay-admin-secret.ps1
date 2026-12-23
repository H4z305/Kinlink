# Stores or retrieves the Kinlink relay ADMIN_SECRET, encrypted with Windows DPAPI (CurrentUser).
# The file only opens under this Windows account on this PC, and the secret is never printed.
#   save : takes the secret from the clipboard, encrypts it to disk, then clears the clipboard
#   copy : decrypts it and puts it on the clipboard for 30 seconds
param([Parameter(Mandatory)][ValidateSet('save','copy')][string]$Action)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Security
$dir  = Join-Path $env:APPDATA 'Kinlink\secrets'
$file = Join-Path $dir 'relay-admin-secret.dpapi'
if ($Action -eq 'save') {
    $s = Get-Clipboard -Raw
    if (-not $s -or $s.Trim().Length -lt 32) { throw 'Clipboard has no secret of at least 32 characters. Copy it first.' }
    New-Item -ItemType Directory -Force $dir | Out-Null
    $enc = [Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes($s.Trim()), $null, 'CurrentUser')
    [IO.File]::WriteAllBytes($file, $enc)
    Set-Clipboard -Value ' '
    Remove-Variable s
    'Saved (encrypted). Clipboard cleared.'
} else {
    if (-not (Test-Path $file)) { throw "No saved secret at $file" }
    $s = [Text.Encoding]::UTF8.GetString([Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($file), $null, 'CurrentUser'))
    Set-Clipboard -Value $s
    Remove-Variable s
    'Copied to clipboard. It clears in 30 seconds.'
    Start-Sleep 30
    Set-Clipboard -Value ' '
}
