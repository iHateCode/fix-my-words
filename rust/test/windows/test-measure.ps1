# Acceptance test 10: memory (Question 3: PrivateMemorySize64 + WorkingSet64 on measure build)
# and panel opening time (Question 4: 20 openings per app, median and worst vs 300 ms).
param(
    [Parameter(Mandatory = $true)][string]$TestDir,
    [Parameter(Mandatory = $true)][string]$AppExe,
    [Parameter(Mandatory = $true)][string]$StubExe,
    [string]$OutDir = '',
    [string]$Renderer = 'winit-software'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

if (-not $OutDir) { $OutDir = Join-Path $TestDir 'results-measure' }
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

function Read-MemoryBytes([int]$ProcessId) {
    $p = Get-Process -Id $ProcessId -ErrorAction Stop
    $p.Refresh()
    return [PSCustomObject]@{
        PrivateBytes = [int64]$p.PrivateMemorySize64
        WorkingSet   = [int64]$p.WorkingSet64
    }
}

function Measure-Openings($AppHandle, $EditorHwnd, [string]$Label, [int]$Rounds = 20) {
    $times = [System.Collections.Generic.List[double]]::new()
    for ($i = 1; $i -le $Rounds; $i++) {
        Assert-WithinTimeLimit
        [WinTest]::SetForegroundWindow($EditorHwnd) | Out-Null
        Start-Sleep -Milliseconds 100
        Send-GuardedChord $EditorHwnd @($VK_CONTROL) $VK_A | Out-Null
        Start-Sleep -Milliseconds 60

        Assert-StillQuiet
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        [WinTest]::SendChord(@($VK_CONTROL, $VK_SHIFT), $VK_F9) | Out-Null
        $panel = [IntPtr]::Zero
        while ($sw.ElapsedMilliseconds -lt 5000) {
            $panel = [WinTest]::FindTopWindowByProcess([uint32]$AppHandle.Process.Id, $true)
            if ($panel -ne [IntPtr]::Zero) { break }
            Start-Sleep -Milliseconds 1
        }
        $sw.Stop()
        Update-ExpectedInputTick
        if ($panel -eq [IntPtr]::Zero) {
            throw "Panel did not appear on $Label round $i"
        }
        $times.Add($sw.Elapsed.TotalMilliseconds)

        Start-Sleep -Milliseconds 200
        Send-GuardedKey $panel $VK_ESCAPE | Out-Null
        $null = Wait-PanelHidden $panel 3000
        Start-Sleep -Milliseconds 120
    }

    $sorted = @($times | Sort-Object)
    $median = [math]::Round(($sorted[[int]($sorted.Count / 2 - 1)] + $sorted[[int]($sorted.Count / 2)]) / 2.0, 2)
    $worst  = [math]::Round($sorted[$sorted.Count - 1], 2)
    Record-Result "timing-$Label" ($worst -lt 300.0) "rounds=$Rounds median_ms=$median worst_ms=$worst"
}

try {
    Assert-NoRustDeskSession
    Assert-CleanDesktop
    Wait-IdleAndCaptureBaseline
    Save-InitialClipboard

    $docsDir = Join-Path $TestDir 'docs'
    New-Item -ItemType Directory -Force -Path $docsDir | Out-Null
    $docPath = Join-Path $docsDir 't10-measure.txt'
    [System.IO.File]::WriteAllText($docPath, 'teh cat sat on teh mat', [System.Text.UTF8Encoding]::new($false))

    $stub = Start-StubServer -StubExe $StubExe -OutDir $OutDir -DelayMs 0
    $app = Start-AppUnderTest -AppExe $AppExe -StderrLogPath (Join-Path $OutDir 'app-measure.stderr.log') `
        -BaseUrl "$($stub.Origin)/echo/api/v1" -Renderer $Renderer

    # Question 3: idle before opening.
    Start-Sleep -Seconds 3
    $memIdleBefore = Read-MemoryBytes $app.Process.Id
    $limitBytes = [int64](135L * 1024L * 1024L)
    Record-Result 'memory-idle-before' ($memIdleBefore.PrivateBytes -lt $limitBytes) `
        "private_bytes=$($memIdleBefore.PrivateBytes) working_set=$($memIdleBefore.WorkingSet)"

    $np = Start-Process -FilePath 'notepad.exe' -ArgumentList $docPath -PassThru
    Register-OwnedPid $np.Id
    Start-Sleep -Milliseconds 700
    $npHwnd = [WinTest]::FindTopWindowByProcess([uint32]$np.Id, $true)
    if ($npHwnd -eq [IntPtr]::Zero) { throw 'Notepad window did not appear' }

    # Question 3: panel open with a review.
    [WinTest]::SetForegroundWindow($npHwnd) | Out-Null
    Start-Sleep -Milliseconds 100
    Send-GuardedChord $npHwnd @($VK_CONTROL) $VK_A | Out-Null
    Send-GuardedChord $npHwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
    $panel = Wait-PanelVisible ([uint32]$app.Process.Id) 5000
    Start-Sleep -Seconds 3
    $memOpen = Read-MemoryBytes $app.Process.Id
    Record-Result 'memory-panel-open' ($panel -ne [IntPtr]::Zero) `
        "private_bytes=$($memOpen.PrivateBytes) working_set=$($memOpen.WorkingSet)"

    if ($panel -ne [IntPtr]::Zero) {
        Send-GuardedKey $panel $VK_ESCAPE | Out-Null
        $null = Wait-PanelHidden $panel 3000
    }
    Start-Sleep -Seconds 3
    $memIdleAfter = Read-MemoryBytes $app.Process.Id
    Record-Result 'memory-idle-after' ($memIdleAfter.PrivateBytes -lt $limitBytes) `
        "private_bytes=$($memIdleAfter.PrivateBytes) working_set=$($memIdleAfter.WorkingSet)"

    # Question 4: 20 openings in Notepad (UIA route).
    Measure-Openings $app $npHwnd 'notepad-uia' 20

    # Question 4: 20 openings in Notepad++ (guarded Ctrl+C route) if installed.
    $nppExe = @(
        'C:\Program Files\Notepad++\notepad++.exe',
        'C:\Program Files (x86)\Notepad++\notepad++.exe'
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($nppExe) {
        $settingsDir = Join-Path $TestDir 'npp-settings-measure'
        New-Item -ItemType Directory -Force -Path $settingsDir | Out-Null
        $nppDoc = Join-Path $docsDir 't10-measure-npp.txt'
        [System.IO.File]::WriteAllText($nppDoc, 'teh cat sat on teh mat', [System.Text.UTF8Encoding]::new($false))
        $npp = Start-Process -FilePath $nppExe -ArgumentList @('-multiInst', '-nosession', "-settingsDir=`"$settingsDir`"", $nppDoc) -PassThru
        Register-OwnedPid $npp.Id
        Start-Sleep -Milliseconds 900
        $nppHwnd = [WinTest]::FindTopWindowByProcess([uint32]$npp.Id, $true)
        if ($nppHwnd -ne [IntPtr]::Zero) {
            Measure-Openings $app $nppHwnd 'notepadpp-copy' 20
        }
    }
} finally {
    Stop-AppAndFlushLog $app
    Stop-OwnedProcesses
    Restore-InitialClipboard
}

Write-Note "DONE measure failed=$failed"
if ($failed -gt 0) { exit 1 }
exit 0
