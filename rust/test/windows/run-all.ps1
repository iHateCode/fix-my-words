# Runs all Windows screen acceptance test parts one at a time, mirroring rust/test/run-all.sh.
# Usage (from an InteractiveToken / Limited scheduled task on the Windows test PC):
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File run-all.ps1 `
#     -TestDir C:\Users\user\fmw-rust-test `
#     -AppExe C:\Users\user\fmw-rust-test\fix-my-words-poc.exe `
#     -StubExe C:\Users\user\fmw-rust-test\stub_openrouter.exe
#
# Exit code 3 from any part means the run was cut short by human input, a non-text clipboard,
# an active RustDesk session, or pre-existing user apps; that part is recorded as "not run" and
# retried up to 5 times.
param(
    [Parameter(Mandatory = $true)][string]$TestDir,
    [Parameter(Mandatory = $true)][string]$AppExe,
    [Parameter(Mandatory = $true)][string]$StubExe,
    [string]$OutDir = '',
    [string]$Renderer = 'winit-software'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not $OutDir) { $OutDir = Join-Path $TestDir 'results' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$summaryPath = Join-Path $OutDir 'summary.txt'
Remove-Item -Force -ErrorAction SilentlyContinue $summaryPath

function Note([string]$Line) {
    $ts = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
    "$ts $Line" | Tee-Object -FilePath $summaryPath -Append
}

$parts = @(
    @{ Name = 'editing';         Script = 'test-editing.ps1';         Extra = @() },
    @{ Name = 'clipboard';       Script = 'test-clipboard.ps1';       Extra = @() },
    @{ Name = 'errors-and-keys'; Script = 'test-errors-and-keys.ps1'; Extra = @('-LogRoot', $OutDir) },
    @{ Name = 'measure';         Script = 'test-measure.ps1';         Extra = @('-Renderer', $Renderer) }
)

$failed = 0
foreach ($part in $parts) {
    $scriptPath = Join-Path $PSScriptRoot $part.Script
    $status = 3
    for ($try = 1; $try -le 5; $try++) {
        $partOut = Join-Path $OutDir "$($part.Name)-try$try"
        $argsList = @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $scriptPath,
            '-TestDir', $TestDir, '-AppExe', $AppExe, '-StubExe', $StubExe, '-OutDir', $partOut
        ) + $part.Extra
        & powershell.exe @argsList
        $status = $LASTEXITCODE
        if ($status -ne 3) { break }
        Note "not run: $($part.Name) try $try was cut short (exit 3)"
        Start-Sleep -Seconds 5
    }

    if ($status -eq 0) {
        Note "PASS: $($part.Name)"
    } elseif ($status -eq 3) {
        Note "not run: $($part.Name) after 5 tries"
        $failed = 1
    } else {
        Note "FAIL: $($part.Name) exit=$status"
        $failed = 1
    }
}

Note "DONE overall_failed=$failed"
exit $failed
