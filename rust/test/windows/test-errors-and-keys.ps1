# Acceptance test 7: the stub's error answers show the message and button of shared/errors.json.
# Test 8 (keys) is not automated. Test 9 (leaks) searches all parts' logs, so it is in run-all.ps1.
param(
    [Parameter(Mandatory = $true)][string]$TestDir,
    [Parameter(Mandatory = $true)][string]$AppExe,
    [Parameter(Mandatory = $true)][string]$StubExe,
    [string]$OutDir = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')

if (-not $OutDir) { $OutDir = Join-Path $TestDir 'results-errors' }

Invoke-TestPart $OutDir $AppExe $StubExe {
    # The marker sentence is what test 9 looks for in the logs.
    $editor = Start-Editor 'notepad' 'errors' 'MARKER-SENTENCE-DO-NOT-LOG-918273'
    $stub = Start-StubServer

    $cases = @(
        @{ Route = 'http-401';   Message = "OpenRouter didn't accept your key."; Button = 'Open Settings' },
        @{ Route = 'http-402';   Message = 'Your OpenRouter credit or spending limit has run out.'; Button = 'Open OpenRouter' },
        @{ Route = 'http-429';   Message = "OpenRouter didn't answer."; Button = 'Retry' },
        @{ Route = 'empty-body'; Message = "OpenRouter didn't answer."; Button = 'Retry' }
    )
    foreach ($case in $cases) {
        Start-AppUnderTest $case.Route "$stub/$($case.Route)/api/v1"
        Select-AllInEditor $editor
        Send-Shortcut $editor.Hwnd
        $panel = Wait-Panel
        $names = @()
        if ($panel -ne [IntPtr]::Zero) {
            # A rate limit is tried again, with the backup model, before the message shows.
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            do {
                Start-Sleep -Milliseconds 300
                $names = Get-PanelNames $panel
            } while ($names -cnotcontains $case.Message -and $sw.ElapsedMilliseconds -lt 8000)
        }
        Record-Result "test7-$($case.Route)-message" ($names -ccontains $case.Message)
        Record-Result "test7-$($case.Route)-button" ($names -ccontains $case.Button)
        if ($panel -ne [IntPtr]::Zero) {
            Set-OwnedForeground $panel
            Send-GuardedKey $panel $VK_ESCAPE
            $null = Wait-PanelHidden $panel 3000
        }
        Stop-AppUnderTest
    }

    Record-NotRun 'test8-key-save-replace-remove' 'not_automated_do_it_by_hand_in_settings'
}
