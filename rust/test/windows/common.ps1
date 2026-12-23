# Shared helpers and safety guards for the Windows screen tests. Windows PowerShell 5.1.
#
# This PC holds a person's live notes. One rule runs through everything here: when the script is not
# sure whose window, clipboard or process something is, it stops, touches nothing and says "not run".
#
# Exit codes of a part: 0 all checks passed; 1 a check failed; 3 the run was cut short (worth trying
# again); 4 nothing failed, but some checks were not run.

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$script:MaxRunSeconds = 420
$script:IdleRequiredSeconds = 60.0
$script:PanelTitle = 'Fix My Words'

$VK_CONTROL = [uint16]0x11
$VK_SHIFT   = [uint16]0x10
$VK_RETURN  = [uint16]0x0D
$VK_ESCAPE  = [uint16]0x1B
$VK_UP      = [uint16]0x26
$VK_F9      = [uint16]0x78
$VK_A       = [uint16]0x41
$VK_C       = [uint16]0x43
$VK_Q       = [uint16]0x51
$VK_S       = [uint16]0x53
$VK_T       = [uint16]0x54
$VK_V       = [uint16]0x56
$VK_W       = [uint16]0x57
$VK_X       = [uint16]0x58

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
    [StructLayout(LayoutKind.Explicit)]
    public struct INPUTUNION {
        [FieldOffset(0)] public MOUSEINPUT mi;
        [FieldOffset(0)] public KEYBDINPUT ki;
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct INPUT { public uint type; public INPUTUNION u; }

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);
    [DllImport("kernel32.dll")] static extern uint GetTickCount();
    [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT pt);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT pt);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hWnd, uint flags);
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint nInputs, INPUT[] pInputs, int cbSize);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageW")] static extern IntPtr SendMessageText(IntPtr hWnd, uint Msg, IntPtr wParam, StringBuilder lParam);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr hWndParent, EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr hWnd, StringBuilder name, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr hWnd, StringBuilder text, int max);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateWindowExW(uint ex, string cls, string name, uint style,
        int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr param);
    [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr hWnd);

    [DllImport("user32.dll")] public static extern bool OpenClipboard(IntPtr hWndNewOwner);
    [DllImport("user32.dll")] public static extern bool CloseClipboard();
    [DllImport("user32.dll")] static extern bool EmptyClipboard();
    [DllImport("user32.dll")] static extern uint EnumClipboardFormats(uint format);
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClipboardFormatNameW(uint format, StringBuilder name, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern uint RegisterClipboardFormatW(string name);
    [DllImport("user32.dll")] static extern IntPtr GetClipboardData(uint format);
    [DllImport("user32.dll")] static extern IntPtr SetClipboardData(uint format, IntPtr mem);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalAlloc(uint flags, UIntPtr bytes);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalFree(IntPtr mem);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr mem);
    [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr mem);
    [DllImport("kernel32.dll")] static extern UIntPtr GlobalSize(IntPtr mem);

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

    public static uint ProcessOf(IntPtr hWnd) {
        uint pid;
        GetWindowThreadProcessId(hWnd, out pid);
        return pid;
    }

    // Titles are compared by the caller and never logged.
    public static string TitleOf(IntPtr hWnd) {
        StringBuilder sb = new StringBuilder(512);
        GetWindowTextW(hWnd, sb, sb.Capacity);
        return sb.ToString();
    }

    static string ClassOf(IntPtr hWnd) {
        StringBuilder sb = new StringBuilder(128);
        GetClassNameW(hWnd, sb, sb.Capacity);
        return sb.ToString();
    }

    public static IntPtr[] VisibleWindowsTitled(string needle) {
        List<IntPtr> found = new List<IntPtr>();
        EnumWindows(delegate(IntPtr h, IntPtr l) {
            if (IsWindowVisible(h) && TitleOf(h).IndexOf(needle, StringComparison.OrdinalIgnoreCase) >= 0) found.Add(h);
            return true;
        }, IntPtr.Zero);
        return found.ToArray();
    }

    // Matching the whole title leaves out winit's helper window, which Windows counts as visible.
    public static IntPtr FindWindowOfProcess(uint pid, string title, string className, bool requireVisible) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr h, IntPtr l) {
            if (ProcessOf(h) != pid) return true;
            if (requireVisible && !IsWindowVisible(h)) return true;
            if (title != null && TitleOf(h) != title) return true;
            if (className != null && ClassOf(h) != className) return true;
            found = h;
            return false;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr FindChildByClass(IntPtr parent, string className) {
        IntPtr found = IntPtr.Zero;
        EnumChildWindows(parent, delegate(IntPtr h, IntPtr l) {
            if (ClassOf(h) != className) return true;
            found = h;
            return false;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr TopWindowAt(int x, int y) {
        POINT pt = new POINT();
        pt.X = x;
        pt.Y = y;
        IntPtr h = WindowFromPoint(pt);
        return h == IntPtr.Zero ? h : GetAncestor(h, 2);
    }

    public static string GetScintillaText(IntPtr sci) {
        int len = (int)SendMessageW(sci, 0x000E, IntPtr.Zero, IntPtr.Zero);
        if (len <= 0) return "";
        StringBuilder sb = new StringBuilder(len + 2);
        SendMessageText(sci, 0x000D, (IntPtr)sb.Capacity, sb);
        return sb.ToString();
    }

    public static int GetScintillaSelectionLength(IntPtr sci) {
        return (int)SendMessageW(sci, 2145, IntPtr.Zero, IntPtr.Zero) - (int)SendMessageW(sci, 2143, IntPtr.Zero, IntPtr.Zero);
    }

    // NPPM_GETNBOPENFILES for the main view.
    public static int NotepadPlusPlusOpenFiles(IntPtr npp) {
        return (int)SendMessageW(npp, 2031, IntPtr.Zero, (IntPtr)1);
    }

    static INPUT MakeKey(ushort vk, bool up) {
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

    public static void ClickPoint(int x, int y) {
        SetCursorPos(x, y);
        INPUT down = new INPUT(); down.type = 0; down.u.mi.dwFlags = 0x0002;
        INPUT up = new INPUT(); up.type = 0; up.u.mi.dwFlags = 0x0004;
        SendInput(2, new INPUT[] { down, up }, Marshal.SizeOf(typeof(INPUT)));
    }

    public static bool TryOpenClipboard(IntPtr owner) {
        for (int i = 0; i < 10; i++) {
            if (OpenClipboard(owner)) return true;
            System.Threading.Thread.Sleep(30);
        }
        return false;
    }

    // Null when the clipboard could not be opened; empty when it is empty.
    public static uint[] GetClipboardFormatIds() {
        if (!TryOpenClipboard(IntPtr.Zero)) return null;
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

    public static byte[] GetClipboardFormatBytes(uint fmt) {
        if (!TryOpenClipboard(IntPtr.Zero)) return null;
        try {
            IntPtr h = GetClipboardData(fmt);
            if (h == IntPtr.Zero) return null;
            ulong size = GlobalSize(h).ToUInt64();
            if (size == 0 || size > 50UL * 1024UL * 1024UL) return null;
            IntPtr p = GlobalLock(h);
            if (p == IntPtr.Zero) return null;
            try {
                byte[] buf = new byte[(int)size];
                Marshal.Copy(p, buf, 0, buf.Length);
                return buf;
            } finally {
                GlobalUnlock(h);
            }
        } finally {
            CloseClipboard();
        }
    }

    public static string GetClipboardUnicodeText() {
        byte[] bytes = GetClipboardFormatBytes(13);
        if (bytes == null) return null;
        string text = Encoding.Unicode.GetString(bytes);
        int end = text.IndexOf('\0');
        return end < 0 ? text : text.Substring(0, end);
    }

    // Writing needs an owner window. It is made for this one write and destroyed at once: nothing
    // pumps messages on this thread, and an owner that lives on would stall the next program.
    // bytes == null only empties the clipboard.
    static bool Write(uint fmt, byte[] bytes) {
        IntPtr owner = CreateWindowExW(0, "STATIC", null, 0, 0, 0, 0, 0, new IntPtr(-3), IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
        if (owner == IntPtr.Zero) return false;
        try {
            if (!TryOpenClipboard(owner)) return false;
            try {
                if (!EmptyClipboard()) return false;
                if (bytes == null) return true;
                IntPtr mem = GlobalAlloc(0x0002, (UIntPtr)bytes.Length);
                if (mem == IntPtr.Zero) return false;
                IntPtr p = GlobalLock(mem);
                if (p == IntPtr.Zero) { GlobalFree(mem); return false; }
                Marshal.Copy(bytes, 0, p, bytes.Length);
                GlobalUnlock(mem);
                if (SetClipboardData(fmt, mem) == IntPtr.Zero) { GlobalFree(mem); return false; }
                return true;
            } finally {
                CloseClipboard();
            }
        } finally {
            DestroyWindow(owner);
        }
    }

    public static bool SetClipboardBytes(uint fmt, byte[] bytes) { return Write(fmt, bytes); }
    public static bool SetClipboardText(string text) { return Write(13, Encoding.Unicode.GetBytes(text + "\0")); }
    public static bool ClearClipboard() { return Write(0, null); }
}
"@
}

# ---- Results, and stopping without touching anything ----

function Write-Note([string]$Message) {
    $line = "$((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ')) $Message"
    # Write-Host, so that a note never becomes part of a function's return value.
    Write-Host $line
    if ($script:SummaryFile) { $line | Out-File -FilePath $script:SummaryFile -Append -Encoding utf8 }
}

function Record-Result([string]$Name, [bool]$Passed, [string]$Detail = '') {
    if ($Passed) { Write-Note "PASS $Name $Detail" }
    else { Write-Note "FAIL $Name $Detail"; $script:Failed++ }
}

function Record-NotRun([string]$Name, [string]$Reason) {
    Write-Note "NOT_RUN $Name $Reason"
    $script:Skipped++
}

# Reasons are fixed words written here: never a title, a clipboard text or an exception's message.
function Stop-NotRun([string]$Reason) {
    $script:CutShort = $true
    Write-Note "NOT_RUN reason=$Reason"
    throw "NOTRUN $Reason"
}

# ---- Is anybody there? ----

function Assert-WithinTimeLimit {
    if (-not $script:InCleanup -and $script:RunStopwatch.Elapsed.TotalSeconds -gt $script:MaxRunSeconds) {
        Stop-NotRun 'time_limit'
    }
}

function Test-Quiet {
    return ($script:BaselineCursor -and
        [WinTest]::GetCursorKey() -eq $script:BaselineCursor -and
        [WinTest]::GetLastInputTick() -eq $script:LastExpectedTick)
}

function Assert-StillQuiet {
    Assert-WithinTimeLimit
    # The number is read first: a copy after this point is either seen as input or changes the number.
    $sequence = [WinTest]::GetClipboardSequenceNumber()
    if (-not (Test-Quiet)) { Stop-NotRun 'somebody_used_the_pc' }
    # Nobody has touched the PC, so what changed the clipboard until now was one of our own programs.
    $script:ClipboardNumber = $sequence
}

function Update-ExpectedInput {
    Start-Sleep -Milliseconds 15
    $script:BaselineCursor = [WinTest]::GetCursorKey()
    $script:LastExpectedTick = [WinTest]::GetLastInputTick()
}

function Wait-Quietly([int]$Seconds) {
    for ($s = 0; $s -lt $Seconds; $s++) {
        Assert-StillQuiet
        Start-Sleep -Seconds 1
    }
}

function Assert-SafeToStart {
    $rustdesk = @(Get-CimInstance Win32_Process -Filter "Name LIKE '%rustdesk%'" |
        Where-Object { $_.CommandLine -match '(^|\s)--cm' })
    if ($rustdesk.Count -gt 0) { Stop-NotRun 'rustdesk_session_open' }
    # Edge may be running: ours has its own profile folder and is told apart by it.
    foreach ($name in @('fix-my-words-poc', 'stub_openrouter', 'notepad', 'notepad++')) {
        if (@(Get-Process -Name $name -ErrorAction SilentlyContinue).Count -gt 0) {
            Stop-NotRun "already_running_$name"
        }
    }
    # A build that ignores the stub address would use this key on the real service, and be paid for.
    if ((& cmdkey.exe /list 2>&1 | Out-String) -match 'FixMyWordsPOC/OpenRouterKey') {
        Stop-NotRun 'a_real_key_may_be_saved'
    }
    $idle = [WinTest]::GetIdleSeconds()
    Write-Note "IDLE_CHECK seconds=$([math]::Round($idle, 1))"
    if ($idle -lt $script:IdleRequiredSeconds) { Stop-NotRun 'not_idle' }
    $script:BaselineCursor = [WinTest]::GetCursorKey()
    $script:LastExpectedTick = [WinTest]::GetLastInputTick()
}

# ---- The clipboard ----

function Save-InitialClipboard {
    $ids = [WinTest]::GetClipboardFormatIds()
    if ($null -eq $ids) { Stop-NotRun 'clipboard_locked' }
    $sequence = [WinTest]::GetClipboardSequenceNumber()
    foreach ($id in $ids) {
        # CF_TEXT, CF_OEMTEXT, CF_UNICODETEXT, CF_LOCALE
        if (@(1, 7, 13, 16) -contains [int64]$id) { continue }
        if ([WinTest]::GetClipboardFormatNameById($id) -eq 'dyn.com.rustdesk.owner') { continue }
        Stop-NotRun "clipboard_holds_more_than_text_format_$id"
    }
    if (@($ids).Count -eq 0) {
        $script:SavedClipboardText = $null
    } else {
        $text = [WinTest]::GetClipboardUnicodeText()
        if ($null -eq $text) { Stop-NotRun 'clipboard_text_unreadable' }
        $script:SavedClipboardText = $text
    }
    $script:ClipboardEmptyAtStart = (@($ids).Count -eq 0)
    $script:ClipboardNumber = $sequence
    $script:ClipboardSaved = $true
}

function Set-TestClipboard([uint32]$Format, [byte[]]$Bytes) {
    Assert-StillQuiet
    $script:ClipboardTouched = $true
    $ok = [WinTest]::SetClipboardBytes($Format, $Bytes)
    $script:ClipboardNumber = [WinTest]::GetClipboardSequenceNumber()
    if (-not $ok) { Stop-NotRun 'could_not_set_test_clipboard' }
}

function Set-TestClipboardText([string]$Text) {
    Set-TestClipboard 13 ([System.Text.Encoding]::Unicode.GetBytes($Text + "`0"))
}

function Restore-InitialClipboard {
    if (-not $script:ClipboardSaved -or -not $script:ClipboardTouched) { return }
    if ([WinTest]::GetClipboardSequenceNumber() -ne $script:ClipboardNumber -and -not (Test-Quiet)) {
        Write-Note 'CLIPBOARD_LEFT_ALONE somebody may have copied something; the old content was not put back'
        return
    }
    if ($script:ClipboardEmptyAtStart) {
        $ok = [WinTest]::ClearClipboard()
    } else {
        $ok = [WinTest]::SetClipboardText($script:SavedClipboardText) -and
            ([WinTest]::GetClipboardUnicodeText() -ceq $script:SavedClipboardText)
    }
    Record-Result 'clipboard-put-back' $ok
    if (-not $ok) { Write-Note 'FAIL THE CLIPBOARD WAS NOT PUT BACK. Tell the person at this PC.' }
}

# ---- Windows the script opened, and keys ----

# A window is ours only if the script opened it (or it is our panel) and it still shows what it showed.
function Register-Window([IntPtr]$Hwnd, [uint32]$ProcessId, [string]$TitlePart) {
    if ($Hwnd -eq [IntPtr]::Zero) { throw 'no window to register' }
    $script:Owned[$Hwnd.ToInt64()] = @{ ProcessId = $ProcessId; TitlePart = $TitlePart }
}

function Assert-OwnedWindow([IntPtr]$Hwnd) {
    if ($Hwnd -eq [IntPtr]::Zero) { throw 'refusing: no target window' }
    $entry = $script:Owned[$Hwnd.ToInt64()]
    if ($null -eq $entry) { throw 'refusing: the script did not open the target window' }
    if ([WinTest]::ProcessOf($Hwnd) -ne $entry.ProcessId -or
        [WinTest]::TitleOf($Hwnd).IndexOf($entry.TitlePart, [System.StringComparison]::OrdinalIgnoreCase) -lt 0) {
        Stop-NotRun 'target_window_changed'
    }
}

function Send-GuardedChord([IntPtr]$Hwnd, [uint16[]]$Mods, [uint16]$Vk) {
    Assert-OwnedWindow $Hwnd
    Assert-StillQuiet
    if ([WinTest]::GetForegroundWindow() -ne $Hwnd) { Stop-NotRun 'another_window_is_in_front' }
    $script:ClipboardTouched = $true
    $null = [WinTest]::SendChord($Mods, $Vk)
    Update-ExpectedInput
}

function Send-GuardedKey([IntPtr]$Hwnd, [uint16]$Vk) {
    Send-GuardedChord $Hwnd ([uint16[]]@()) $Vk
}

# Test 12 only: during a paste the front window changes hands. It must still be one of ours.
function Send-ShortcutToAnyOwnedWindow {
    Assert-StillQuiet
    Assert-OwnedWindow ([WinTest]::GetForegroundWindow())
    $null = [WinTest]::SendChord([uint16[]]@($VK_CONTROL, $VK_SHIFT), $VK_F9)
    Update-ExpectedInput
}

function Send-Shortcut([IntPtr]$Hwnd) {
    Send-GuardedChord $Hwnd ([uint16[]]@($VK_CONTROL, $VK_SHIFT)) $VK_F9
}

function Wait-Foreground([IntPtr]$Hwnd, [int]$TimeoutMs = 1000) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ([WinTest]::GetForegroundWindow() -ne $Hwnd) {
        if ($sw.ElapsedMilliseconds -ge $TimeoutMs) { return $false }
        Start-Sleep -Milliseconds 5
    }
    return $true
}

function Set-OwnedForeground([IntPtr]$Hwnd) {
    Assert-OwnedWindow $Hwnd
    Assert-StillQuiet
    $null = [WinTest]::SetForegroundWindow($Hwnd)
    if (-not (Wait-Foreground $Hwnd)) { Stop-NotRun 'could_not_bring_our_window_forward' }
    Start-Sleep -Milliseconds 100
}

# Clicks only where the window itself is what the mouse would hit.
function Invoke-GuardedClick([IntPtr]$Hwnd, [object[]]$Offsets) {
    Assert-OwnedWindow $Hwnd
    $r = New-Object WinTest+RECT
    $null = [WinTest]::GetWindowRect($Hwnd, [ref]$r)
    foreach ($o in $Offsets) {
        $x = [int]($r.Left + ($r.Right - $r.Left) * $o[0])
        $y = [int]($r.Top + ($r.Bottom - $r.Top) * $o[1])
        if ([WinTest]::TopWindowAt($x, $y) -ne $Hwnd) { continue }
        Assert-StillQuiet
        [WinTest]::ClickPoint($x, $y)
        Update-ExpectedInput
        Start-Sleep -Milliseconds 120
        return
    }
    Stop-NotRun 'no_safe_point_to_click'
}

# ---- Programs the script starts ----

# Keeping the process object, with its handle open, means its number cannot pass to another program.
function Register-Process([System.Diagnostics.Process]$Process) {
    $null = $Process.Handle
    $script:Processes.Add($Process)
}

function Stop-OwnProcess([System.Diagnostics.Process]$Process) {
    try {
        if (-not $Process.HasExited) {
            $Process.Kill()
            $null = $Process.WaitForExit(3000)
        }
    } catch {
        Write-Note 'WARNING one of our own processes could not be stopped'
    }
}

function Start-StubServer([int]$DelayMs = 0) {
    $stdoutPath = Join-Path $script:OutDir "stub-$([guid]::NewGuid().ToString('N')).log"
    $arguments = @('--port', '0', '--delay-ms', "$DelayMs")
    $process = Start-Process -FilePath $script:StubExe -ArgumentList $arguments `
        -RedirectStandardOutput $stdoutPath -RedirectStandardError "$stdoutPath.err" -WindowStyle Hidden -PassThru
    Register-Process $process
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt 5000) {
        $first = Get-Content -Path $stdoutPath -TotalCount 1 -ErrorAction SilentlyContinue
        if ($first -match '^listening (http://127\.0\.0\.1:\d+)$') { return $Matches[1] }
        Start-Sleep -Milliseconds 50
    }
    throw 'the stub did not report its address'
}

function Start-AppUnderTest([string]$Name, [string]$BaseUrl, [string]$Renderer = 'winit-software') {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $script:AppExe
    $psi.UseShellExecute = $false
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardOutput = $true
    $psi.CreateNoWindow = $true
    $psi.EnvironmentVariables['SLINT_BACKEND'] = $Renderer
    $psi.EnvironmentVariables['FMW_POC_OPENROUTER_BASE_URL'] = $BaseUrl
    $process = [System.Diagnostics.Process]::Start($psi)
    Register-Process $process
    $script:App = @{
        Name = $Name
        Process = $process
        # A windowed program has no console, so its output is collected here.
        Stderr = $process.StandardError.ReadToEndAsync()
        Stdout = $process.StandardOutput.ReadToEndAsync()
    }
    Start-Sleep -Milliseconds 800
    if ($process.HasExited) { throw 'the app under test ended at once' }
}

function Save-AppLog {
    if ($null -eq $script:App) { return }
    $app = $script:App
    $script:App = $null
    Stop-OwnProcess $app.Process
    if ($app.Stderr.Wait(3000) -and $app.Stdout.Wait(3000)) {
        [System.IO.File]::WriteAllText((Join-Path $script:OutDir "app-$($app.Name).log"),
            $app.Stderr.Result + $app.Stdout.Result)
    } else {
        Record-Result "log-captured-$($app.Name)" $false
    }
}

# Chooses Quit in our own tray menu by posting to our own app's windows. No key or click is injected.
# Returns 'quit', 'no_menu' or 'still_running'.
function Invoke-TrayQuit([scriptblock]$BeforeChoosing = {}) {
    $process = $script:App.Process
    $tray = [WinTest]::FindWindowOfProcess([uint32]$process.Id, $null, 'SlintSystemTrayWindow', $false)
    if ($tray -eq [IntPtr]::Zero) { return 'no_menu' }
    # WM_APP+1 is Slint's tray message; WM_CONTEXTMENU opens the menu.
    $null = [WinTest]::PostMessageW($tray, 0x8001, [IntPtr]1, [IntPtr]0x7B)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ([WinTest]::FindWindowOfProcess([uint32]$process.Id, $null, '#32768', $true) -eq [IntPtr]::Zero) {
        if ($sw.ElapsedMilliseconds -ge 2000) { return 'no_menu' }
        Start-Sleep -Milliseconds 5
    }
    & $BeforeChoosing
    # Up from nothing selected is the last entry, Quit.
    foreach ($vk in @($VK_UP, $VK_RETURN)) {
        $null = [WinTest]::PostMessageW($tray, 0x0100, [IntPtr][int]$vk, [IntPtr]::Zero)
    }
    if ($process.WaitForExit(3000)) { return 'quit' }
    return 'still_running'
}

function Stop-AppUnderTest {
    if ($null -eq $script:App) { return }
    if (-not $script:CutShort -and -not $script:App.Process.HasExited) { $null = Invoke-TrayQuit }
    Save-AppLog
}

# ---- The panel ----

function Wait-Panel([int]$TimeoutMs = 5000, [int]$PollMs = 10) {
    $appId = [uint32]$script:App.Process.Id
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    do {
        Assert-WithinTimeLimit
        $hwnd = [WinTest]::FindWindowOfProcess($appId, $script:PanelTitle, $null, $true)
        if ($hwnd -ne [IntPtr]::Zero) {
            Register-Window $hwnd $appId $script:PanelTitle
            return $hwnd
        }
        Start-Sleep -Milliseconds $PollMs
    } while ($sw.ElapsedMilliseconds -lt $TimeoutMs)
    return [IntPtr]::Zero
}

function Wait-PanelHidden([IntPtr]$Hwnd, [int]$TimeoutMs = 5000) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ([WinTest]::IsWindowVisible($Hwnd)) {
        if ($sw.ElapsedMilliseconds -ge $TimeoutMs) { return $false }
        Start-Sleep -Milliseconds 10
    }
    return $true
}

# The names of everything in the panel, as a screen reader gets them.
function Get-PanelNames([IntPtr]$Hwnd) {
    Assert-OwnedWindow $Hwnd
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($Hwnd)
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.Condition]::TrueCondition)
    $names = New-Object System.Collections.Generic.List[string]
    foreach ($element in $all) { $names.Add($element.Current.Name) }
    return ,$names.ToArray()
}

# ---- Editors ----

function New-TestName([string]$Tag) {
    $name = "fmw-$($script:RunId)-$Tag"
    $script:TestNames.Add($name)
    return $name
}

function Find-Installed([string[]]$Paths) {
    return $Paths | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
}

function Find-NotepadPlusPlus {
    return Find-Installed @('C:\Program Files\Notepad++\notepad++.exe',
        'C:\Program Files (x86)\Notepad++\notepad++.exe')
}

function Find-Edge {
    return Find-Installed @('C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe',
        'C:\Program Files\Microsoft\Edge\Application\msedge.exe')
}

function Find-Element([IntPtr]$Hwnd, $Property, $Value) {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($Hwnd)
    $condition = New-Object System.Windows.Automation.PropertyCondition($Property, $Value)
    return $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Get-TabNames([IntPtr]$Hwnd) {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($Hwnd)
    $condition = New-Object System.Windows.Automation.PropertyCondition(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
        [System.Windows.Automation.ControlType]::TabItem)
    $tabs = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $condition)
    return ,@(foreach ($tab in $tabs) { $tab.Current.Name })
}

# True only when every document in the window is one this run made. Any doubt is false.
function Test-OnlyTestDocuments($Editor) {
    try {
        if ($Editor.Kind -eq 'notepad++') {
            return ([WinTest]::NotepadPlusPlusOpenFiles($Editor.Hwnd) -eq 1 -and
                [WinTest]::TitleOf($Editor.Hwnd).Contains($Editor.Name))
        }
        foreach ($tab in (Get-TabNames $Editor.Hwnd)) {
            if (@($script:TestNames | Where-Object { $tab.Contains($_) }).Count -eq 0) { return $false }
        }
        return [WinTest]::TitleOf($Editor.Hwnd).Contains($Editor.Name)
    } catch {
        return $false
    }
}

# Kinds: notepad, notepad++, edge. Each gets a new document and its own window.
function Start-Editor([string]$Kind, [string]$Tag, [string]$Text) {
    Assert-StillQuiet
    $name = New-TestName $Tag
    $docs = Join-Path $script:OutDir 'docs'
    $null = New-Item -ItemType Directory -Force -Path $docs
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    $profileDir = $null
    if ($Kind -ne 'edge' -and @(Get-Process -Name $Kind -ErrorAction SilentlyContinue).Count -gt 0 -and
        @($script:Editors | Where-Object { $_.Kind -eq $Kind }).Count -eq 0) {
        Stop-NotRun "already_running_$Kind"
    }
    $path = Join-Path $docs "$name.txt"
    if ($Kind -eq 'notepad') {
        [System.IO.File]::WriteAllText($path, $Text, $utf8)
        $exe = 'C:\Windows\System32\notepad.exe'
        $arguments = "`"$path`""
    } elseif ($Kind -eq 'notepad++') {
        [System.IO.File]::WriteAllText($path, $Text, $utf8)
        $exe = Find-NotepadPlusPlus
        $settings = Join-Path $script:OutDir "npp-$name"
        $null = New-Item -ItemType Directory -Force -Path $settings
        $arguments = "-multiInst -nosession -settingsDir=`"$settings`" `"$path`""
    } else {
        $path = Join-Path $docs "$name.html"
        $escaped = [System.Security.SecurityElement]::Escape($Text)
        [System.IO.File]::WriteAllText($path, "<!doctype html><title>$name</title><textarea id='box' rows='6' cols='40' autofocus>$escaped</textarea>", $utf8)
        $exe = Find-Edge
        $profileDir = Join-Path $script:OutDir "edge-$name"
        $arguments = "--user-data-dir=`"$profileDir`" --no-first-run --no-default-browser-check --disable-sync --new-window `"$(([System.Uri]$path).AbsoluteUri)`""
    }

    $launched = Get-Date
    $launcher = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru
    $windows = @()
    for ($i = 0; $i -lt 60 -and $windows.Count -eq 0; $i++) {
        Start-Sleep -Milliseconds 150
        $windows = @([WinTest]::VisibleWindowsTitled($name))
    }
    # Nothing is closed here: without the window there is no telling what a process holds.
    if ($windows.Count -ne 1) { Stop-NotRun "window_of_$($Kind)_not_found" }
    $hwnd = $windows[0]
    # The process we started is not always the one that owns the window.
    $process = Get-Process -Id ([int][WinTest]::ProcessOf($hwnd))
    if ($process.ProcessName -ne [System.IO.Path]::GetFileNameWithoutExtension($exe) -or
        $process.StartTime -lt $launched.AddSeconds(-2)) {
        Stop-NotRun "window_of_$($Kind)_is_not_new"
    }
    $null = $process.Handle
    $editor = @{ Kind = $Kind; Name = $name; Hwnd = $hwnd; Process = $process; Profile = $profileDir }
    # Windows 11 Notepad can bring back earlier tabs. Those are the person's: leave the window as it is.
    Start-Sleep -Milliseconds 700
    if (-not (Test-OnlyTestDocuments $editor)) { Stop-NotRun "other_documents_in_$($Kind)_window_left_open" }
    Register-Window $hwnd ([uint32]$process.Id) $name
    $script:Editors.Add($editor)
    Set-OwnedForeground $hwnd
    return $editor
}

function Get-EditorElement($Editor) {
    if ($Editor.Kind -eq 'edge') {
        $element = Find-Element $Editor.Hwnd ([System.Windows.Automation.AutomationElement]::AutomationIdProperty) 'box'
    } else {
        $element = Find-Element $Editor.Hwnd ([System.Windows.Automation.AutomationElement]::ControlTypeProperty) ([System.Windows.Automation.ControlType]::Document)
    }
    if ($null -eq $element) { Stop-NotRun 'editor_text_box_not_found' }
    return $element
}

function Get-Scintilla($Editor) {
    $sci = [WinTest]::FindChildByClass($Editor.Hwnd, 'Scintilla')
    if ($sci -eq [IntPtr]::Zero) { Stop-NotRun 'editor_text_box_not_found' }
    return $sci
}

function Read-EditorText($Editor) {
    Assert-OwnedWindow $Editor.Hwnd
    if ($Editor.Kind -eq 'notepad++') { return [WinTest]::GetScintillaText((Get-Scintilla $Editor)).TrimEnd("`r", "`n") }
    $element = Get-EditorElement $Editor
    if ($Editor.Kind -eq 'edge') {
        return $element.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value.TrimEnd("`r", "`n")
    }
    $pattern = $element.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
    return $pattern.DocumentRange.GetText(-1).TrimEnd("`r", "`n")
}

function Test-EverythingSelected($Editor) {
    Assert-OwnedWindow $Editor.Hwnd
    $length = (Read-EditorText $Editor).Length
    if ($Editor.Kind -eq 'notepad++') {
        return [WinTest]::GetScintillaSelectionLength((Get-Scintilla $Editor)) -ge $length
    }
    $pattern = (Get-EditorElement $Editor).GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
    $ranges = $pattern.GetSelection()
    return ($ranges.Length -gt 0 -and $ranges[0].GetText(-1).TrimEnd("`r", "`n").Length -eq $length)
}

function Select-AllInEditor($Editor) {
    Set-OwnedForeground $Editor.Hwnd
    Send-GuardedChord $Editor.Hwnd @($VK_CONTROL) $VK_A
    Start-Sleep -Milliseconds 100
}

# Leaves the whole new text selected. The clipboard holds it afterwards.
function Reset-EditorText($Editor, [string]$Text) {
    Set-TestClipboardText $Text
    Select-AllInEditor $Editor
    Send-GuardedChord $Editor.Hwnd @($VK_CONTROL) $VK_V
    Start-Sleep -Milliseconds 250
    if ((Read-EditorText $Editor) -cne $Text) { Stop-NotRun 'editor_reset_failed' }
    Select-AllInEditor $Editor
}

function Close-Editor($Editor) {
    $hwnd = $Editor.Hwnd
    if ([WinTest]::IsWindow($hwnd) -and -not $Editor.Process.HasExited) {
        if (-not (Test-OnlyTestDocuments $Editor)) {
            Write-Note "LEFT_OPEN kind=$($Editor.Kind) it may hold documents that are not ours"
            return
        }
        if (-not $script:CutShort) {
            try {
                if ($Editor.Kind -ne 'edge') {
                    # Saved first, so that no editor keeps it to reopen later.
                    Set-OwnedForeground $hwnd
                    Send-GuardedChord $hwnd @($VK_CONTROL) $VK_S
                    Start-Sleep -Milliseconds 300
                }
                if ($Editor.Kind -eq 'notepad') {
                    # Closing the tab, not the window, keeps it out of Notepad's next start.
                    foreach ($i in 1..4) {
                        if (-not [WinTest]::IsWindow($hwnd) -or -not (Test-OnlyTestDocuments $Editor)) { break }
                        Send-GuardedChord $hwnd @($VK_CONTROL) $VK_W
                        Start-Sleep -Milliseconds 300
                    }
                } else {
                    Assert-OwnedWindow $hwnd
                    $null = [WinTest]::PostMessageW($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
                }
            } catch {
                Write-Note "WARNING could not close kind=$($Editor.Kind) politely"
            }
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            while ([WinTest]::IsWindow($hwnd) -and $sw.ElapsedMilliseconds -lt 2000) { Start-Sleep -Milliseconds 50 }
        }
    }
    if ($Editor.Kind -eq 'edge') {
        if ([WinTest]::IsWindow($hwnd) -and -not (Test-OnlyTestDocuments $Editor)) { return }
        # Edge leaves helpers behind. Ours are the ones that name our own profile folder.
        $ours = @(Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" |
            Where-Object { $_.CommandLine -and $_.CommandLine.Contains($Editor.Profile) })
        foreach ($found in $ours) {
            $process = Get-Process -Id $found.ProcessId -ErrorAction SilentlyContinue
            # A number that has passed to another program has a different start time.
            if ($process -and [math]::Abs(($process.StartTime - $found.CreationDate).TotalSeconds) -lt 1) {
                Stop-OwnProcess $process
            }
        }
    } elseif (-not $Editor.Process.HasExited) {
        if ([WinTest]::IsWindow($hwnd) -and -not (Test-OnlyTestDocuments $Editor)) {
            Write-Note "LEFT_OPEN kind=$($Editor.Kind) it may hold documents that are not ours"
            return
        }
        if (-not $Editor.Process.WaitForExit(1000)) { Stop-OwnProcess $Editor.Process }
    }
}

function Close-EditorAndForget($Editor) {
    Close-Editor $Editor
    $null = $script:Editors.Remove($Editor)
}

# ---- A part ----

function Invoke-TestPart([string]$OutDir, [string]$AppExe, [string]$StubExe, [scriptblock]$Body) {
    $script:OutDir = $OutDir
    $script:AppExe = $AppExe
    $script:StubExe = $StubExe
    $null = New-Item -ItemType Directory -Force -Path $OutDir
    $script:SummaryFile = Join-Path $OutDir 'summary.txt'
    $script:RunId = [guid]::NewGuid().ToString('N').Substring(0, 8)
    $script:RunStopwatch = [System.Diagnostics.Stopwatch]::StartNew()
    $script:Failed = 0
    $script:Skipped = 0
    $script:CutShort = $false
    $script:InCleanup = $false
    $script:BaselineCursor = ''
    $script:LastExpectedTick = [uint32]0
    $script:ClipboardSaved = $false
    $script:ClipboardTouched = $false
    $script:App = $null
    $script:Owned = @{}
    $script:Processes = New-Object System.Collections.Generic.List[System.Diagnostics.Process]
    $script:Editors = New-Object System.Collections.Generic.List[hashtable]
    $script:TestNames = New-Object System.Collections.Generic.List[string]

    try {
        Assert-SafeToStart
        Save-InitialClipboard
        & $Body
    } catch {
        if (-not $script:CutShort) {
            # The message of an unexpected error can quote a title or a text: only its place is logged.
            Write-Note "FAIL unexpected_error type=$($_.Exception.GetType().Name) line=$($_.InvocationInfo.ScriptLineNumber)"
            $script:Failed++
            $script:CutShort = $true
        }
    } finally {
        $script:InCleanup = $true
        # Each step runs even if the one before it fails, so that the clipboard always comes last.
        try { Stop-AppUnderTest } catch { Write-Note 'WARNING stopping the app failed'; Save-AppLog }
        foreach ($editor in @($script:Editors)) {
            try { Close-Editor $editor } catch { Write-Note "WARNING closing kind=$($editor.Kind) failed" }
        }
        foreach ($process in $script:Processes) { Stop-OwnProcess $process }
        Restore-InitialClipboard
    }

    Write-Note "DONE failed=$($script:Failed) not_run=$($script:Skipped) cut_short=$($script:CutShort)"
    if ($script:Failed -gt 0) { exit 1 }
    if ($script:CutShort) { exit 3 }
    if ($script:Skipped -gt 0) { exit 4 }
    exit 0
}
