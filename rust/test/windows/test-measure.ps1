# Acceptance test 10: memory (Private Bytes against the mark, with the working set) and the time from
# the shortcut to the panel, 20 openings per way of reading.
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

function Record-Memory([string]$Name) {
    $process = $script:App.Process
    $process.Refresh()
    Record-Result $Name ($process.PrivateMemorySize64 -lt 135MB) `
        "private_bytes=$($process.PrivateMemorySize64) working_set=$($process.WorkingSet64)"
}

function Close-Panel([IntPtr]$Panel) {
    if (-not (Wait-Foreground $Panel 2000)) { Stop-NotRun 'panel_does_not_have_the_keyboard' }
    Start-Sleep -Milliseconds 200
    Send-GuardedKey $Panel $VK_ESCAPE
    if (-not (Wait-PanelHidden $Panel 3000)) { Stop-NotRun 'panel_did_not_close' }
    Start-Sleep -Milliseconds 150
}

function Measure-Openings($Editor, [string]$Label, [int]$Rounds = 20) {
    $times = New-Object System.Collections.Generic.List[double]
    for ($i = 1; $i -le $Rounds; $i++) {
        Select-AllInEditor $Editor
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        Send-Shortcut $Editor.Hwnd
        $panel = Wait-Panel 5000 1
        $sw.Stop()
        if ($panel -eq [IntPtr]::Zero) { Record-Result "timing-$Label" $false "no_panel_in_round=$i"; return }
        $times.Add($sw.Elapsed.TotalMilliseconds)
        Close-Panel $panel
    }
    $sorted = @($times | Sort-Object)
    $median = [math]::Round(($sorted[$Rounds / 2 - 1] + $sorted[$Rounds / 2]) / 2.0, 2)
    $worst = [math]::Round($sorted[$Rounds - 1], 2)
    Record-Result "timing-$Label" ($worst -lt 300.0) "rounds=$Rounds median_ms=$median worst_ms=$worst"
}

Invoke-TestPart $OutDir $AppExe $StubExe {
    Start-AppUnderTest 'measure' "$(Start-StubServer)/echo/api/v1" $Renderer
    Wait-Quietly 3
    Record-Memory 'memory-idle-before'

    $editor = Start-Editor 'notepad' 'measure' 'teh cat sat on teh mat'
    Select-AllInEditor $editor
    Send-Shortcut $editor.Hwnd
    $panel = Wait-Panel
    if ($panel -eq [IntPtr]::Zero) {
        Record-Result 'memory-panel-open' $false 'no_panel'
    } else {
        Wait-Quietly 3
        Record-Memory 'memory-panel-open'
        Close-Panel $panel
        Wait-Quietly 3
        Record-Memory 'memory-idle-after'
    }

    Measure-Openings $editor 'notepad-uia'
    Close-EditorAndForget $editor

    if (Find-NotepadPlusPlus) {
        $npp = Start-Editor 'notepad++' 'measure-npp' 'teh cat sat on teh mat'
        Measure-Openings $npp 'notepadpp-copy'
    } else {
        Record-NotRun 'timing-notepadpp-copy' 'not_installed'
    }
}
