namespace FixMyWords.Windows;

public static class DpiPlacement
{
    /// <summary>
    /// A top-left corner just below and right of <paramref name="anchor"/> (a caret or the mouse), pulled back so a
    /// window of <paramref name="size"/> stays fully on the screen that holds the anchor. All values are real pixels:
    /// the app is per-monitor DPI aware, so screen and caret coordinates agree.
    /// </summary>
    public static Point Near(Point anchor, Size size)
    {
        var area = Screen.FromPoint(anchor).WorkingArea;
        var gap = 12;
        return new Point(
            Math.Clamp(anchor.X + gap, area.Left, Math.Max(area.Left, area.Right - size.Width)),
            Math.Clamp(anchor.Y + gap, area.Top, Math.Max(area.Top, area.Bottom - size.Height)));
    }
}
