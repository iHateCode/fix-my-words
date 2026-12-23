# Acceptance tests 1, 2, 2b, 3, 4, 12, 13 across new documents in Notepad, Notepad++, and Edge.
param(
    [Parameter(Mandatory = $true)][string]$TestDir,
    [Parameter(Mandatory = $true)][string]$AppExe,
    [Parameter(Mandatory = $true)][string]$StubExe,
    [string]$OutDir = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

if (-not $OutDir) { $OutDir = Join-Path $TestDir 'results-editing' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
Initialize-TestRun (Join-Path $OutDir 'summary.txt')

$VK_CONTROL = [uint16]0x11
$VK_SHIFT   = [uint16]0x10
$VK_F9      = [uint16]0x78
$VK_RETURN  = [uint16]0x0D
$VK_ESCAPE  = [uint16]0x1B
$VK_A       = [uint16]0x41
$VK_Q       = [uint16]0x51
$VK_X       = [uint16]0x58
$VK_T       = [uint16]0x54

$failed = 0
$app = $null

function Record-Result([string]$Name, [bool]$Passed, [string]$Detail = '') {
    $status = if ($Passed) { 'PASS' } else { 'FAIL' }
    Write-Note "$status $Name $Detail"
    if (-not $Passed) { $script:failed++ }
}

function Start-FreshNotepad([string]$DocPath, [string]$InitialText) {
    [System.IO.File]::WriteAllText($DocPath, $InitialText, [System.Text.UTF8Encoding]::new($false))
    $p = Start-Process -FilePath 'notepad.exe' -ArgumentList $DocPath -PassThru
    Register-OwnedPid $p.Id
    Start-Sleep -Milliseconds 700
    $hwnd = [WinTest]::FindTopWindowByProcess([uint32]$p.Id, $true)
    if ($hwnd -eq [IntPtr]::Zero) { throw 'Notepad window did not appear' }
    [WinTest]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 150
    return [PSCustomObject]@{ Kind = 'notepad'; Process = $p; Hwnd = $hwnd; Sci = [IntPtr]::Zero }
}

function Start-FreshNotepadPlusPlus([string]$DocPath, [string]$InitialText) {
    $nppExe = @(
        'C:\Program Files\Notepad++\notepad++.exe',
        'C:\Program Files (x86)\Notepad++\notepad++.exe'
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $nppExe) { return $null }
    $settingsDir = Join-Path $TestDir 'npp-settings'
    New-Item -ItemType Directory -Force -Path $settingsDir | Out-Null
    [System.IO.File]::WriteAllText($DocPath, $InitialText, [System.Text.UTF8Encoding]::new($false))
    $p = Start-Process -FilePath $nppExe -ArgumentList @('-multiInst', '-nosession', "-settingsDir=`"$settingsDir`"", $DocPath) -PassThru
    Register-OwnedPid $p.Id
    Start-Sleep -Milliseconds 900
    $hwnd = [WinTest]::FindTopWindowByProcess([uint32]$p.Id, $true)
    if ($hwnd -eq [IntPtr]::Zero) { throw 'Notepad++ window did not appear' }
    [WinTest]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 150
    $sci = [WinTest]::FindChildByClass($hwnd, 'Scintilla')
    return [PSCustomObject]@{ Kind = 'notepad++'; Process = $p; Hwnd = $hwnd; Sci = $sci }
}

function Start-FreshEdge([string]$HtmlPath, [string]$InitialText) {
    $edgeExe = @(
        'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe',
        'C:\Program Files\Microsoft\Edge\Application\msedge.exe'
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $edgeExe) { return $null }
    $profileDir = Join-Path $TestDir 'edge-profile'
    New-Item -ItemType Directory -Force -Path $profileDir | Out-Null
    $escaped = [System.Security.SecurityElement]::Escape($InitialText)
    $html = "<!doctype html><html><body><textarea id='box' rows='6' cols='40' autofocus>$escaped</textarea><script>const b=document.getElementById('box');b.focus();b.select();</script></body></html>"
    [System.IO.File]::WriteAllText($HtmlPath, $html, [System.Text.UTF8Encoding]::new($false))
    $uri = ([System.Uri]$HtmlPath).AbsoluteUri
    $p = Start-Process -FilePath $edgeExe -ArgumentList @(
        "--user-data-dir=`"$profileDir`"", '--no-first-run', '--no-default-browser-check', '--new-window', $uri
    ) -PassThru
    Register-OwnedPid $p.Id
    Start-Sleep -Milliseconds 1800
    $hwnd = [WinTest]::FindTopWindowByProcess([uint32]$p.Id, $true)
    if ($hwnd -eq [IntPtr]::Zero) { throw 'Edge window did not appear' }
    [WinTest]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 250
    return [PSCustomObject]@{ Kind = 'edge'; Process = $p; Hwnd = $hwnd; Sci = [IntPtr]::Zero }
}

function Read-EditorText($Editor) {
    if ($Editor.Kind -eq 'notepad++' -and $Editor.Sci -ne [IntPtr]::Zero) {
        return [WinTest]::GetScintillaText($Editor.Sci)
    }
    return Get-UiaDocumentText $Editor.Hwnd
}

function Select-AllInEditor($Editor) {
    [WinTest]::SetForegroundWindow($Editor.Hwnd) | Out-Null
    Start-Sleep -Milliseconds 100
    if ($Editor.Kind -eq 'notepad++' -and $Editor.Sci -ne [IntPtr]::Zero) {
        $len = ([WinTest]::GetScintillaText($Editor.Sci)).Length
        [WinTest]::SetScintillaSel($Editor.Sci, 0, $len)
        return
    }
    Send-GuardedChord $Editor.Hwnd @($VK_CONTROL) $VK_A | Out-Null
    Start-Sleep -Milliseconds 100
}

try {
    Assert-NoRustDeskSession
    Assert-CleanDesktop
    Wait-IdleAndCaptureBaseline
    Save-InitialClipboard

    $docsDir = Join-Path $TestDir 'docs'
    New-Item -ItemType Directory -Force -Path $docsDir | Out-Null

    $stub = Start-StubServer -StubExe $StubExe -OutDir $OutDir -DelayMs 0
    $echoUrl = "$($stub.Origin)/echo/api/v1"
    $app = Start-AppUnderTest -AppExe $AppExe -StderrLogPath (Join-Path $OutDir 'app-editing.stderr.log') -BaseUrl $echoUrl

    # Run Tests 1, 2, 2b, 3, 12 in Notepad, Notepad++, and Edge (new documents only).
    $editors = @(
        (Start-FreshNotepad (Join-Path $docsDir 't1-notepad.txt') 'teh cat'),
        (Start-FreshNotepadPlusPlus (Join-Path $docsDir 't1-npp.txt') 'teh cat'),
        (Start-FreshEdge (Join-Path $docsDir 't1-edge.html') 'teh cat')
    ) | Where-Object { $null -ne $_ }

    foreach ($ed in $editors) {
        Assert-WithinTimeLimit
        Select-AllInEditor $ed

        # Test 2: open panel, press a key -> document unchanged, panel stays up.
        Send-GuardedChord $ed.Hwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
        $panel = Wait-PanelVisible ([uint32]$app.Process.Id) 5000
        Record-Result "test2-panel-opens-$($ed.Kind)" ($panel -ne [IntPtr]::Zero)
        if ($panel -ne [IntPtr]::Zero) {
            Start-Sleep -Milliseconds 250
            Send-GuardedKey $panel $VK_Q | Out-Null
            Start-Sleep -Milliseconds 100
            $docAfterKey = Read-EditorText $ed
            Record-Result "test2-keys-stay-in-panel-$($ed.Kind)" ($docAfterKey -eq 'teh cat')

            # Test 2b: click document, press shortcut again, type a letter -> reaches panel only.
            $r = [WinTest+RECT]::new()
            [WinTest]::GetWindowRect($ed.Hwnd, [ref]$r) | Out-Null
            Assert-StillQuiet
            [WinTest]::ClickPoint([int](($r.Left + $r.Right) / 2), [int](($r.Top + $r.Bottom) / 2)) | Out-Null
            Update-ExpectedInputTick
            Start-Sleep -Milliseconds 120
            Select-AllInEditor $ed
            Send-GuardedChord $ed.Hwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
            $panel2 = Wait-PanelVisible ([uint32]$app.Process.Id) 5000
            Start-Sleep -Milliseconds 200
            if ($panel2 -ne [IntPtr]::Zero) {
                Send-GuardedKey $panel2 $VK_Q | Out-Null
                Start-Sleep -Milliseconds 100
            }
            $docAfter2b = Read-EditorText $ed
            Record-Result "test2b-reopen-keys-in-panel-$($ed.Kind)" ($docAfter2b -eq 'teh cat')

            # Test 3: Esc closes panel and typing replaces selection with no click.
            Send-GuardedKey $panel2 $VK_ESCAPE | Out-Null
            $hid = Wait-PanelHidden $panel2 3000
            Start-Sleep -Milliseconds 150
            Send-GuardedKey $ed.Hwnd $VK_X | Out-Null
            Start-Sleep -Milliseconds 100
            $docAfterEsc = Read-EditorText $ed
            Record-Result "test3-esc-and-type-$($ed.Kind)" ($hid -and $docAfterEsc -eq 'x')

            # Reset text to 'teh cat' for Test 1 + Test 12.
            [WinTest]::SetClipboardUnicodeText('teh cat') | Out-Null
            Select-AllInEditor $ed
            Send-GuardedChord $ed.Hwnd @($VK_CONTROL) [uint16]0x56 | Out-Null
            Start-Sleep -Milliseconds 150
            Select-AllInEditor $ed

            # Test 1 + Test 12: accept with Return, press shortcut during paste -> exactly 'the cat', one paste.
            Send-GuardedChord $ed.Hwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
            $panel3 = Wait-PanelVisible ([uint32]$app.Process.Id) 5000
            Start-Sleep -Milliseconds 350
            Send-GuardedKey $panel3 $VK_RETURN | Out-Null
            # Test 12: press shortcut again immediately during the 600 ms paste window.
            Start-Sleep -Milliseconds 120
            Send-GuardedChord ([IntPtr]::Zero) @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
            Start-Sleep -Milliseconds 850
            $docFixed = Read-EditorText $ed
            Record-Result "test1-and-12-fix-and-guard-$($ed.Kind)" ($docFixed -eq 'the cat')
        }
    }

    # Tests 4 & 13: target changed while fix runs (delayed stub) -> second window unchanged,
    # panel appears without stealing keyboard, typing stays in second window, click panel + Esc closes it.
    Stop-AppAndFlushLog $app
    $app = $null
    $slowStub = Start-StubServer -StubExe $StubExe -OutDir (Join-Path $OutDir 'slow') -DelayMs 900
    $app = Start-AppUnderTest -AppExe $AppExe -StderrLogPath (Join-Path $OutDir 'app-refused.stderr.log') `
        -BaseUrl "$($slowStub.Origin)/echo/api/v1"

    $ed1 = Start-FreshNotepad (Join-Path $docsDir 't4-doc1.txt') 'teh cat'
    $ed2 = Start-FreshNotepad (Join-Path $docsDir 't4-doc2.txt') 'second'
    Select-AllInEditor $ed1
    Send-GuardedChord $ed1.Hwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
    $panel4 = Wait-PanelVisible ([uint32]$app.Process.Id) 5000
    Start-Sleep -Milliseconds 1200
    [WinTest]::SetForegroundWindow($ed2.Hwnd) | Out-Null
    Start-Sleep -Milliseconds 150
    if ($panel4 -ne [IntPtr]::Zero) {
        [WinTest]::SetForegroundWindow($panel4) | Out-Null
        Start-Sleep -Milliseconds 100
        Send-GuardedKey $panel4 $VK_RETURN | Out-Null
        [WinTest]::SetForegroundWindow($ed2.Hwnd) | Out-Null
        Start-Sleep -Milliseconds 350
        $ed2After = Read-EditorText $ed2
        Record-Result 'test4-second-window-unchanged' ($ed2After -eq 'second')

        # Test 13: type while refused panel is visible -> typing stays in ed2, then click panel and press Esc.
        Send-GuardedKey $ed2.Hwnd $VK_T | Out-Null
        Start-Sleep -Milliseconds 100
        $ed2Typed = Read-EditorText $ed2
        Record-Result 'test13-typing-stays-in-other-window' ($ed2Typed.Contains('t'))

        $pr = [WinTest+RECT]::new()
        if ([WinTest]::IsWindowVisible($panel4) -and [WinTest]::GetWindowRect($panel4, [ref]$pr)) {
            Assert-StillQuiet
            [WinTest]::ClickPoint([int](($pr.Left + $pr.Right) / 2), [int](($pr.Top + $pr.Bottom) / 2)) | Out-Null
            Update-ExpectedInputTick
            Start-Sleep -Milliseconds 120
            Send-GuardedKey $panel4 $VK_ESCAPE | Out-Null
            $closed = Wait-PanelHidden $panel4 3000
            Record-Result 'test13-click-and-esc-closes-panel' $closed
            Start-Sleep -Milliseconds 150
            $fgAfterClose = [WinTest]::GetForegroundWindow()
            Record-Result 'test13-close-without-keyboard-keeps-second-window' `
                ($fgAfterClose -eq $ed2.Hwnd) "fg=$fgAfterClose ed2=$($ed2.Hwnd) ed1=$($ed1.Hwnd)"
        } else {
            Record-Result 'test13-click-and-esc-closes-panel' $false 'panel_not_visible'
            Record-Result 'test13-close-without-keyboard-keeps-second-window' $false 'panel_not_visible'
        }
    }

    # Additional check: timed message panel closes on its own while user has switched to ed2 ->
    # Windows keeps ed2 in front (does not pull ed1 forward).
    Stop-AppAndFlushLog $app
    $app = $null
    $app = Start-AppUnderTest -AppExe $AppExe -StderrLogPath (Join-Path $OutDir 'app-autoclose.stderr.log') `
        -BaseUrl $echoUrl
    $edAuto1 = Start-FreshNotepad (Join-Path $docsDir 't13-auto1.txt') 'the cat'
    $edAuto2 = Start-FreshNotepad (Join-Path $docsDir 't13-auto2.txt') 'stay here'
    Select-AllInEditor $edAuto1
    Send-GuardedChord $edAuto1.Hwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
    $panelAuto = Wait-PanelVisible ([uint32]$app.Process.Id) 5000
    if ($panelAuto -ne [IntPtr]::Zero) {
        [WinTest]::SetForegroundWindow($edAuto2.Hwnd) | Out-Null
        $autoClosed = Wait-PanelHidden $panelAuto 5000
        Start-Sleep -Milliseconds 150
        $fgAfterAuto = [WinTest]::GetForegroundWindow()
        Record-Result 'test13-autoclose-without-keyboard-keeps-second-window' `
            ($autoClosed -and $fgAfterAuto -eq $edAuto2.Hwnd) `
            "closed=$autoClosed fg=$fgAfterAuto ed2=$($edAuto2.Hwnd) ed1=$($edAuto1.Hwnd)"
    } else {
        Record-Result 'test13-autoclose-without-keyboard-keeps-second-window' $false 'panel_not_visible'
    }
} finally {
    Stop-AppAndFlushLog $app
    Stop-OwnedProcesses
    Restore-InitialClipboard
}

Write-Note "DONE editing failed=$failed"
if ($failed -gt 0) { exit 1 }
exit 0
