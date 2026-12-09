namespace FixMyWords.Windows;

/// <summary>
/// Every sentence the Windows shell shows, in one place so the wording is easy to review.
/// Error messages for failed fixes are not here: they come from shared/errors.json.
/// </summary>
public static class Strings
{
    public const string AppName = "Fix My Words";
    public const string TestServerSuffix = " (test server)";

    // Tray
    public static string TrayHint(string shortcut) => "Select text, then press " + shortcut;
    public const string MenuHistory = "History";
    public const string MenuSettings = "Settings";
    public const string MenuQuit = "Quit";

    // Messages (tray balloons)
    public const string AdminWindow = "Fix My Words can't read text from administrator windows.";
    public const string ProtectedWindow = "Windows does not let Fix My Words type into this window.";

    // Hotkeys
    public const string ShortcutInUse = "That shortcut is in use by another app. Pick a different one in Settings.";
    public static string ShortcutFailed(int error) => "Could not register the shortcut (error " + error + ").";
    public const string ShortcutUsedByCommand = "A command already uses that shortcut. Pick another.";
    public const string ShortcutUsed = "That shortcut is already used. Pick another.";
    public const string ShortcutPressKeys = "Press the keys you want";
    public const string ShortcutRecorderHint = "Click here, then press the keys";
    public const string Suggestions = "Suggestions";
    public const string ShortcutNoCtrlOrAlt = "Use Ctrl or Alt with the key, or ordinary typing would trigger it.";
    public const string ShortcutWindowsKey = "Windows keeps shortcuts with the Windows key for itself.";
    public const string ShortcutCtrlAlt = "Ctrl+Alt types accented letters on many keyboards.";
    public const string ShortcutDenied = "Ctrl+Shift+W closes the whole window in Chrome and Edge.";
    public const string ShortcutNeedsShift = "Ctrl or Alt on its own with that key is used by other apps (Ctrl+C copies). Add Shift.";
    public const string ShortcutDeniedClose = "Alt+F4 and Ctrl+F4 close windows and tabs.";
    public const string ShortcutKeyNotAllowed = "That key can't be used for a shortcut.";

    public static string ShortcutRefusalText(FixMyWords.Core.ShortcutRefusal r, FixMyWords.Core.Shortcut s) => r switch
    {
        FixMyWords.Core.ShortcutRefusal.NoCtrlOrAlt => ShortcutNoCtrlOrAlt,
        FixMyWords.Core.ShortcutRefusal.WindowsKey => ShortcutWindowsKey,
        FixMyWords.Core.ShortcutRefusal.CtrlAlt => ShortcutCtrlAlt,
        FixMyWords.Core.ShortcutRefusal.Denied => s.Key == "W" ? ShortcutDenied : ShortcutDeniedClose,
        FixMyWords.Core.ShortcutRefusal.NeedsShift => ShortcutNeedsShift,
        FixMyWords.Core.ShortcutRefusal.KeyNotAllowed => ShortcutKeyNotAllowed,
        _ => "",
    };

    // Panels
    public const string Accept = "Accept";
    public const string Cancel = "Cancel";
    public const string Copy = "Copy";
    public const string Discard = "Discard";
    public const string Working = "Working…";
    public const string AnnounceWorking = "Working";
    public const string Replace = "Replace";
    public const string ChangesCaption = "Changes";
    public const string NewVersionCaption = "New version";
    public const string TooLongToHighlight = "Too long to highlight changes";
    public const string BackupNote = "Written by the backup model because the main model failed.";
    public const string PasteRefused = "Nothing was pasted, because your text box changed or couldn't be confirmed.";
    public const string PasteUncertain = "The fix may not have been pasted. Check your text.";
    public static string PasteRefusedReach(string shortcut) => "Press " + shortcut + " to go to this panel.";
    public const string NoChanges = "No changes needed.";
    public const string ActionOpenSettings = "Open Settings";
    public const string ActionOpenOpenRouter = "Open OpenRouter";
    public const string ActionOpenWindowsSettings = "Open Windows settings";
    public const string ActionRetry = "Retry";
    public const string Untitled = "Untitled";

    public const string AlreadyRunning = "Fix My Words is already running";
    public const string FirstRunExplanation = "Fix My Words needs an OpenRouter key to work. Nothing is sent until you save a key.";
    public const string GuideNoKey = "Paste your OpenRouter key, then click Save. Click Test key to check it.";
    public const string GuideKeySaved = "The model lists come from OpenRouter. An empty model box uses the default.";
    public const string GuideModelListFailed = "Could not load the model list from OpenRouter. You can still type a model name, or leave the box empty to use the default.";
    public static string DefaultModel(string id) => "Default: " + id;
    public const string GetAKey = "Get a key at openrouter.ai/keys";
    public const string GetAKeyUrl = "https://openrouter.ai/keys";

    // Network (company proxy, TLS inspection)
    public const string NetworkTls = "A company proxy or security tool seems to be changing secure connections, so Fix My Words could not reach OpenRouter. Ask your IT team to allow openrouter.ai.";
    public const string NetworkProxy = "Your company proxy refused the request or asked for a sign-in. Ask your IT team to allow openrouter.ai for Fix My Words.";
    public const string NetworkConnect = "Fix My Words could not connect to OpenRouter. If this PC uses a company proxy or firewall, ask your IT team to allow openrouter.ai.";
    public const string Close = "Close";
    public const string AnnounceResultReady = "Result ready. Press Enter to replace your text, or Escape to discard.";

    // About
    public const string MenuAbout = "About";
    public const string AboutTitle = "About Fix My Words";
    public const string AboutLicence = "Licence: MIT";
    public const string AboutNotices = "Fix My Words for Windows is built on these open-source projects, each under the MIT licence:";
    public const string AboutDotNet = ".NET runtime (Microsoft and .NET Foundation)";
    public const string AboutWinForms = "Windows Forms (Microsoft and .NET Foundation)";
    public const string AboutAllNotices = "Full third-party notices";
    public const string LicenceUrl = "https://github.com/iHateCode/fix-my-words/blob/main/LICENSE";
    public const string NoticesUrl = "https://github.com/iHateCode/fix-my-words/blob/main/THIRD_PARTY_NOTICES.md";
    public const string DotNetUrl = "https://github.com/dotnet/runtime/blob/main/LICENSE.TXT";
    public const string WinFormsUrl = "https://github.com/dotnet/winforms/blob/main/LICENSE.TXT";

    // Log
    public const string OpenLogFolder = "Open log folder";

    // Accessible names
    public const string AccessResult = "Fix result";
    public const string AccessCommandList = "Commands";
    public const string SearchCommands = "Search commands";
    public const string NoMatchingCommand = "No matching command";
    public const string AccessCommandListHelp = "Arrow keys choose, Enter runs, Escape cancels. Number keys 1 to 9 run that command.";
    public const string AccessSettingsTabs = "Settings sections";
    public const string AccessCommandsList = "Command list";
    public const string AccessHistoryList = "Past fixes";
    public const string AccessHistoryDetail = "Selected fix";
    public const string AccessInstructionCount = "Instruction length";

    // Credentials
    public static string KeyNotSaved(int error) => "Could not save the key (error " + error + ").";

    // Settings: general
    public const string SettingsTitle = "Fix My Words settings";
    public const string TabGeneral = "General";
    public const string TabCommands = "Commands";
    public const string LabelKey = "OpenRouter key (stored in Windows Credential Manager)";
    public const string KeyPlaceholder = "OpenRouter API key";
    public const string KeySavedPlaceholder = "Key saved. Type to replace.";
    public const string LabelMainModel = "Main model";
    public const string LabelBackupModel = "Backup model";
    public const string LabelThinking = "Thinking";
    public const string ThinkingNotOffered = "Not offered";
    public const string ThinkingNotSent = "Not sent";
    public const string LabelShortcut = "Shortcut that opens the command list";
    public const string StartAtLogin = "Start Fix My Words at login";
    public const string KeepHistory = "Keep a history of fixes";
    public const string TestKey = "Test key";
    public const string RemoveKey = "Remove key";
    public const string CheckForUpdates = "Check for new versions (once a day, from GitHub)";
    public const string CopyDiagnostics = "Copy diagnostics";
    public const string DiagnosticsCopied = "Diagnostics copied. They hold no key, text or history.";
    public const string UpdateUrlHint = "A newer version of Fix My Words is available. Click here to open its page.";
    public const string ConfirmRemoveKey = "Remove your OpenRouter key from Windows Credential Manager? Fix My Words stops working until you add a key again.";
    public const string KeyRemoved = "The key was removed.";
    public const string NoKeyStored = "No key is stored.";
    public const string Save = "Save";
    public const string TypeAKey = "Save a key first.";
    public const string KeyWorks = "The key works.";
    public const string DeleteStoredHistory = "History is now off. Delete the fixes already stored?";

    // Thinking levels, as on the Mac
    public static string Thinking(string level) => level switch
    {
        "none" => "Off",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Extra high",
        "max" => "Max",
        _ => level,
    };

    // Settings: commands
    public const string Add = "Add";
    public const string Edit = "Edit";
    public const string Delete = "Delete";
    public const string ResetThis = "Reset this one";
    public const string ResetAll = "Reset all";
    public const string Import = "Import…";
    public const string Export = "Export…";
    public const string CommandsNote = "Shortcuts are saved with this PC's settings, not in exported files. Import replaces the whole list.";
    public const string KeepOneCommand = "Keep at least one command.";
    public static string ConfirmDelete(string name) => "Delete \"" + name + "\"?";
    public const string ConfirmResetAll = "Replace all commands with the built-in ones?";
    public const string OnlyBuiltInsReset = "Only built-in commands have a default to go back to.";
    public const string ConfirmImport = "Importing replaces all your commands. Continue?";
    public const string ImportNewerVersion = "That file is from a newer version of Fix My Words.";
    public const string ImportEmpty = "That file has no commands.";
    public static string ImportTooLong(string name) => "The command \"" + name + "\" is too long.";
    public const string ImportNotACommandFile = "That is not a command file.";
    public const string CommandFileFilter = "Command files (*.json)|*.json|All files|*.*";
    public const string ExportFileName = "fix-my-words-commands.json";

    // Command editor
    public const string NewCommand = "New command";
    public const string EditCommand = "Edit command";
    public const string LabelName = "Name";
    public const string LabelInstruction = "Instruction";
    public const string ApplyInstantly = "Apply instantly (paste without the review step)";
    public const string LabelCommandShortcut = "Shortcut (runs this command at once)";
    public const string NoShortcut = "None";
    public const string WriteInstruction = "Write an instruction first.";
    public static string InstructionCount(int count, int limit) => $"{count:N0} / {limit:N0}";

    // History
    public const string HistoryTitle = "Fix My Words history";
    public const string HistorySearch = "Search history";
    public const string ColumnWhen = "When";
    public const string ColumnCommand = "Command";
    public const string ColumnOriginal = "Original";
    public const string ColumnResult = "Result";
    public const string ClearHistory = "Clear history";
    public const string ConfirmClearHistory = "Delete all saved fixes?";
    public static string HistoryDetail(string original, string result) => "Original:\r\n" + original + "\r\n\r\nResult:\r\n" + result;
}
