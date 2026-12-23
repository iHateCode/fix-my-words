# Acceptance tests 1, 2, 2b, 3 and 12 in Notepad, Notepad++ and Edge; 4 and 13 across two windows.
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

# Opens the panel over the selected text. Zero, and a FAIL, if it does not take the keyboard.
function Open-Panel($Editor, [string]$Check) {
    Send-Shortcut $Editor.Hwnd
    $panel = Wait-Panel
    $ready = $panel -ne [IntPtr]::Zero -and (Wait-Foreground $panel 2000)
    Record-Result $Check $ready
    if (-not $ready) { return [IntPtr]::Zero }
    Start-Sleep -Milliseconds 400
    return $panel
}

function Test-OneEditor([string]$Kind) {
    $editor = Start-Editor $Kind 'editing' 'teh cat'
    Select-AllInEditor $editor

    # Test 2: the keys go to the panel, the document and its selection stay.
    $panel = Open-Panel $editor "test2-panel-has-keyboard-$Kind"
    if ($panel -eq [IntPtr]::Zero) { Close-EditorAndForget $editor; return }
    Send-GuardedKey $panel $VK_Q
    Start-Sleep -Milliseconds 150
    Record-Result "test2-keys-stay-in-panel-$Kind" ((Read-EditorText $editor) -ceq 'teh cat')
    Record-Result "test2-selection-survives-$Kind" (Test-EverythingSelected $editor)

    # Test 2b: click in the document, press the shortcut again, type a letter.
    Invoke-GuardedClick $editor.Hwnd @(@(0.5, 0.5), @(0.1, 0.8), @(0.9, 0.8), @(0.1, 0.3))
    Select-AllInEditor $editor
    $panel = Open-Panel $editor "test2b-panel-has-keyboard-again-$Kind"
    if ($panel -eq [IntPtr]::Zero) { Close-EditorAndForget $editor; return }
    Send-GuardedKey $panel $VK_Q
    Start-Sleep -Milliseconds 150
    Record-Result "test2b-reopen-keys-in-panel-$Kind" ((Read-EditorText $editor) -ceq 'teh cat')

    # Test 3: Esc, then typing replaces the selection with no click.
    Send-GuardedKey $panel $VK_ESCAPE
    $back = (Wait-PanelHidden $panel 3000) -and (Wait-Foreground $editor.Hwnd 2000)
    Record-Result "test3-esc-gives-the-keyboard-back-$Kind" $back
    if ($back) {
        Start-Sleep -Milliseconds 150
        Send-GuardedKey $editor.Hwnd $VK_X
        Start-Sleep -Milliseconds 150
        Record-Result "test3-typing-replaces-selection-$Kind" ((Read-EditorText $editor) -ceq 'x')
    }

    # Tests 1 and 12: accept, and press the shortcut again during the paste.
    Reset-EditorText $editor 'teh cat'
    Set-TestClipboardText 'BEFORE-12'
    $panel = Open-Panel $editor "test1-panel-has-keyboard-$Kind"
    if ($panel -eq [IntPtr]::Zero) { Close-EditorAndForget $editor; return }
    Send-GuardedKey $panel $VK_RETURN
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    # While the clipboard holds the fix, the paste is under way.
    while ([WinTest]::GetClipboardUnicodeText() -cne 'the cat' -and $sw.ElapsedMilliseconds -lt 600) {
        Start-Sleep -Milliseconds 5
    }
    $during = ([WinTest]::GetClipboardUnicodeText() -ceq 'the cat') -and (Wait-Foreground $editor.Hwnd 200)
    if ($during) { Send-ShortcutToAnyOwnedWindow }
    Start-Sleep -Milliseconds 1200
    Record-Result "test1-fix-pasted-$Kind" ((Read-EditorText $editor) -ceq 'the cat')
    if ($during) {
        # A second fix would have shown a panel.
        Record-Result "test12-no-second-fix-$Kind" ((Wait-Panel 800) -eq [IntPtr]::Zero)
    } else {
        Record-NotRun "test12-$Kind" 'the_paste_was_not_seen_in_time'
    }
    Close-EditorAndForget $editor
}

# Accepts, and moves to the second window as soon as the app has brought the first one forward. The
# app waits 80 ms after that before it looks again, so it must refuse.
function Test-TargetChanged {
    $first = Start-Editor 'notepad' 'first' 'teh cat'
    $second = Start-Editor 'notepad++' 'second' 'second'
    Select-AllInEditor $first
    $panel = Open-Panel $first 'test4-panel-has-keyboard'
    if ($panel -eq [IntPtr]::Zero) { return }
    Set-OwnedForeground $second.Hwnd
    Start-Sleep -Milliseconds 300
    Set-OwnedForeground $panel
    Send-GuardedKey $panel $VK_RETURN
    if (-not (Wait-Foreground $first.Hwnd 1000)) { Record-NotRun 'test4' 'first_window_not_brought_forward'; return }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $null = [WinTest]::SetForegroundWindow($second.Hwnd)
    if (-not (Wait-Foreground $second.Hwnd 200) -or $sw.ElapsedMilliseconds -gt 50) {
        Record-NotRun 'test4' 'could_not_move_away_in_time'
        return
    }
    Start-Sleep -Milliseconds 1200
    Record-Result 'test4-first-window-unchanged' ((Read-EditorText $first) -ceq 'teh cat')
    Record-Result 'test4-second-window-unchanged' ((Read-EditorText $second) -ceq 'second')
    $panel = Wait-Panel 2000
    $offered = $panel -ne [IntPtr]::Zero -and (Get-PanelNames $panel) -ccontains 'Copy'
    Record-Result 'test4-copy-offered' $offered
    if ($panel -eq [IntPtr]::Zero) { return }

    # Test 13: the panel does not take the keyboard; after a click, Esc closes it.
    Record-Result 'test13-panel-leaves-the-keyboard' ([WinTest]::GetForegroundWindow() -eq $second.Hwnd)
    Send-GuardedKey $second.Hwnd $VK_T
    Start-Sleep -Milliseconds 150
    $typed = Read-EditorText $second
    Record-Result 'test13-typing-stays-in-other-window' ($typed.Length -eq 7 -and $typed.Contains('t'))
    # Near the top left is the heading, clear of every button.
    Invoke-GuardedClick $panel @(@(0.15, 0.08), @(0.3, 0.08))
    if (-not (Wait-Foreground $panel 1000)) { Record-Result 'test13-click-gives-panel-the-keyboard' $false; return }
    Send-GuardedKey $panel $VK_ESCAPE
    Record-Result 'test13-click-and-esc-closes-panel' (Wait-PanelHidden $panel 3000)
    Start-Sleep -Milliseconds 300
    Record-Result 'test13-close-keeps-second-window' ([WinTest]::GetForegroundWindow() -eq $second.Hwnd)
}

# A message that closes by itself, while the person is in another window, must not pull theirs back.
function Test-SelfClosingMessage {
    $first = Start-Editor 'notepad' 'auto' 'the cat'
    $second = Start-Editor 'notepad++' 'auto-other' 'stay here'
    Select-AllInEditor $first
    Send-Shortcut $first.Hwnd
    $panel = Wait-Panel
    if ($panel -eq [IntPtr]::Zero) { Record-Result 'test13-self-closing-message-appears' $false; return }
    Set-OwnedForeground $second.Hwnd
    Record-Result 'test13-message-closes-by-itself' (Wait-PanelHidden $panel 5000)
    Start-Sleep -Milliseconds 300
    Record-Result 'test13-self-close-keeps-second-window' ([WinTest]::GetForegroundWindow() -eq $second.Hwnd)
}

Invoke-TestPart $OutDir $AppExe $StubExe {
    $echo = "$(Start-StubServer)/echo/api/v1"
    Start-AppUnderTest 'editing' $echo

    Test-OneEditor 'notepad'
    if (Find-NotepadPlusPlus) { Test-OneEditor 'notepad++' } else { Record-NotRun 'editing-notepad++' 'not_installed' }
    if (Find-Edge) { Test-OneEditor 'edge' } else { Record-NotRun 'editing-edge' 'not_installed' }

    # Two windows come from two programs: Windows 11 Notepad may open a second file as a tab.
    if (Find-NotepadPlusPlus) {
        Test-TargetChanged
        foreach ($editor in @($script:Editors)) { Close-EditorAndForget $editor }
        Stop-AppUnderTest
        Start-AppUnderTest 'autoclose' $echo
        Test-SelfClosingMessage
    } else {
        Record-NotRun 'test4-and-13' 'needs_notepad++_as_second_window'
    }
}
