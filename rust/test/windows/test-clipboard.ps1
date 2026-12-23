# Acceptance tests 5, 6, 11, 14: clipboard preservation, busy clipboard refusal, quit-during-paste, and post-fix copy responsiveness.
param(
    [Parameter(Mandatory = $true)][string]$TestDir,
    [Parameter(Mandatory = $true)][string]$AppExe,
    [Parameter(Mandatory = $true)][string]$StubExe,
    [string]$OutDir = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

if (-not $OutDir) { $OutDir = Join-Path $TestDir 'results-clipboard' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
Initialize-TestRun (Join-Path $OutDir 'summary.txt')

$VK_CONTROL = [uint16]0x11
$VK_SHIFT   = [uint16]0x10
$VK_F9      = [uint16]0x78
$VK_RETURN  = [uint16]0x0D
$VK_A       = [uint16]0x41
$VK_C       = [uint16]0x43
$VK_V       = [uint16]0x56

$failed = 0
$app = $null

function Record-Result([string]$Name, [bool]$Passed, [string]$Detail = '') {
    $status = if ($Passed) { 'PASS' } else { 'FAIL' }
    Write-Note "$status $Name $Detail"
    if (-not $Passed) { $script:failed++ }
}

function Run-OneFixInNotepad($AppHandle, $NotepadHwnd) {
    [WinTest]::SetForegroundWindow($NotepadHwnd) | Out-Null
    Start-Sleep -Milliseconds 120
    Send-GuardedChord $NotepadHwnd @($VK_CONTROL) $VK_A | Out-Null
    Start-Sleep -Milliseconds 100
    Send-GuardedChord $NotepadHwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
    $panel = Wait-PanelVisible ([uint32]$AppHandle.Process.Id) 5000
    if ($panel -eq [IntPtr]::Zero) { return $false }
    Start-Sleep -Milliseconds 350
    Send-GuardedKey $panel $VK_RETURN | Out-Null
    Start-Sleep -Milliseconds 900
    return $true
}

function Reset-NotepadText($NotepadHwnd, [string]$Text) {
    $saved = [WinTest]::GetClipboardUnicodeText()
    [WinTest]::SetClipboardUnicodeText($Text) | Out-Null
    [WinTest]::SetForegroundWindow($NotepadHwnd) | Out-Null
    Start-Sleep -Milliseconds 100
    Send-GuardedChord $NotepadHwnd @($VK_CONTROL) $VK_A | Out-Null
    Start-Sleep -Milliseconds 80
    Send-GuardedChord $NotepadHwnd @($VK_CONTROL) $VK_V | Out-Null
    Start-Sleep -Milliseconds 120
    if ($null -ne $saved) { [WinTest]::SetClipboardUnicodeText($saved) | Out-Null }
}

try {
    Assert-NoRustDeskSession
    Assert-CleanDesktop
    Wait-IdleAndCaptureBaseline
    Save-InitialClipboard

    $docsDir = Join-Path $TestDir 'docs'
    New-Item -ItemType Directory -Force -Path $docsDir | Out-Null
    $docPath = Join-Path $docsDir 't-clip-notepad.txt'
    [System.IO.File]::WriteAllText($docPath, 'teh cat', [System.Text.UTF8Encoding]::new($false))

    $stub = Start-StubServer -StubExe $StubExe -OutDir $OutDir -DelayMs 0
    $app = Start-AppUnderTest -AppExe $AppExe -StderrLogPath (Join-Path $OutDir 'app-clipboard.stderr.log') `
        -BaseUrl "$($stub.Origin)/echo/api/v1"

    $np = Start-Process -FilePath 'notepad.exe' -ArgumentList $docPath -PassThru
    Register-OwnedPid $np.Id
    Start-Sleep -Milliseconds 700
    $npHwnd = [WinTest]::FindTopWindowByProcess([uint32]$np.Id, $true)
    if ($npHwnd -eq [IntPtr]::Zero) { throw 'Notepad window did not appear' }

    # Test 5a: Rich Text Format preserved across a fix.
    $rtfFmt = [WinTest]::RegisterClipboardFormatW('Rich Text Format')
    $rtfBytes = [System.Text.Encoding]::ASCII.GetBytes('{\rtf1\ansi {\b bold test}}')
    [WinTest]::SetClipboardBytes($rtfFmt, $rtfBytes) | Out-Null
    $ran5a = Run-OneFixInNotepad $app $npHwnd
    $rtfAfter = [WinTest]::GetClipboardFormatBytes($rtfFmt)
    $rtfMatch = ($null -ne $rtfAfter) -and ($rtfAfter.Length -eq $rtfBytes.Length)
    Record-Result 'test5-rtf-preserved' ($ran5a -and $rtfMatch -and (Get-UiaDocumentText $npHwnd) -eq 'the cat')

    # Test 5b: DIB image preserved across a fix (minimal valid 1x1 32-bit DIB).
    Reset-NotepadText $npHwnd 'teh cat'
    $dib = New-Object byte[] 44
    [System.BitConverter]::GetBytes([int]40).CopyTo($dib, 0)  # biSize
    [System.BitConverter]::GetBytes([int]1).CopyTo($dib, 4)   # biWidth
    [System.BitConverter]::GetBytes([int]1).CopyTo($dib, 8)   # biHeight
    [System.BitConverter]::GetBytes([int16]1).CopyTo($dib, 12) # biPlanes
    [System.BitConverter]::GetBytes([int16]32).CopyTo($dib, 14) # biBitCount
    [System.BitConverter]::GetBytes([int]4).CopyTo($dib, 20)  # biSizeImage
    $dib[40] = 0x11; $dib[41] = 0x22; $dib[42] = 0x33; $dib[43] = 0xFF
    [WinTest]::SetClipboardBytes(8u, $dib) | Out-Null # CF_DIB = 8
    $ran5b = Run-OneFixInNotepad $app $npHwnd
    $dibAfter = [WinTest]::GetClipboardFormatBytes(8u)
    $dibMatch = ($null -ne $dibAfter) -and ($dibAfter.Length -ge 44) -and ($dibAfter[40] -eq 0x11)
    Record-Result 'test5-image-dib-preserved' ($ran5b -and $dibMatch)

    # Test 5c: File list (CF_HDROP = 15) preserved across a fix.
    Reset-NotepadText $npHwnd 'teh cat'
    $sampleFile = Join-Path $docsDir 'clip-file.txt'
    [System.IO.File]::WriteAllText($sampleFile, 'ok', [System.Text.UTF8Encoding]::new($false))
    $pathBytes = [System.Text.Encoding]::Unicode.GetBytes($sampleFile + "`0`0")
    $hdrop = New-Object byte[] (20 + $pathBytes.Length)
    [System.BitConverter]::GetBytes([int]20).CopyTo($hdrop, 0) # pFiles offset
    [System.BitConverter]::GetBytes([int]1).CopyTo($hdrop, 16) # fWide = TRUE
    $pathBytes.CopyTo($hdrop, 20)
    [WinTest]::SetClipboardBytes(15u, $hdrop) | Out-Null # CF_HDROP = 15
    $ran5c = Run-OneFixInNotepad $app $npHwnd
    $hdropAfter = [WinTest]::GetClipboardFormatBytes(15u)
    $hdropMatch = ($null -ne $hdropAfter) -and ($hdropAfter.Length -eq $hdrop.Length)
    Record-Result 'test5-file-hdrop-preserved' ($ran5c -and $hdropMatch)

    # Test 6: Clipboard held open by another process while accepting -> unchanged, nothing pasted, Copy offered.
    Reset-NotepadText $npHwnd 'teh cat'
    [WinTest]::SetClipboardUnicodeText('KEEP-ME') | Out-Null
    [WinTest]::SetForegroundWindow($npHwnd) | Out-Null
    Start-Sleep -Milliseconds 100
    Send-GuardedChord $npHwnd @($VK_CONTROL) $VK_A | Out-Null
    Start-Sleep -Milliseconds 80
    Send-GuardedChord $npHwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
    $panel6 = Wait-PanelVisible ([uint32]$app.Process.Id) 5000
    Start-Sleep -Milliseconds 350

    $lockScript = @'
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class LockClip { [DllImport("user32.dll")] public static extern bool OpenClipboard(IntPtr h); [DllImport("user32.dll")] public static extern bool CloseClipboard(); }'
if ([LockClip]::OpenClipboard([IntPtr]::Zero)) {
    Start-Sleep -Milliseconds 2500
    [LockClip]::CloseClipboard() | Out-Null
}
'@
    $locker = Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile', '-Command', $lockScript) -WindowStyle Hidden -PassThru
    Register-OwnedPid $locker.Id
    Start-Sleep -Milliseconds 300
    if ($panel6 -ne [IntPtr]::Zero) {
        Send-GuardedKey $panel6 $VK_RETURN | Out-Null
    }
    $locker.WaitForExit(4000) | Out-Null
    Start-Sleep -Milliseconds 250
    $doc6 = Get-UiaDocumentText $npHwnd
    $clip6 = [WinTest]::GetClipboardUnicodeText()
    $panel6StillOpen = ($panel6 -ne [IntPtr]::Zero) -and [WinTest]::IsWindowVisible($panel6)
    Record-Result 'test6-busy-clipboard-refused' ($doc6 -eq 'teh cat' -and $clip6 -eq 'KEEP-ME' -and $panel6StillOpen)

    # Test 14: Copy in Notepad straight after a fix, and again 60 s later -> both finish at once.
    Reset-NotepadText $npHwnd 'teh cat'
    [WinTest]::SetClipboardUnicodeText('BEFORE-14') | Out-Null
    $null = Run-OneFixInNotepad $app $npHwnd
    [WinTest]::SetForegroundWindow($npHwnd) | Out-Null
    Start-Sleep -Milliseconds 100
    Send-GuardedChord $npHwnd @($VK_CONTROL) $VK_A | Out-Null
    $sw1 = [System.Diagnostics.Stopwatch]::StartNew()
    $seq1 = [WinTest]::GetClipboardSequenceNumber()
    Send-GuardedChord $npHwnd @($VK_CONTROL) $VK_C | Out-Null
    while ($sw1.ElapsedMilliseconds -lt 2000 -and [WinTest]::GetClipboardSequenceNumber() -eq $seq1) {
        Start-Sleep -Milliseconds 10
    }
    $fast1 = ($sw1.ElapsedMilliseconds -lt 500) -and ([WinTest]::GetClipboardUnicodeText() -eq 'the cat')
    Record-Result 'test14-copy-immediately-after-fix' $fast1 "ms=$($sw1.ElapsedMilliseconds)"

    # Wait 60 s in 5 s slices while checking idle/cursor/time guards.
    for ($s = 0; $s -lt 12; $s++) {
        Assert-StillQuiet
        Start-Sleep -Seconds 5
    }
    [WinTest]::SetForegroundWindow($npHwnd) | Out-Null
    Start-Sleep -Milliseconds 100
    Send-GuardedChord $npHwnd @($VK_CONTROL) $VK_A | Out-Null
    $sw2 = [System.Diagnostics.Stopwatch]::StartNew()
    $seq2 = [WinTest]::GetClipboardSequenceNumber()
    Send-GuardedChord $npHwnd @($VK_CONTROL) $VK_C | Out-Null
    while ($sw2.ElapsedMilliseconds -lt 2000 -and [WinTest]::GetClipboardSequenceNumber() -eq $seq2) {
        Start-Sleep -Milliseconds 10
    }
    $fast2 = ($sw2.ElapsedMilliseconds -lt 500) -and ([WinTest]::GetClipboardUnicodeText() -eq 'the cat')
    Record-Result 'test14-copy-one-minute-later' $fast2 "ms=$($sw2.ElapsedMilliseconds)"

    # Test 11: Accept, then request clean Quit within 600 ms -> old clipboard restored and process exits.
    Reset-NotepadText $npHwnd 'teh cat'
    [WinTest]::SetClipboardUnicodeText('RESTORE-ON-QUIT') | Out-Null
    [WinTest]::SetForegroundWindow($npHwnd) | Out-Null
    Start-Sleep -Milliseconds 100
    Send-GuardedChord $npHwnd @($VK_CONTROL) $VK_A | Out-Null
    Send-GuardedChord $npHwnd @($VK_CONTROL, $VK_SHIFT) $VK_F9 | Out-Null
    $panel11 = Wait-PanelVisible ([uint32]$app.Process.Id) 5000
    Start-Sleep -Milliseconds 350
    if ($panel11 -ne [IntPtr]::Zero) {
        Send-GuardedKey $panel11 $VK_RETURN | Out-Null
        Start-Sleep -Milliseconds 200
        $app.Process.CloseMainWindow() | Out-Null
        $exited = $app.Process.WaitForExit(3000)
        $clip11 = [WinTest]::GetClipboardUnicodeText()
        Record-Result 'test11-quit-during-paste-restores-clipboard' ($exited -and $clip11 -eq 'RESTORE-ON-QUIT')
    } else {
        Record-Result 'test11-quit-during-paste-restores-clipboard' $false 'panel_not_visible'
    }
} finally {
    Stop-AppAndFlushLog $app
    Stop-OwnedProcesses
    Restore-InitialClipboard
}

Write-Note "DONE clipboard failed=$failed"
if ($failed -gt 0) { exit 1 }
exit 0
