# Build the mod into the Ringworld Dev instance, then let the launcher remove the game builds no
# instance plays any more. Each mod change installs a new ~1 GB native-* version; without the cleanup
# they pile up in %APPDATA%\horizon-launcher\versions.
#
#   powershell -File tools\dev-build.ps1
#
# Output goes to tools\.out\ (ignored); the full build log is
# %APPDATA%\horizon-launcher\native\build.log.

$ErrorActionPreference = 'Continue'
$launcher = Join-Path $env:LOCALAPPDATA 'Programs\Horizon Launcher\horizon-launcher.exe'
$mod = Split-Path -Parent $PSScriptRoot
$out = Join-Path $PSScriptRoot '.out'
New-Item -ItemType Directory -Force $out | Out-Null

function Invoke-Launcher([string[]] $arguments, [string] $name) {
    # The launcher is a windowed program: Start-Process -Wait is what waits for it.
    $p = Start-Process $launcher -ArgumentList $arguments -NoNewWindow -Wait -PassThru `
        -RedirectStandardOutput (Join-Path $out "$name-out.txt") `
        -RedirectStandardError (Join-Path $out "$name-err.txt")
    Get-Content (Join-Path $out "$name-err.txt") -Tail 15 | Out-Host
    return $p.ExitCode
}

$code = Invoke-Launcher @('native-build', $mod, '--instance', 'ringworld-dev', '--trust-native-code') 'build'
if ($code -ne 0) {
    Write-Host "Build failed (exit $code)."
    exit $code
}
# Only builds no instance plays; the one just installed and the base Nightly stay.
$null = Invoke-Launcher @('storage', '--clear', 'spare-game-builds') 'storage'
Write-Host 'Built and cleaned up.'
