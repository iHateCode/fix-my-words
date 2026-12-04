namespace FixMyWords.Windows;

/// <summary>Small helpers so every control has a name for screen readers and a sensible tab order.</summary>
public static class A11y
{
    public static T Named<T>(this T control, string name, string? description = null) where T : Control
    {
        control.AccessibleName = name;
        if (description != null) control.AccessibleDescription = description;
        return control;
    }

    /// <summary>Tab order follows the order given. Labels are left out: they are not tab stops.</summary>
    public static void Order(params Control[] controls)
    {
        for (var i = 0; i < controls.Length; i++)
        {
            controls[i].TabIndex = i;
            controls[i].TabStop = true;
        }
    }

    /// <summary>Has the screen reader read <paramref name="text"/> now (best effort; older readers ignore it).</summary>
    public static void Announce(Control control, string text)
    {
        try
        {
            control.AccessibilityObject.RaiseAutomationNotification(
                System.Windows.Forms.Automation.AutomationNotificationKind.ActionCompleted,
                System.Windows.Forms.Automation.AutomationNotificationProcessing.ImportantMostRecent, text);
        }
        catch { /* no screen reader, or the control has no handle yet */ }
    }
}
