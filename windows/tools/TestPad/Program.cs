// The "other app" to fix text in: the Windows twin of the Mac TestPad (TestPad/TestPadApp.swift).
// Two windows, each a plain multi-line text box with a stable automation id, so a UI test can find them:
//   "Pad"        automation id "pad1"
//   "Second pad" automation id "pad2": somewhere to move focus for the paste guard test
// Options:  --text "hello"  fills Pad.   --bottom-gap 40  lifts Pad that many pixels above the bottom of the work area.
// The Mac TestPad's "Copy-only pad" (hides its selection from accessibility so the app must fall back to Ctrl+C)
// has no twin yet.
using System.Drawing;
using System.Windows.Forms;

ApplicationConfiguration.Initialize();

var options = new Dictionary<string, string>();
for (var i = 0; i + 1 < args.Length; i += 2)
    if (args[i].StartsWith("--")) options[args[i][2..]] = args[i + 1];

var work = Screen.PrimaryScreen?.WorkingArea ?? new Rectangle(0, 0, 1280, 800);
var pad = MakePad("Pad", "pad1", new Point(work.Left + 60, work.Top + 60), options.GetValueOrDefault("text", ""));
var second = MakePad("Second pad", "pad2", new Point(work.Left + 560, work.Top + 200), "");
if (int.TryParse(options.GetValueOrDefault("bottom-gap"), out var gap))
{
    pad.Height = 160;
    pad.Top = work.Bottom - gap - pad.Height;
}

second.Show();
Application.Run(pad);

static Form MakePad(string title, string id, Point at, string text)
{
    var box = new TextBox
    {
        Multiline = true, AcceptsReturn = true, AcceptsTab = false, ScrollBars = ScrollBars.Vertical, Dock = DockStyle.Fill,
        Font = new Font("Segoe UI", 12), Text = text, Name = id, AccessibleName = id,
    };
    var form = new Form
    {
        Text = title, StartPosition = FormStartPosition.Manual, Location = at, Size = new Size(480, 280), Name = id + "Window",
    };
    form.Controls.Add(box);
    return form;
}
