using System.Diagnostics;
using System.Reflection;

namespace FixMyWords.Windows;

/// <summary>Version, licence and the notices for the software the Windows app is built on.</summary>
public sealed class AboutForm : Form
{
    public AboutForm()
    {
        AutoScaleDimensions = new SizeF(96F, 96F);
        AutoScaleMode = AutoScaleMode.Dpi;
        Text = Strings.AboutTitle;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = ShowInTaskbar = false;
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(420, 250);

        var version = Assembly.GetExecutingAssembly().GetName().Version?.ToString(3) ?? "?";
        var title = new Label { Left = 12, Top = 12, AutoSize = true, Text = Strings.AppName + " " + version, Font = new Font(Font, FontStyle.Bold) };
        var licence = Link(40, Strings.AboutLicence, Strings.LicenceUrl);
        var notices = new Label { Left = 12, Top = 70, Width = 396, Height = 56, Text = Strings.AboutNotices };
        var dotnet = Link(130, Strings.AboutDotNet, Strings.DotNetUrl);
        var winforms = Link(154, Strings.AboutWinForms, Strings.WinFormsUrl);
        var all = Link(178, Strings.AboutAllNotices, Strings.NoticesUrl);
        var ok = new Button { Text = Strings.Close, Left = 333, Top = 210, Width = 75, DialogResult = DialogResult.OK };
        AcceptButton = CancelButton = ok; // Enter and Esc both close

        Controls.AddRange(new Control[] { title, licence, notices, dotnet, winforms, all, ok });
        title.Named(title.Text);
        notices.Named(Strings.AboutNotices);
        ok.Named(Strings.Close);
        A11y.Order(licence, dotnet, winforms, all, ok);
    }

    private LinkLabel Link(int top, string text, string url)
    {
        var link = new LinkLabel { Left = 12, Top = top, AutoSize = true, Text = text }.Named(text);
        link.LinkClicked += (_, _) =>
        {
            try { Process.Start(new ProcessStartInfo(url) { UseShellExecute = true }); }
            catch (Exception e) { Log.Error("open link", e); }
        };
        return link;
    }
}
