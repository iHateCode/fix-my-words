# Shared helpers and safety guards for Windows screen acceptance tests.
# Protections carried over from the Windows panel spike:
# - RustDesk active-viewer (--cm*) check
# - >= 60 s idle check + cursor/unexpected-input abort (exit 3 -> "not run")
# - 7-minute (420 s) wall-clock limit per run
# - Initial clipboard inspection, in-memory save (never logged), and guaranteed restore
# - Clean desktop check + only new temp documents + only script-owned PIDs closed
# - App stderr redirected to a log file (windowed subsystem has no console)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$script:MaxRunSeconds = 420
$script:IdleRequiredSeconds = 60.0
$script:RunStopwatch = [System.Diagnostics.Stopwatch]::StartNew()
$script:OwnedPids = [System.Collections.Generic.List[int]]::new()
$script:SavedClipboardMode = 'none'
$script:SavedClipboardText = $null
$script:ClipboardSaved = $false
$script:BaselineCursor = ''
$script:LastExpectedTick = [uint32]0
$script:SummaryFile = $null

if (-not ('WinTest' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class WinTest {
    [StructLayout(LayoutKind.Sequential)]
    public struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT { public int X; public int Y; }

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    public struct MOUSEINPUT {
        public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public UIntPtr dwExtraInfo;
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct KEYBDINPUT {
        public ushort wVk; public ushort wScan; public uint dwFlags; public uint time; public UIntPtr dwExtraInfo;
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct HARDWAREINPUT { public uint uMsg; public ushort wParamL; public ushort wParamH; }

    [StructLayout(LayoutKind.Explicit)]
    public struct INPUTUNION {
        [FieldOffset(0)] public MOUSEINPUT mi;
        [FieldOffset(0)] public KEYBDINPUT ki;
        [FieldOffset(0)] public HARDWAREINPUT hi;
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct INPUT { public uint type; public INPUTUNION u; }

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);
    [DllImport("kernel32.dll")] public static extern uint GetTickCount();
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT pt);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint nInputs, INPUT[] pInputs, int cbSize);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int SendMessage(IntPtr hWnd, uint Msg, int wParam, StringBuilder lParam);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr hWndParent, EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr hWnd, StringBuilder lpString, int nMaxCount);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")] public static extern bool OpenClipboard(IntPtr hWndNewOwner);
    [DllImport("user32.dll")] public static extern bool CloseClipboard();
    [DllImport("user32.dll")] public static extern bool EmptyClipboard();
    [DllImport("user32.dll")] public static extern uint EnumClipboardFormats(uint format);
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClipboardFormatNameW(uint format, StringBuilder lpszFormatName, int cchMaxCount);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern uint RegisterClipboardFormatW(string lpszFormat);
    [DllImport("user32.dll")] public static extern IntPtr GetClipboardData(uint uFormat);
    [DllImport("user32.dll")] public static extern IntPtr SetClipboardData(uint uFormat, IntPtr hMem);
    [DllImport("kernel32.dll")] public static extern IntPtr GlobalAlloc(uint uFlags, UIntPtr dwBytes);
    [DllImport("kernel32.dll")] public static extern IntPtr GlobalFree(IntPtr hMem);
    [DllImport("kernel32.dll")] public static extern IntPtr GlobalLock(IntPtr hMem);
    [DllImport("kernel32.dll")] public static extern bool GlobalUnlock(IntPtr hMem);
    [DllImport("kernel32.dll")] public static extern UIntPtr GlobalSize(IntPtr hMem);

    public static uint GetLastInputTick() {
        LASTINPUTINFO lii = new LASTINPUTINFO();
        lii.cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO));
        return GetLastInputInfo(ref lii) ? lii.dwTime : 0;
    }

    public static double GetIdleSeconds() {
        LASTINPUTINFO lii = new LASTINPUTINFO();
        lii.cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO));
        if (!GetLastInputInfo(ref lii)) return -1.0;
        return unchecked(GetTickCount() - lii.dwTime) / 1000.0;
    }

    public static string GetCursorKey() {
        POINT pt;
        return GetCursorPos(out pt) ? (pt.X + "," + pt.Y) : "err";
    }

    public static bool TryOpenClipboard() {
        for (int i = 0; i < 10; i++) {
            if (OpenClipboard(IntPtr.Zero)) return true;
            System.Threading.Thread.Sleep(30);
        }
        return false;
    }

    public static uint[] GetClipboardFormatIds() {
        if (!TryOpenClipboard()) return new uint[] { 0xFFFFFFFFu };
        List<uint> list = new List<uint>();
        try {
            uint fmt = 0;
            while ((fmt = EnumClipboardFormats(fmt)) != 0) list.Add(fmt);
        } finally {
            CloseClipboard();
        }
        return list.ToArray();
    }

    public static string GetClipboardFormatNameById(uint fmt) {
        StringBuilder sb = new StringBuilder(256);
        int n = GetClipboardFormatNameW(fmt, sb, sb.Capacity);
        return n > 0 ? sb.ToString() : "";
    }

    public static string GetClipboardUnicodeText() {
        if (!TryOpenClipboard()) return null;
        try {
            IntPtr h = GetClipboardData(13);
            if (h == IntPtr.Zero) return null;
            IntPtr p = GlobalLock(h);
            if (p == IntPtr.Zero) return null;
            try { return Marshal.PtrToStringUni(p); }
            finally { GlobalUnlock(h); }
        } finally {
            CloseClipboard();
        }
    }

    public static byte[] GetClipboardFormatBytes(uint fmt) {
        if (!TryOpenClipboard()) return null;
        try {
            IntPtr h = GetClipboardData(fmt);
            if (h == IntPtr.Zero) return null;
            ulong sz = GlobalSize(h).ToUInt64();
            if (sz == 0 || sz > 50UL * 1024UL * 1024UL) return null;
            IntPtr p = GlobalLock(h);
            if (p == IntPtr.Zero) return null;
            try {
                byte[] buf = new byte[(int)sz];
                Marshal.Copy(p, buf, 0, buf.Length);
                return buf;
            } finally {
                GlobalUnlock(h);
            }
        } finally {
            CloseClipboard();
        }
    }

    public static bool SetClipboardBytes(uint fmt, byte[] bytes) {
        if (!TryOpenClipboard()) return false;
        try {
            EmptyClipboard();
            IntPtr hGlobal = GlobalAlloc(0x0002, (UIntPtr)bytes.Length);
            if (hGlobal == IntPtr.Zero) return false;
            IntPtr p = GlobalLock(hGlobal);
            if (p == IntPtr.Zero) { GlobalFree(hGlobal); return false; }
            Marshal.Copy(bytes, 0, p, bytes.Length);
            GlobalUnlock(hGlobal);
            if (SetClipboardData(fmt, hGlobal) == IntPtr.Zero) {
                GlobalFree(hGlobal);
                return false;
            }
            return true;
        } finally {
            CloseClipboard();
        }
    }

    public static bool SetClipboardUnicodeText(string text) {
        if (text == null) {
            if (!TryOpenClipboard()) return false;
            try { return EmptyClipboard(); }
            finally { CloseClipboard(); }
        }
        return SetClipboardBytes(13, Encoding.Unicode.GetBytes(text + "\0"));
    }

    public static IntPtr FindTopWindowByProcess(uint pid, bool requireVisible) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => {
            if (requireVisible && !IsWindowVisible(h)) return true;
            uint p;
            GetWindowThreadProcessId(h, out p);
            if (p == pid) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr FindChildByClass(IntPtr parent, string className) {
        IntPtr found = IntPtr.Zero;
        EnumChildWindows(parent, (h, l) => {
            StringBuilder sb = new StringBuilder(128);
            GetClassNameW(h, sb, sb.Capacity);
            if (sb.ToString() == className) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static string GetScintillaText(IntPtr sci) {
        int len = (int)SendMessageW(sci, 0x000E, IntPtr.Zero, IntPtr.Zero);
        if (len <= 0) return "";
        StringBuilder sb = new StringBuilder(len + 2);
        SendMessage(sci, 0x000D, sb.Capacity, sb);
        return sb.ToString();
    }

    public static void SetScintillaSel(IntPtr sci, int start, int end) {
        SendMessageW(sci, 2160, (IntPtr)start, (IntPtr)end);
    }

    public static int GetScintillaSelStart(IntPtr sci) { return (int)SendMessageW(sci, 2143, IntPtr.Zero, IntPtr.Zero); }
    public static int GetScintillaSelEnd(IntPtr sci) { return (int)SendMessageW(sci, 2145, IntPtr.Zero, IntPtr.Zero); }

    private static INPUT MakeKey(ushort vk, bool up) {
        INPUT inp = new INPUT();
        inp.type = 1;
        inp.u.ki.wVk = vk;
        inp.u.ki.dwFlags = up ? 2u : 0u;
        return inp;
    }

    public static uint SendChord(ushort[] mods, ushort vk) {
        INPUT[] inputs = new INPUT[mods.Length * 2 + 2];
        int idx = 0;
        foreach (ushort m in mods) inputs[idx++] = MakeKey(m, false);
        inputs[idx++] = MakeKey(vk, false);
        inputs[idx++] = MakeKey(vk, true);
        for (int i = mods.Length - 1; i >= 0; i--) inputs[idx++] = MakeKey(mods[i], true);
        return SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(INPUT)));
    }

    public static uint SendKey(ushort vk) {
        INPUT[] inputs = new INPUT[] { MakeKey(vk, false), MakeKey(vk, true) };
        return SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(INPUT)));
    }

    public static uint ClickPoint(int x, int y) {
        SetCursorPos(x, y);
        INPUT down = new INPUT(); down.type = 0; down.u.mi.dwFlags = 0x0002; // MOUSEEVENTF_LEFTDOWN
        INPUT up = new INPUT(); up.type = 0; up.u.mi.dwFlags = 0x0004;     // MOUSEEVENTF_LEFTUP
        return SendInput(2, new INPUT[] { down, up }, Marshal.SizeOf(typeof(INPUT)));
    }
}
"@
}

function Initialize-TestRun([string]$SummaryPath) {
    $script:SummaryFile = $SummaryPath
    $dir = Split-Path -Parent $SummaryPath
    if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    Remove-Item -Force -ErrorAction SilentlyContinue $SummaryPath
    $script:RunStopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    $script:OwnedPids.Clear()
    $script:ClipboardSaved = $false
}

function Write-Note([string]$Message) {
    $ts = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
    $line = "$ts $Message"
    Write-Output $line
    if ($script:SummaryFile) {
        $line | Out-File -FilePath $script:SummaryFile -Append -Encoding utf8
    }
}

function Assert-WithinTimeLimit {
    if ($script:RunStopwatch.Elapsed.TotalSeconds -gt $script:MaxRunSeconds) {
        Write-Note "ABORT time_limit_exceeded seconds=$([math]::Round($script:RunStopwatch.Elapsed.TotalSeconds, 1))"
        throw [System.TimeoutException]::new('7-minute test time limit exceeded')
    }
}

function Assert-NoRustDeskSession {
    $procs = Get-CimInstance Win32_Process -Filter "Name LIKE '%rustdesk%'" -ErrorAction SilentlyContinue
    $active = @($procs | Where-Object { $_.CommandLine -match '--cm' })
    Write-Note "RUSTDESK_CM=$($active.Count)"
    if ($active.Count -gt 0) {
        Write-Note 'ABORT rustdesk_active_session'
        exit 3
    }
}

function Assert-CleanDesktop {
    foreach ($name in @('fix-my-words-poc', 'stub_openrouter', 'notepad', 'notepad++', 'msedge')) {
        $existing = @(Get-Process -Name $name -ErrorAction SilentlyContinue)
        if ($existing.Count -gt 0) {
            Write-Note "ABORT pre_existing_process name=$name count=$($existing.Count)"
            exit 3
        }
    }
}

function Wait-IdleAndCaptureBaseline {
    $idle = [WinTest]::GetIdleSeconds()
    Write-Note "IDLE_CHECK seconds=$([math]::Round($idle, 2))"
    if ($idle -lt $script:IdleRequiredSeconds) {
        Write-Note "ABORT not_idle seconds=$([math]::Round($idle, 2)) required=$($script:IdleRequiredSeconds)"
        exit 3
    }
    $script:BaselineCursor = [WinTest]::GetCursorKey()
    $script:LastExpectedTick = [WinTest]::GetLastInputTick()
}

function Assert-StillQuiet {
    Assert-WithinTimeLimit
    $cur = [WinTest]::GetCursorKey()
    if ($script:BaselineCursor -and $cur -ne $script:BaselineCursor) {
        Write-Note "ABORT cursor_moved before=$($script:BaselineCursor) now=$cur"
        exit 3
    }
    $tick = [WinTest]::GetLastInputTick()
    if ($script:LastExpectedTick -ne 0 -and $tick -ne $script:LastExpectedTick) {
        Write-Note "ABORT unexpected_human_input expected_tick=$($script:LastExpectedTick) now=$tick"
        exit 3
    }
}

function Update-ExpectedInputTick {
    Start-Sleep -Milliseconds 15
    $script:BaselineCursor = [WinTest]::GetCursorKey()
    $script:LastExpectedTick = [WinTest]::GetLastInputTick()
}

function Save-InitialClipboard {
    $ids = [WinTest]::GetClipboardFormatIds()
    Write-Note "CLIPBOARD_INITIAL format_ids=$($ids -join ',')"
    if ($ids.Length -eq 1 -and $ids[0] -eq 0xFFFFFFFFu) {
        Write-Note 'CLIPBOARD_ABORT reason=clipboard_locked'
        exit 3
    }
    if ($ids.Length -eq 0) {
        $script:SavedClipboardMode = 'empty'
        $script:SavedClipboardText = $null
        $script:ClipboardSaved = $true
        return
    }
    $allowedTextIds = @(1u, 7u, 13u, 16u)
    foreach ($id in $ids) {
        if ($allowedTextIds -contains $id) { continue }
        $fmtName = [WinTest]::GetClipboardFormatNameById($id)
        if ($fmtName -eq 'dyn.com.rustdesk.owner') { continue }
        Write-Note "CLIPBOARD_ABORT reason=non_text_format id=$id"
        exit 3
    }
    if ($ids -contains 13u) {
        $text = [WinTest]::GetClipboardUnicodeText()
        if ($null -eq $text) {
            Write-Note 'CLIPBOARD_ABORT reason=null_text_read'
            exit 3
        }
        $script:SavedClipboardMode = 'text-only'
        $script:SavedClipboardText = $text
        $script:ClipboardSaved = $true
    } else {
        $script:SavedClipboardMode = 'empty'
        $script:SavedClipboardText = $null
        $script:ClipboardSaved = $true
    }
}

function Restore-InitialClipboard {
    if (-not $script:ClipboardSaved) { return }
    $ok = if ($script:SavedClipboardMode -eq 'text-only') {
        [WinTest]::SetClipboardUnicodeText($script:SavedClipboardText)
    } else {
        [WinTest]::SetClipboardUnicodeText($null)
    }
    Write-Note "CLIPBOARD_RESTORED mode=$($script:SavedClipboardMode) ok=$ok"
}

function Register-OwnedPid([int]$ProcessId) {
    if ($ProcessId -gt 0 -and -not $script:OwnedPids.Contains($ProcessId)) {
        $script:OwnedPids.Add($ProcessId)
    }
}

function Stop-OwnedProcesses {
    for ($i = $script:OwnedPids.Count - 1; $i -ge 0; $i--) {
        $ownedPid = $script:OwnedPids[$i]
        try {
            $proc = Get-Process -Id $ownedPid -ErrorAction SilentlyContinue
            if ($proc -and -not $proc.HasExited) {
                $proc.CloseMainWindow() | Out-Null
                if (-not $proc.WaitForExit(1500)) {
                    Stop-Process -Id $ownedPid -Force -ErrorAction SilentlyContinue
                }
            }
        } catch {}
    }
    $script:OwnedPids.Clear()
}

function Start-StubServer([string]$StubExe, [string]$OutDir, [int]$DelayMs = 0) {
    $stdoutPath = Join-Path $OutDir 'stub-stdout.log'
    $stderrPath = Join-Path $OutDir 'stub-stderr.log'
    Remove-Item -Force -ErrorAction SilentlyContinue $stdoutPath, $stderrPath
    $argsList = @('--port', '0')
    if ($DelayMs -gt 0) { $argsList += @('--delay-ms', "$DelayMs") }
    $proc = Start-Process -FilePath $StubExe -ArgumentList $argsList `
        -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath `
        -WindowStyle Hidden -PassThru
    Register-OwnedPid $proc.Id

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt 5000) {
        if (Test-Path $stdoutPath) {
            $first = Get-Content -Path $stdoutPath -TotalCount 1 -ErrorAction SilentlyContinue
            if ($first -match '^listening (http://127\.0\.0\.1:\d+)$') {
                return [PSCustomObject]@{ Process = $proc; Origin = $Matches[1] }
            }
        }
        Start-Sleep -Milliseconds 50
    }
    throw 'stub_openrouter did not report listening address within 5 s'
}

function Start-AppUnderTest(
    [string]$AppExe,
    [string]$StderrLogPath,
    [string]$BaseUrl = '',
    [string]$Renderer = 'winit-software'
) {
    Remove-Item -Force -ErrorAction SilentlyContinue $StderrLogPath
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $AppExe
    $psi.UseShellExecute = $false
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardOutput = $true
    $psi.CreateNoWindow = $true
    $psi.EnvironmentVariables['SLINT_BACKEND'] = $Renderer
    if ($BaseUrl) {
        $psi.EnvironmentVariables['FMW_POC_OPENROUTER_BASE_URL'] = $BaseUrl
    } else {
        $psi.EnvironmentVariables.Remove('FMW_POC_OPENROUTER_BASE_URL')
    }

    $proc = [System.Diagnostics.Process]::new()
    $proc.StartInfo = $psi
    $null = $proc.Start()
    Register-OwnedPid $proc.Id

    # Mirror stderr asynchronously to file because windowed Windows binaries have no console.
    $errTask = $proc.StandardError.ReadToEndAsync()
    $outTask = $proc.StandardOutput.ReadToEndAsync()
    Start-Sleep -Milliseconds 400
    return [PSCustomObject]@{
        Process    = $proc
        StderrPath = $StderrLogPath
        StderrTask = $errTask
        StdoutTask = $outTask
    }
}

function Stop-AppAndFlushLog($AppHandle) {
    if (-not $AppHandle) { return }
    try {
        if (-not $AppHandle.Process.HasExited) {
            $AppHandle.Process.CloseMainWindow() | Out-Null
            if (-not $AppHandle.Process.WaitForExit(1500)) {
                Stop-Process -Id $AppHandle.Process.Id -Force -ErrorAction SilentlyContinue
                $AppHandle.Process.WaitForExit(1500) | Out-Null
            }
        }
    } catch {}
    try {
        $errText = if ($AppHandle.StderrTask.Wait(2000)) { $AppHandle.StderrTask.Result } else { '' }
        [System.IO.File]::WriteAllText($AppHandle.StderrPath, $errText, [System.Text.UTF8Encoding]::new($false))
    } catch {}
}

function Send-GuardedChord([IntPtr]$ExpectedHwnd, [uint16[]]$Mods, [uint16]$Vk) {
    Assert-StillQuiet
    $fg = [WinTest]::GetForegroundWindow()
    if ($ExpectedHwnd -ne [IntPtr]::Zero -and $fg -ne $ExpectedHwnd) {
        throw "Foreground mismatch before SendChord: expected=$ExpectedHwnd actual=$fg"
    }
    $sent = [WinTest]::SendChord($Mods, $Vk)
    Update-ExpectedInputTick
    return $sent
}

function Send-GuardedKey([IntPtr]$ExpectedHwnd, [uint16]$Vk) {
    Assert-StillQuiet
    $fg = [WinTest]::GetForegroundWindow()
    if ($ExpectedHwnd -ne [IntPtr]::Zero -and $fg -ne $ExpectedHwnd) {
        throw "Foreground mismatch before SendKey: expected=$ExpectedHwnd actual=$fg"
    }
    $sent = [WinTest]::SendKey($Vk)
    Update-ExpectedInputTick
    return $sent
}

function Wait-PanelVisible([uint32]$AppPid, [int]$TimeoutMs = 5000) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        Assert-WithinTimeLimit
        $hwnd = [WinTest]::FindTopWindowByProcess($AppPid, $true)
        if ($hwnd -ne [IntPtr]::Zero) { return $hwnd }
        Start-Sleep -Milliseconds 10
    }
    return [IntPtr]::Zero
}

function Wait-PanelHidden([IntPtr]$PanelHwnd, [int]$TimeoutMs = 5000) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        if (-not [WinTest]::IsWindowVisible($PanelHwnd)) { return $true }
        Start-Sleep -Milliseconds 10
    }
    return $false
}

function Get-UiaDocumentText([IntPtr]$WindowHwnd) {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($WindowHwnd)
    if ($null -eq $root) { return '' }
    $cond = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::IsTextPatternAvailableProperty, $true)
    $el = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
    if ($null -eq $el) { return '' }
    $pat = [System.Windows.Automation.TextPattern]$el.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
    return $pat.DocumentRange.GetText(-1).TrimEnd("`r", "`n")
}

function Get-UiaSelectionText([IntPtr]$WindowHwnd) {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($WindowHwnd)
    if ($null -eq $root) { return '' }
    $cond = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::IsTextPatternAvailableProperty, $true)
    $el = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
    if ($null -eq $el) { return '' }
    $pat = [System.Windows.Automation.TextPattern]$el.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
    $ranges = $pat.GetSelection()
    if ($ranges.Length -eq 0) { return '' }
    return $ranges[0].GetText(-1)
}
