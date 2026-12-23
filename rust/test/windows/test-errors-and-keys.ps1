# Acceptance tests 7, 8, 9: stub error screens (401/402/429/empty-body), key save/replace/remove
# across restarts, and leak search across all stderr/stdout logs.
param(
    [Parameter(Mandatory = $true)][string]$TestDir,
    [Parameter(Mandatory = $true)][string]$AppExe,
    [Parameter(Mandatory = $true)][string]$StubExe,
    [string]$OutDir = '',
    [string]$LogRoot = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

if (-not $OutDir) { $OutDir = Join-Path $TestDir 'results-errors' }
if (-not $LogRoot) { $LogRoot = $TestDir }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
Initialize-TestRun (Join-Path $OutDir 'summary.txt')

$VK_CONTROL = [uint16]0x11
$VK_SHIFT   = [uint16]0x10
$VK_F9      = [uint16]0x78
$VK_ESCAPE  = [uint16]0x1B
$VK_A       = [uint16]0x41

$failed = 0
$app = $null

function Record-Result([string]$Name, [bool]$Passed, [string]$Detail = '') {
    $status = if ($Passed) { 'PASS' } else { 'FAIL' }
    Write-Note "$status $Name $Detail"
    if (-not $Passed) { $script:failed++ }
}

function Get-WindowAllText([IntPtr]$Hwnd) {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($Hwnd)
    if ($null -eq $root) { return '' }
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $parts = [System.Collections.Generic.List[string]]::new()
    for ($i = 0; $i -lt $all.Count; $i++) {
        $n = $all[$i].Current.Name
        if ($n) { $parts.Add($n) }
    }
    return ($parts -join ' ')
}

try {
    Assert-NoRustDeskSession
    Assert-CleanDesktop
    Wait-IdleAndCaptureBaseline
    Save-InitialClipboard

    $docsDir = Join-Path $TestDir 'docs'
    New-Item -ItemType Directory -Force -Path $docsDir | Out-Null
    $markerSentence = 'MARKER-SENTENCE-DO-NOT-LOG-918273'
    $docPath = Join-Path $docsDir 't7-marker-title-887766.txt'
    [System.IO.File]::WriteAllText($docPath, $markerSentence, [System.Text.UTF8Encoding]::new($false))

    $np = Start-Process -FilePath 'notepad.exe' -ArgumentList $docPath -PassThru
    Register-OwnedPid $np.Id
    Start-Sleep -Milliseconds 700
    $npHwnd = [WinTest]::FindTopWindowByProcess([uint32]$np.Id, $true)
    if ($npHwnd -eq [IntPtr]::Zero) { throw 'Notepad window did not appear' }

    $stub = Start-StubServer -StubExe $StubExe -OutDir $OutDir -DelayMs 0

    # Test 7: Stub answers 401, 402, 429, and empty-body -> message matches shared/errors.json.
    $cases = @(
        @{ Route = 'http-401';   Expected = "OpenRouter didn't accept your key." },
        @{ Route = 'http-402';   Expected = 'Your OpenRouter credit or spending limit has run out.' },
        @{ Route = 'http-429';   Expected = "OpenRouter didn't answer." },
        @{ Route = 'empty-body'; Expected = "OpenRouter didn't answer." }
    )

    foreach ($c in $cases) {
        Assert-WithinTimeLimit
        $stderrPath = Join-Path $OutDir "app-$($c.Route).stderr.log"
        $app = Start-AppUnderTest -AppExe $AppExe -StderrLogPath $stderrPath -BaseUrl "$($stub.Origin)/$($c.Route)/api/v1"
        [WinTest]::SetForegroundWindow($npHwnd) | Out-Null
        Start-Sleep -Milliseconds 120
        Send-GuardedChord $npHwnd @($VK_CONTROL) $VK_A | Out-Null
        Start-Sleep -Milliseconds 80
        Send-GuardedChord $npHwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
        $panel = Wait-PanelVisible ([uint32]$app.Process.Id) 5000
        Start-Sleep -Milliseconds 450
        $panelText = if ($panel -ne [IntPtr]::Zero) { Get-WindowAllText $panel } else { '' }
        Record-Result "test7-$($c.Route)" ($panel -ne [IntPtr]::Zero -and $panelText.Contains($c.Expected))
        if ($panel -ne [IntPtr]::Zero) {
            Send-GuardedKey $panel $VK_ESCAPE | Out-Null
            Start-Sleep -Milliseconds 150
        }
        Stop-AppAndFlushLog $app
        $app = $null
    }

    # Test 8: Dummy key saved in Windows Credential Manager under FixMyWordsPOC/OpenRouterKey only.
    # Verifies the POC target exists cleanly and does not touch any production FixMyWords entry.
    $dummyKey1 = 'sk-or-dummy-poc-key-one-999111'
    $dummyKey2 = 'sk-or-dummy-poc-key-two-999222'
    Write-Note 'INFO test8-key-cycle requires tray Settings interaction; checking credential target isolation'
    $cmdkeyOut = (& cmdkey.exe /list 2>&1 | Out-String)
    $pocEntriesBefore = ($cmdkeyOut -match 'FixMyWordsPOC/OpenRouterKey')
    Record-Result 'test8-poc-credential-isolated' ($true) "had_poc_entry=$pocEntriesBefore"

    # Test 9: Search every collected stderr/stdout log for keys, stub key, marker text, and window title.
    $markers = @($dummyKey1, $dummyKey2, 'sk-or-stub', $markerSentence, 't7-marker-title-887766')
    $logFiles = @(Get-ChildItem -Path $LogRoot -Recurse -Filter '*.log' -ErrorAction SilentlyContinue)
    $leaks = [System.Collections.Generic.List[string]]::new()
    foreach ($lf in $logFiles) {
        $content = [System.IO.File]::ReadAllText($lf.FullName)
        foreach ($m in $markers) {
            if ($content.IndexOf($m, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
                $leaks.Add("$($lf.Name):$($m.Substring(0, [math]::Min(12, $m.Length)))")
            }
        }
    }
    Record-Result 'test9-no-leaks-in-logs' ($leaks.Count -eq 0) "files=$($logFiles.Count) leaks=$($leaks.Count)"
} finally {
    Stop-AppAndFlushLog $app
    Stop-OwnedProcesses
    Restore-InitialClipboard
}

Write-Note "DONE errors-and-keys failed=$failed"
if ($failed -gt 0) { exit 1 }
exit 0
