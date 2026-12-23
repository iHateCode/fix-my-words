# Acceptance tests 5, 6, 11 and 14: the clipboard survives a fix, a clipboard that cannot be saved
# refuses the paste, Quit during a paste puts it back, and a copy straight after a fix is quick.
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

# Puts 'teh cat' back, selected. The clipboard is then free to be set for the test.
function Reset-Document($Editor) {
    Reset-EditorText $Editor 'teh cat'
}

# The panel over the selected text, with the keyboard. Zero, and a FAIL, otherwise.
function Open-Review($Editor, [string]$Check) {
    Send-Shortcut $Editor.Hwnd
    $panel = Wait-Panel
    if ($panel -eq [IntPtr]::Zero -or -not (Wait-Foreground $panel 2000)) {
        Record-Result $Check $false 'no_panel'
        return [IntPtr]::Zero
    }
    Start-Sleep -Milliseconds 400
    return $panel
}

function Invoke-Fix($Editor, [string]$Check) {
    $panel = Open-Review $Editor $Check
    if ($panel -eq [IntPtr]::Zero) { return $false }
    Send-GuardedKey $panel $VK_RETURN
    Start-Sleep -Milliseconds 1200
    return $true
}

# Byte for byte. Windows may round a memory block up, so anything past the end must be zero.
function Test-SameBytes([byte[]]$Expected, [byte[]]$Actual) {
    if ($null -eq $Actual -or $Actual.Length -lt $Expected.Length) { return $false }
    for ($i = 0; $i -lt $Actual.Length; $i++) {
        $wanted = 0
        if ($i -lt $Expected.Length) { $wanted = $Expected[$i] }
        if ($Actual[$i] -ne $wanted) { return $false }
    }
    return $true
}

function Test-FormSurvives($Editor, [string]$Check, [uint32]$Format, [byte[]]$Bytes) {
    Reset-Document $Editor
    Set-TestClipboard $Format $Bytes
    if (-not (Invoke-Fix $Editor $Check)) { return }
    Record-Result $Check ((Read-EditorText $Editor) -ceq 'the cat' -and
        (Test-SameBytes $Bytes ([WinTest]::GetClipboardFormatBytes($Format))))
}

# The refusal is shown in the panel, with Copy.
function Test-Refusal([IntPtr]$Panel) {
    if (-not [WinTest]::IsWindowVisible($Panel)) { return $false }
    $names = Get-PanelNames $Panel
    return ($names -ccontains "Nothing was pasted, because your clipboard couldn't be saved.") -and
        ($names -ccontains 'Copy')
}

function Close-Panel([IntPtr]$Panel) {
    if (-not [WinTest]::IsWindowVisible($Panel)) { return }
    Set-OwnedForeground $Panel
    Send-GuardedKey $Panel $VK_ESCAPE
    $null = Wait-PanelHidden $Panel 3000
}

# Explorer itself copies a file, in a window the script opened on a folder that holds nothing else.
function Test-ExplorerFile($Editor) {
    $name = New-TestName 'files'
    $folder = Join-Path $script:OutDir $name
    $null = New-Item -ItemType Directory -Path $folder
    $source = Join-Path $folder "$name.txt"
    [System.IO.File]::WriteAllText($source, 'ok')
    $shell = New-Object -ComObject Shell.Application
    Assert-StillQuiet
    $before = @($shell.Windows() | ForEach-Object { $_.HWND })
    Start-Process -FilePath 'explorer.exe' -ArgumentList "`"$folder`""
    $window = $null
    for ($i = 0; $i -lt 40 -and $null -eq $window; $i++) {
        Start-Sleep -Milliseconds 250
        foreach ($candidate in @($shell.Windows())) {
            try {
                if ($before -notcontains $candidate.HWND -and $candidate.Document.Folder.Self.Path -eq $folder) {
                    $window = $candidate
                }
            } catch {}
        }
    }
    if ($null -eq $window) { Record-NotRun 'test5-explorer-file' 'no_new_explorer_window'; return }
    $hwnd = [IntPtr][int64]$window.HWND
    try {
        # A window with a second tab would be shared with something that is not ours.
        if (@($shell.Windows() | Where-Object { $_.HWND -eq $window.HWND }).Count -ne 1) {
            Record-NotRun 'test5-explorer-file' 'explorer_window_has_other_tabs'
            return
        }
        Register-Window $hwnd ([WinTest]::ProcessOf($hwnd)) $name
        Reset-Document $Editor
        Set-OwnedForeground $hwnd
        # Select, deselect others, give focus, scroll into view.
        $window.Document.SelectItem($window.Document.Folder.ParseName("$name.txt"), 29)
        Start-Sleep -Milliseconds 300
        $sequence = [WinTest]::GetClipboardSequenceNumber()
        Send-GuardedChord $hwnd @($VK_CONTROL) $VK_C
        Start-Sleep -Milliseconds 700
        if ([WinTest]::GetClipboardSequenceNumber() -eq $sequence -or
            @([WinTest]::GetClipboardFormatIds()) -notcontains 15) {
            Record-NotRun 'test5-explorer-file' 'explorer_did_not_copy'
            return
        }
        $hdrop = [WinTest]::GetClipboardFormatBytes(15)
        Set-OwnedForeground $Editor.Hwnd
        if (-not (Invoke-Fix $Editor 'test5-explorer-file')) { return }
        Record-Result 'test5-explorer-file-list-preserved' ((Read-EditorText $Editor) -ceq 'the cat' -and
            (Test-SameBytes $hdrop ([WinTest]::GetClipboardFormatBytes(15))))
        # "Can be pasted afterwards": Explorer pastes a second copy into the same folder.
        Set-OwnedForeground $hwnd
        Send-GuardedChord $hwnd @($VK_CONTROL) $VK_V
        Start-Sleep -Milliseconds 1500
        $copies = @(Get-ChildItem -LiteralPath $folder -File | Where-Object { $_.FullName -ne $source })
        Record-Result 'test5-explorer-file-still-pastes' ($copies.Count -eq 1 -and
            [System.IO.File]::ReadAllText($copies[0].FullName) -ceq 'ok')
    } finally {
        try {
            if ($window.Document.Folder.Self.Path -eq $folder) { $window.Quit() }
        } catch {
            Write-Note 'WARNING the test Explorer window could not be closed'
        }
    }
}

Invoke-TestPart $OutDir $AppExe $StubExe {
    Start-AppUnderTest 'clipboard' "$(Start-StubServer)/echo/api/v1"
    $editor = Start-Editor 'notepad' 'clipboard' 'teh cat'

    # Test 5: rich text, an image, and a file copied by Explorer.
    $rtf = [System.Text.Encoding]::ASCII.GetBytes('{\rtf1\ansi {\b bold test}}')
    Test-FormSurvives $editor 'test5-rtf-preserved' ([WinTest]::RegisterClipboardFormatW('Rich Text Format')) $rtf

    # A 1 x 1, 32-bit device-independent bitmap (CF_DIB = 8).
    $dib = New-Object byte[] 44
    [System.BitConverter]::GetBytes([int]40).CopyTo($dib, 0)
    [System.BitConverter]::GetBytes([int]1).CopyTo($dib, 4)
    [System.BitConverter]::GetBytes([int]1).CopyTo($dib, 8)
    [System.BitConverter]::GetBytes([int16]1).CopyTo($dib, 12)
    [System.BitConverter]::GetBytes([int16]32).CopyTo($dib, 14)
    [System.BitConverter]::GetBytes([int]4).CopyTo($dib, 20)
    $dib[40] = 0x11; $dib[41] = 0x22; $dib[42] = 0x33; $dib[43] = 0xFF
    Test-FormSurvives $editor 'test5-image-preserved' 8 $dib

    Test-ExplorerFile $editor

    # Names of files whose data is not there to save (an email attachment): refuse, touch nothing.
    Reset-Document $editor
    $descriptorFormat = [WinTest]::RegisterClipboardFormatW('FileGroupDescriptorW')
    # FILEGROUPDESCRIPTORW with one entry: a 4-byte count, then 592 bytes with the name at offset 72.
    $descriptor = New-Object byte[] 596
    [System.BitConverter]::GetBytes([int]1).CopyTo($descriptor, 0)
    [System.Text.Encoding]::Unicode.GetBytes('attachment.txt').CopyTo($descriptor, 76)
    Set-TestClipboard $descriptorFormat $descriptor
    $sequence = [WinTest]::GetClipboardSequenceNumber()
    $panel = Open-Review $editor 'descriptor-without-file-list'
    if ($panel -ne [IntPtr]::Zero) {
        Send-GuardedKey $panel $VK_RETURN
        Start-Sleep -Milliseconds 1500
        Record-Result 'descriptor-nothing-pasted' ((Read-EditorText $editor) -ceq 'teh cat')
        Record-Result 'descriptor-clipboard-left-alone' ([WinTest]::GetClipboardSequenceNumber() -eq $sequence -and
            (Test-SameBytes $descriptor ([WinTest]::GetClipboardFormatBytes($descriptorFormat))))
        Record-Result 'descriptor-refusal-shown' (Test-Refusal $panel)
        Close-Panel $panel
    }

    # Test 6: this script holds the clipboard open while the person accepts.
    Reset-Document $editor
    Set-TestClipboardText 'KEEP-ME'
    $panel = Open-Review $editor 'test6-busy-clipboard'
    if ($panel -ne [IntPtr]::Zero) {
        if (-not [WinTest]::TryOpenClipboard([IntPtr]::Zero)) { Stop-NotRun 'clipboard_locked' }
        try {
            Send-GuardedKey $panel $VK_RETURN
            Start-Sleep -Milliseconds 1500
        } finally {
            $null = [WinTest]::CloseClipboard()
        }
        Start-Sleep -Milliseconds 300
        Record-Result 'test6-nothing-pasted' ((Read-EditorText $editor) -ceq 'teh cat')
        Record-Result 'test6-clipboard-unchanged' ([WinTest]::GetClipboardUnicodeText() -ceq 'KEEP-ME')
        Record-Result 'test6-copy-offered' (Test-Refusal $panel)
        Close-Panel $panel
    }

    # Test 14: copy straight after a fix, and again a minute later.
    Reset-Document $editor
    Set-TestClipboardText 'BEFORE-14'
    if (Invoke-Fix $editor 'test14-fix') {
        foreach ($when in @('immediately', 'a-minute-later')) {
            if ($when -eq 'a-minute-later') { Wait-Quietly 60 }
            Set-TestClipboardText 'BEFORE-14-COPY'
            Select-AllInEditor $editor
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            Send-GuardedChord $editor.Hwnd @($VK_CONTROL) $VK_C
            while ([WinTest]::GetClipboardUnicodeText() -cne 'the cat' -and $sw.ElapsedMilliseconds -lt 2000) {
                Start-Sleep -Milliseconds 10
            }
            Record-Result "test14-copy-$when" ($sw.ElapsedMilliseconds -lt 500) "ms=$($sw.ElapsedMilliseconds)"
        }
    }

    # Test 11: accept, then Quit from the tray while the paste is still under way. The app ends here.
    Reset-Document $editor
    Set-TestClipboardText 'RESTORE-ON-QUIT'
    $panel = Open-Review $editor 'test11-quit-during-paste'
    if ($panel -ne [IntPtr]::Zero) {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        Send-GuardedKey $panel $VK_RETURN
        while ([WinTest]::GetClipboardUnicodeText() -cne 'the cat' -and $sw.ElapsedMilliseconds -lt 600) {
            Start-Sleep -Milliseconds 5
        }
        $seen = @{}
        $result = Invoke-TrayQuit {
            $seen.Ms = $sw.ElapsedMilliseconds
            $seen.Pasting = [WinTest]::GetClipboardUnicodeText() -ceq 'the cat'
        }
        if ($result -eq 'no_menu' -or -not $seen.Pasting -or $seen.Ms -gt 600) {
            Record-NotRun 'test11' 'quit_could_not_be_chosen_during_the_paste'
        } else {
            Record-Result 'test11-process-gone' ($result -eq 'quit') "quit_chosen_ms=$($seen.Ms)"
            Record-Result 'test11-clipboard-back' ([WinTest]::GetClipboardUnicodeText() -ceq 'RESTORE-ON-QUIT')
        }
        Save-AppLog
    }
}
