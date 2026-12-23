# Runs all Windows screen test parts one at a time, then searches their logs for leaks (test 9).
# Usage (from an InteractiveToken / Limited scheduled task on the Windows test PC):
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File run-all.ps1 `
#     -TestDir C:\Users\user\fmw-rust-test `
#     -AppExe C:\Users\user\fmw-rust-test\fix-my-words-poc.exe `
#     -StubExe C:\Users\user\fmw-rust-test\stub_openrouter.exe
# The app must be a debug or "measure" build: a release build ignores the stub.
#
# Each run writes into a new folder under results, so nothing old is read or removed.
# A part's exit 3 means it was cut short, and it is tried again up to 5 times. Exit 4 means that
# nothing failed but something was not run. This script exits 0 (all passed), 1 (a failure) or
# 3 (no failure, but not everything ran).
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
$OutDir = Join-Path $OutDir (Get-Date -Format 'yyyyMMdd-HHmmss')
$null = New-Item -ItemType Directory -Force -Path $OutDir
$summaryPath = Join-Path $OutDir 'summary.txt'

function Note([string]$Line) {
    $line = "$((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ')) $Line"
    Write-Host $line
    $line | Out-File -FilePath $summaryPath -Append -Encoding utf8
}

$failed = $false
$incomplete = $false
# Each part needs 60 quiet seconds, and the keys of the part before count as use of the PC.
$first = $true
foreach ($part in @('editing', 'clipboard', 'errors-and-keys', 'measure')) {
    $status = 3
    for ($try = 1; $try -le 5 -and $status -eq 3; $try++) {
        if (-not $first) { Start-Sleep -Seconds 65 }
        $first = $false
        $arguments = @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot "test-$part.ps1"),
            '-TestDir', $TestDir, '-AppExe', $AppExe, '-StubExe', $StubExe,
            '-OutDir', (Join-Path $OutDir "$part-try$try")
        )
        if ($part -eq 'measure') { $arguments += @('-Renderer', $Renderer) }
        & powershell.exe @arguments
        $status = $LASTEXITCODE
        if ($status -eq 3) { Note "not run: $part try $try was cut short" }
    }
    if ($status -eq 0) { Note "PASS: $part" }
    elseif ($status -eq 3) { Note "not run: $part"; $incomplete = $true }
    elseif ($status -eq 4) { Note "not run: some checks of $part (nothing failed)"; $incomplete = $true }
    else { Note "FAIL: $part exit=$status"; $failed = $true }
}

# Test 9. No key, no text of a document or the clipboard, and no window title may be in a log.
$markers = @('sk-or-', 'MARKER-SENTENCE', 'teh cat', 'the cat', 'stay here', 'KEEP-ME', 'RESTORE-ON-QUIT',
    'BEFORE-1', 'bold test', 'attachment.txt', 'fmw-')
$logs = @(Get-ChildItem -Path $OutDir -Recurse -Filter 'app-*.log')
$leaks = 0
$proof = $false
foreach ($log in $logs) {
    $content = [System.IO.File]::ReadAllText($log.FullName)
    # The app logs this when it cannot save the clipboard. Seeing it shows that its output was caught.
    if ($content -match '(?m)^\d+ clipboard\.unsafe') { $proof = $true }
    foreach ($marker in $markers) {
        if ($content.IndexOf($marker, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
            Note "FAIL test9-leak file=$($log.Name) marker_number=$([array]::IndexOf($markers, $marker))"
            $leaks++
        }
    }
}
if ($leaks -gt 0) {
    $failed = $true
} elseif (-not $proof) {
    Note "not run: test9, no log shows that the app's output was caught (files=$($logs.Count))"
    $incomplete = $true
} elseif ($incomplete) {
    Note "not run: test9 is incomplete, no leak in what did run (files=$($logs.Count))"
} else {
    Note "PASS: test9-no-leaks files=$($logs.Count)"
}

Note "DONE failed=$failed not_all_run=$incomplete results=$OutDir"
if ($failed) { exit 1 }
if ($incomplete) { exit 3 }
exit 0
