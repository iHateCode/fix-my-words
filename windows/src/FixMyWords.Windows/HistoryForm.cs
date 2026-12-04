namespace FixMyWords.Windows;

public sealed class HistoryForm : Form
{
    public HistoryForm(IReadOnlyList<HistoryEntry> entries)
    {
        Text = "Fix My Words history";
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(640, 420);

        var list = new ListView { Dock = DockStyle.Top, Height = 220, View = View.Details, FullRowSelect = true };
        list.Columns.Add("When", 130);
        list.Columns.Add("Command", 110);
        list.Columns.Add("Original", 190);
        list.Columns.Add("Result", 190);
        var detail = new TextBox { Dock = DockStyle.Fill, Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Vertical };

        foreach (var e in entries.Reverse())
        {
            var item = new ListViewItem(new[] { e.Time.ToLocalTime().ToString("g"), e.Command, Short(e.Original), Short(e.Result) })
            { Tag = e };
            list.Items.Add(item);
        }
        list.SelectedIndexChanged += (_, _) =>
        {
            if (list.SelectedItems.Count == 1 && list.SelectedItems[0].Tag is HistoryEntry e)
                detail.Text = "Original:\r\n" + e.Original + "\r\n\r\nResult:\r\n" + e.Result;
        };

        Controls.Add(detail);
        Controls.Add(list);
    }

    private static string Short(string s) => (s.Length > 40 ? s[..40] + "…" : s).Replace("\r", " ").Replace("\n", " ");
}
