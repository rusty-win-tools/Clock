using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace RustyClock;

public sealed record LapSummary(string Number, string Split, string Total, string Tag);

public sealed partial class MainWindow
{
    private readonly List<TimerRow> timerControls = [];
    private readonly ToggleSwitch hour24 = new(), showSeconds = new(), onTop = new(), sound = new(), flash = new(), restore = new();
    private readonly ComboBox snooze = new() { ItemsSource = new[] { 1, 3, 5, 10, 15, 30 } };
    private sealed record TimerRow(TextBlock Time, TextBlock Detail, Button Action, Button Reset, ProgressBar Progress);

    internal static Style StyleFor(string key) => (Style)Application.Current.Resources[key];
    internal static Border Card(UIElement child) => new() { Style = StyleFor("Card"), Child = child };
    internal static TextBlock Caption(string text) => new() { Text = text, Style = StyleFor("Caption") };
    internal static TextBlock Label(string text) => new() { Text = text, FontSize = 16, FontWeight = FontWeights.SemiBold,
        TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };

    internal static Button IconButton(string glyph, string name)
    {
        var button = new Button { Style = StyleFor("SubtleButtonStyle"), Width = 34, Height = 34, Padding = new(0),
            Content = new FontIcon { Glyph = glyph, FontSize = 15 } };
        AutomationProperties.SetName(button, name);
        ToolTipService.SetToolTip(button, name);
        return button;
    }

    internal static Grid Row(FrameworkElement left, FrameworkElement center, FrameworkElement right)
    {
        var row = new Grid { ColumnSpacing = 10 };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition());
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(center, 1);
        Grid.SetColumn(right, 2);
        row.Children.Add(left);
        row.Children.Add(center);
        row.Children.Add(right);
        return row;
    }

    private static Border EmptyCard(string title, string hint) => Card(new StackPanel
    {
        Spacing = 6, Margin = new(0, 18, 0, 18), HorizontalAlignment = HorizontalAlignment.Center,
        Children = { new TextBlock { Text = title, Style = StyleFor("SectionTitle"), HorizontalAlignment = HorizontalAlignment.Center }, Caption(hint) }
    });

    private void BuildControls()
    {
        foreach (int minutes in new[] { 1, 5, 10, 15, 25, 45 })
        {
            var button = new Button { Content = $"{minutes} min", HorizontalAlignment = HorizontalAlignment.Stretch };
            Grid.SetColumn(button, Presets.ColumnDefinitions.Count);
            Presets.ColumnDefinitions.Add(new ColumnDefinition());
            Presets.Children.Add(button);
            button.Click += async (_, _) => await EditAsync(new { op = "timer", label = $"{minutes} min timer",
                seconds = minutes * 60, start = true });
        }
        void AddOption(StackPanel group, string glyph, string name, Control control)
        {
            AutomationProperties.SetName(control, name);
            var icon = new FontIcon { Glyph = glyph, FontSize = 17, Width = 30 };
            group.Children.Add(Row(icon, new TextBlock { Text = name, VerticalAlignment = VerticalAlignment.Center }, control));
            if (control is ToggleSwitch toggle) toggle.Toggled += async (_, _) => await SaveSettingsAsync();
        }
        AddOption(DisplayOptions, "\uE917", "24-hour time", hour24);
        AddOption(DisplayOptions, "\uE916", "Show seconds", showSeconds);
        AddOption(DisplayOptions, "\uE718", "Keep Mini on top", onTop);
        AddOption(AlertOptions, "\uE767", "Play a Windows notification sound", sound);
        AddOption(AlertOptions, "\uEA8F", "Flash the taskbar button", flash);
        AddOption(AlertOptions, "\uE8A7", "Restore the minimized window", restore);
        AddOption(AlertOptions, "\uE708", "Snooze length in minutes", snooze);
        snooze.SelectionChanged += async (_, _) => await SaveSettingsAsync();
    }

    private void DrawSettings(ClockSettings settings)
    {
        hour24.IsOn = settings.Hour24;
        showSeconds.IsOn = settings.Seconds;
        onTop.IsOn = settings.AlwaysOnTop;
        sound.IsOn = settings.Sound;
        flash.IsOn = settings.Flash;
        restore.IsOn = settings.Restore;
        snooze.SelectedItem = settings.Snooze;
    }

    private async Task SaveSettingsAsync()
    {
        if (rendering || snooze.SelectedItem is not int minutes) return;
        var settings = new ClockSettings(hour24.IsOn, showSeconds.IsOn, onTop.IsOn, sound.IsOn,
            flash.IsOn, restore.IsOn, minutes);
        await EditAsync(new { op = "settings", settings });
    }

    private void DrawAlarms(ClockView current)
    {
        AlarmRows.Children.Clear();
        if (current.Alarms.Length == 0)
            AlarmRows.Children.Add(EmptyCard("No alarms yet", "Add a one-time or repeating alarm in any saved time zone."));
        foreach (var alarm in current.Alarms)
        {
            var time = new TextBlock { Text = alarm.Time, FontSize = 31, FontWeight = FontWeights.SemiBold, Width = 150,
                VerticalAlignment = VerticalAlignment.Center };
            var detail = new StackPanel { Spacing = 4, VerticalAlignment = VerticalAlignment.Center };
            detail.Children.Add(Label(alarm.Label));
            detail.Children.Add(Caption($"{alarm.Repeat}  ·  {ZoneLabel(alarm.Zone)}"));
            if (alarm.Next != null) detail.Children.Add(Caption($"Next: {alarm.Next}"));
            var enabled = new ToggleSwitch { IsOn = alarm.Next != null };
            AutomationProperties.SetName(enabled, alarm.Label);
            enabled.Toggled += async (_, _) => await EditAsync(new { op = "enable", alarm.Id, enabled = enabled.IsOn });
            var edit = IconButton("\uE70F", $"Edit {alarm.Label}");
            edit.Click += async (_, _) => await AlarmDialogAsync(alarm);
            var remove = RemoveButton(alarm.Id, alarm.Label);
            var actions = new StackPanel { Orientation = Orientation.Horizontal, Children = { enabled, edit, remove } };
            AlarmRows.Children.Add(Card(Row(time, detail, actions)));
        }
    }

    private Button RemoveButton(uint id, string name)
    {
        var remove = IconButton("\uE74D", $"Remove {name}");
        remove.Click += async (_, _) =>
        {
            if (await ConfirmAsync($"Remove {name}?", "This also clears its outstanding alert.", "Remove"))
                await EditAsync(new { op = "remove", id });
        };
        return remove;
    }

    private async Task RingAsync(Alert alert)
    {
        var result = await ShowDialogAsync(new ContentDialog
        {
            Title = alert.Label,
            Content = $"{alert.Kind}  ·  {alert.When}",
            PrimaryButtonText = "Dismiss",
            SecondaryButtonText = $"Snooze {view?.Settings.Snooze} min",
            CloseButtonText = "Later"
        });
        if (result != ContentDialogResult.None)
            await EditAsync(new { op = result == ContentDialogResult.Primary ? "dismiss" : "snooze", alert.Id });
    }

    private async void ShowAlerts(object sender, RoutedEventArgs e)
    {
        if (view == null) return;
        var list = new StackPanel { MinWidth = 410, Spacing = 10 };
        var review = new ContentDialog { Title = "Alerts", Content = list, CloseButtonText = "Close" };
        object? request = null;
        foreach (var alert in view.Alerts)
        {
            var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            void AddAction(string label, string op)
            {
                var button = new Button { Content = label };
                button.Click += (_, _) =>
                {
                    request = new { op, alert.Id };
                    review.Hide();
                };
                actions.Children.Add(button);
            }
            AddAction("Dismiss", "dismiss");
            if (alert.Status != "Snoozed until") AddAction($"Snooze {view.Settings.Snooze} min", "snooze");
            list.Children.Add(Card(new StackPanel { Spacing = 6, Children =
            {
                Label(alert.Label), Caption($"{alert.Kind}  ·  {alert.Status} {alert.When}"), actions
            } }));
        }
        await ShowDialogAsync(review);
        if (request != null) await EditAsync(request);
    }

    private void DrawTimers(ClockView current, ClockView? previous)
    {
        if (previous == null || !previous.Timers.Select(t => (t.Id, t.Label)).SequenceEqual(current.Timers.Select(t => (t.Id, t.Label))))
        {
            timerControls.Clear();
            TimerRows.Children.Clear();
            if (current.Timers.Length == 0)
                TimerRows.Children.Add(EmptyCard("Ready when you are", "Start a preset above, or add a timer with a custom duration."));
            foreach (var timer in current.Timers)
            {
                var name = Label(timer.Label);
                var time = new TextBlock { FontSize = 30, FontWeight = FontWeights.SemiBold, Width = 148,
                    VerticalAlignment = VerticalAlignment.Center };
                var detail = Caption("");
                var action = new Button { MinWidth = 84, Style = StyleFor("AccentButtonStyle") };
                action.Click += async (_, _) => await EditAsync(new { op = "toggle_timer", timer.Id });
                var reset = IconButton("\uE72C", $"Reset {timer.Label}");
                reset.Click += async (_, _) =>
                {
                    if (await ConfirmAsync($"Reset {timer.Label}?", "Return to the original duration and stop counting.", "Reset"))
                        await EditAsync(new { op = "reset_timer", timer.Id });
                };
                var edit = IconButton("\uE70F", $"Edit {timer.Label}");
                edit.Click += async (_, _) => await TimerDialogAsync(view?.Timers.FirstOrDefault(t => t.Id == timer.Id));
                var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4,
                    Children = { action, reset, edit, RemoveButton(timer.Id, timer.Label) } };
                var labels = new StackPanel { Spacing = 4, VerticalAlignment = VerticalAlignment.Center, Children = { name, detail } };
                var progress = new ProgressBar { Maximum = 1 };
                AutomationProperties.SetName(progress, $"{timer.Label} time remaining");
                timerControls.Add(new(time, detail, action, reset, progress));
                TimerRows.Children.Add(Card(new StackPanel { Spacing = 14, Children = { Row(time, labels, actions), progress } }));
            }
        }
        for (int i = 0; i < current.Timers.Length; i++)
        {
            var timer = current.Timers[i];
            var row = timerControls[i];
            row.Time.Text = timer.Time;
            row.Detail.Text = $"{timer.Detail}  ·  {Duration(timer.Seconds * 1000L, false)} total";
            row.Action.Content = timer.Button;
            row.Reset.IsEnabled = timer.Detail != "Ready";
            row.Progress.Value = timer.Remaining / (timer.Seconds * 1000d);
        }
    }

    private static string Duration(long ms, bool fractions = true) =>
        $"{ms / 3600000:00}:{ms / 60000 % 60:00}:{ms / 1000 % 60:00}" + (fractions ? $".{ms / 10 % 100:00}" : "");

    private static string WatchButton(ClockView current) => current.Running ? "Pause" : current.Elapsed > 0 ? "Resume" : "Start";

    private void DrawElapsed()
    {
        if (view == null) return;
        // Interpolate between Rust snapshots for smooth rendering, never for recording laps.
        long elapsed = view.Elapsed + (view.Running ? (long)System.Diagnostics.Stopwatch.GetElapsedTime(receivedAt).TotalMilliseconds : 0);
        if (IsMini) MiniTime.Text = Duration(elapsed);
        else
        {
            Elapsed.Text = Duration(elapsed);
            LapTime.Text = $"Lap {view.Laps.Length + 1}  ·  {Duration(elapsed - view.Laps.LastOrDefault())}";
        }
    }

    private void DrawWatch(ClockView current, ClockView? previous)
    {
        DrawElapsed();
        WatchToggle.Content = WatchButton(current);
        LapButton.IsEnabled = current.Running;
        ResetWatchButton.IsEnabled = current.Running || current.Elapsed > 0;
        if (previous != null && previous.Laps.SequenceEqual(current.Laps)) return;
        var laps = current.Laps;
        CopyButton.IsEnabled = laps.Length > 0;
        NoLaps.Visibility = ShowIf(laps.Length == 0);
        LapList.Visibility = ShowIf(laps.Length > 0);
        var splits = laps.Select((total, i) => total - (i == 0 ? 0 : laps[i - 1])).ToArray();
        var fastest = Array.IndexOf(splits, splits.DefaultIfEmpty().Min());
        var slowest = Array.IndexOf(splits, splits.DefaultIfEmpty().Max());
        LapList.ItemsSource = Enumerable.Range(0, laps.Length).Reverse().Select(i =>
        {
            var tag = fastest == slowest ? "" : i == fastest ? "Fastest" : i == slowest ? "Slowest" : "";
            return new LapSummary($"Lap {i + 1}", $"Split   {Duration(splits[i])}", $"Total   {Duration(laps[i])}", tag);
        }).ToArray();
    }

    private async void ToggleWatch(object sender, RoutedEventArgs e) => await EditAsync(new { op = "toggle_watch" });
    private async void RecordLap(object sender, RoutedEventArgs e) => await EditAsync(new { op = "lap" });
    private async void ResetWatch(object sender, RoutedEventArgs e) => await ResetWatchAsync();

    private async Task ResetWatchAsync()
    {
        if (ResetWatchButton.IsEnabled && await ConfirmAsync("Reset stopwatch?", "This clears the elapsed time and all recorded laps.", "Reset"))
            await EditAsync(new { op = "reset_watch" });
    }

    private void CopyLaps(object sender, RoutedEventArgs e)
    {
        if (view == null) return;
        var laps = view.Laps;
        var lines = laps.Select((t, i) => $"{i + 1}\t{Duration(t - (i == 0 ? 0 : laps[i - 1]))}\t{Duration(t)}");
        var data = new DataPackage();
        data.SetText("Lap\tSplit\tElapsed\r\n" + string.Join("\r\n", lines));
        try { Clipboard.SetContent(data); }
        catch (System.Runtime.InteropServices.COMException error)
        {
            Report($"Could not copy laps. {error.Message}");
        }
    }
}
