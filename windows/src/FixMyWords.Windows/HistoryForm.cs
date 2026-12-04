namespace FixMyWords.Windows;

public sealed class HistoryForm : Form
{
    private readonly HistoryStore _store;
    private readonly ListView _list = new() { Dock = DockStyle.Top, Height = 220, View = View.Details, FullRowSelect = true };
    private readonly TextBox _detail = new() { Dock = DockStyle.Fill, Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Vertical };
    private readonly TextBox _search = new() { Dock = DockStyle.Top, PlaceholderText = Strings.HistorySearch };

    public HistoryForm(HistoryStore store, AppSettings settings)
    {
        _store = store;
        AutoScaleDimensions = new SizeF(96F, 96F); // scale with the DPI of the screen it opens on
        AutoScaleMode = AutoScaleMode.Dpi;
        Text = Strings.HistoryTitle;
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(640, 450);

        _list.Columns.Add(Strings.ColumnWhen, 130);
        _list.Columns.Add(Strings.ColumnCommand, 110);
        _list.Columns.Add(Strings.ColumnOriginal, 190);
        _list.Columns.Add(Strings.ColumnResult, 190);

        var clear = new Button { Text = Strings.ClearHistory, Dock = DockStyle.Bottom };
        clear.Click += (_, _) =>
        {
            if (MessageBox.Show(Strings.ConfirmClearHistory, Strings.AppName, MessageBoxButtons.YesNo) != DialogResult.Yes) return;
            store.Clear();
            Refill();
        };

        _search.TextChanged += (_, _) => Refill();
        _list.SelectedIndexChanged += (_, _) =>
        {
            if (_list.SelectedItems.Count == 1 && _list.SelectedItems[0].Tag is HistoryEntry e)
                _detail.Text = Strings.HistoryDetail(e.Original, e.Result);
        };

        // Dock order: later-added controls dock first.
        Controls.Add(_detail);
        Controls.Add(clear);
        Controls.Add(_list);
        Controls.Add(_search);
        _search.Named(Strings.HistorySearch);
        _list.Named(Strings.AccessHistoryList);
        _detail.Named(Strings.AccessHistoryDetail);
        clear.Named(Strings.ClearHistory);
        A11y.Order(_search, _list, _detail, clear);
        if (!settings.HistoryEnabled) _detail.Text = Strings.HistoryOff;
        Refill();
    }

    // Newest first; the search matches the command name, the original and the result, ignoring case.
    private void Refill()
    {
        var query = _search.Text.Trim();
        _list.Items.Clear();
        _detail.Clear();
        foreach (var e in _store.Entries.Reverse())
        {
            if (query.Length > 0 && !Matches(e, query)) continue;
            _list.Items.Add(new ListViewItem(new[] { e.Time.ToLocalTime().ToString("g"), e.Command, Short(e.Original), Short(e.Result) }) { Tag = e });
        }
    }

    private static bool Matches(HistoryEntry e, string query) =>
        e.Command.Contains(query, StringComparison.CurrentCultureIgnoreCase) ||
        e.Original.Contains(query, StringComparison.CurrentCultureIgnoreCase) ||
        e.Result.Contains(query, StringComparison.CurrentCultureIgnoreCase);

    private static string Short(string s) => (s.Length > 40 ? s[..40] + "…" : s).Replace("\r", " ").Replace("\n", " ");
}
