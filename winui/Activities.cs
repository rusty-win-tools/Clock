using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace RustyClock;

public sealed record LapSummary(string Number, string Split, string Total, string Tag)
{
    public string Description => $"Lap {Number} · Split {Split} · Elapsed {Total} {Tag}".TrimEnd();
}

public sealed partial class MainWindow
{
    private const int LapLimit = 1000;
    private readonly List<AlarmRow> alarmControls = [];
    private readonly List<TimerRow> timerControls = [];
    private readonly ToggleSwitch hour24 = new(), showSeconds = new(), onTop = new(), sound = new(), flash = new(), restore = new();
    private readonly ComboBox snooze = new() { ItemsSource = new[] { 1, 3, 5, 10, 15, 30 } };
    private readonly TextBlock displayTime = new(), displayCity = new();
    private sealed record AlarmRow(TextBlock Time, TextBlock Schedule, TextBlock Next, ToggleSwitch Enabled);
    private sealed record TimerRow(TextBlock Time, TextBlock Detail, TextBlock Total, Button Action, Button Reset, ProgressBar Progress);

    internal static Style StyleFor(string key) => (Style)Application.Current.Resources[key];
    internal static Border Card(UIElement child) => new() { Style = StyleFor("Card"), Child = child };
    internal static TextBlock Caption(string text) => new() { Text = text, Style = StyleFor("Caption") };
    private static TextBlock Hint(string text) => new() { Text = text, Style = StyleFor("Hint") };
    internal static TextBlock Label(string text) => new() { Text = text, Style = StyleFor("SectionTitle") };

    private static Viewbox TimeBox(TextBlock time) => new()
    {
        Child = time, StretchDirection = StretchDirection.DownOnly, HorizontalAlignment = HorizontalAlignment.Left
    };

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

    private static Grid Between(FrameworkElement left, FrameworkElement right)
    {
        var row = new Grid { ColumnSpacing = 10 };
        row.ColumnDefinitions.Add(new ColumnDefinition());
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(right, 1);
        row.Children.Add(left);
        row.Children.Add(right);
        return row;
    }

    private Border ActivityCard(uint id, string name, Func<Task> edit, TextBlock time, FrameworkElement action, UIElement detail)
    {
        var title = Label(name);
        ToolTipService.SetToolTip(title, name);
        var change = IconButton("\uE70F", $"Edit {name}");
        change.Click += async (_, _) => await edit();
        var options = new StackPanel { Orientation = Orientation.Horizontal, Children = { change, RemoveButton(id, name) } };
        return Card(new StackPanel
        {
            Spacing = 10, Children = { Between(title, options), Between(TimeBox(time), action), detail }
        });
    }

    private void BuildControls()
    {
        Button Preset(int minutes)
        {
            var button = new Button
            {
                HorizontalAlignment = HorizontalAlignment.Stretch,
                Padding = new(8, 9, 8, 9),
                Content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6,
                    Children = { new FontIcon { Glyph = "\uE768", FontSize = 12 }, new TextBlock { Text = $"{minutes} min" } } }
            };
            AutomationProperties.SetName(button, $"Start a {minutes}-minute timer");
            button.Click += async (_, _) => await EditAsync(new { op = "timer", label = $"{minutes} min timer",
                seconds = minutes * 60, start = true });
            return button;
        }
        Presets.Child = RustyUi.Tiles(new[] { 1, 5, 10, 15, 25, 45 }.Select(Preset), 98, 6);
        NoLaps.Child = RustyUi.Empty("\uE916", "No laps recorded", "Start the stopwatch, then choose Lap or press L to record a split.");

        var display = new StackPanel { Spacing = 10, Children = { Label("Display") } };
        var alerts = new StackPanel { Spacing = 10, Children = { Label("Alarms and timers") } };
        void AddOption(StackPanel group, string glyph, string name, Control control)
        {
            AutomationProperties.SetName(control, name);
            var icon = new FontIcon { Glyph = glyph, FontSize = 17, Width = 24 };
            var text = new TextBlock { Text = name, TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };
            group.Children.Add(Row(icon, text, control));
            if (control is ToggleSwitch toggle) toggle.Toggled += async (_, _) => await SaveSettingsAsync();
        }
        displayTime.Style = StyleFor("TimeReading");
        displayCity.Style = StyleFor("Hint");
        display.Children.Add(RustyUi.Inset(new StackPanel { Spacing = 3, Children = { displayCity, TimeBox(displayTime) } }));
        AddOption(display, "\uE917", "24-hour time", hour24);
        AddOption(display, "\uE916", "Show seconds", showSeconds);
        AddOption(display, "\uE718", "Keep Mini on top", onTop);
        AddOption(alerts, "\uE767", "Play a Windows notification sound", sound);
        AddOption(alerts, "\uEA8F", "Flash the taskbar button", flash);
        AddOption(alerts, "\uE8A7", "Restore the minimized window", restore);
        AddOption(alerts, "\uE708", "Snooze length in minutes", snooze);
        alerts.Children.Add(Hint("Keep Clock open and Windows awake for alerts. You can minimize the window."));
        snooze.SelectionChanged += async (_, _) => await SaveSettingsAsync();
        Preferences.Child = RustyUi.Pair(Card(display), Card(alerts), 760, .9);
    }

    private void DrawSettings(ClockView current)
    {
        displayTime.Text = current.Primary.Time;
        displayCity.Text = $"{current.Primary.Name}  ·  {current.Primary.Offset}";
        var settings = current.Settings;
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

    private void DrawAlarms(ClockView current, ClockView? previous)
    {
        var alarms = current.Alarms;
        string count = alarms.Length == 0 ? "" : $"{alarms.Count(a => a.Next != null)} of {alarms.Length} enabled  ·  ";
        AlarmSummary.Text = $"{count}Alarms ring while Clock is open and Windows is awake.";
        if (previous == null || !previous.Alarms.Select(a => (a.Id, a.Label)).SequenceEqual(alarms.Select(a => (a.Id, a.Label))))
        {
            alarmControls.Clear();
            AlarmRows.Child = alarms.Length == 0
                ? RustyUi.Empty("\uEA8F", "No alarms yet", "Choose Add alarm for a one-time or repeating alarm in any saved time zone.")
                : RustyUi.Tiles(alarms.Select(CreateAlarm), 340, 3);
        }
        for (int i = 0; i < alarms.Length; i++)
        {
            var alarm = alarms[i];
            var row = alarmControls[i];
            row.Time.Text = alarm.Time;
            row.Schedule.Text = $"{alarm.Repeat}  ·  {ZoneLabel(alarm.Zone)}";
            row.Next.Text = alarm.Next == null ? "Not scheduled" : $"Next: {alarm.Next}";
            row.Enabled.IsOn = alarm.Next != null;
        }
    }

    private Border CreateAlarm(Alarm alarm)
    {
        var time = new TextBlock { Style = StyleFor("TimeReading") };
        var enabled = new ToggleSwitch { VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(enabled, $"Enable {alarm.Label}");
        enabled.Toggled += async (_, _) =>
        {
            if (!rendering) await EditAsync(new { op = "enable", alarm.Id, enabled = enabled.IsOn });
        };
        var schedule = new TextBlock { TextWrapping = TextWrapping.Wrap };
        var next = Hint("");
        alarmControls.Add(new(time, schedule, next, enabled));
        return ActivityCard(alarm.Id, alarm.Label, () => AlarmDialogAsync(view?.Alarms.FirstOrDefault(a => a.Id == alarm.Id)),
            time, enabled, new StackPanel { Spacing = 4, Children = { schedule, next } });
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
        var list = new StackPanel { MinWidth = 352, Spacing = 10, Padding = new(0, 0, 10, 0) };
        var review = new ContentDialog
        {
            Title = "Alerts", CloseButtonText = "Close",
            Content = new ScrollViewer { Content = list, MaxHeight = Math.Max(180, Root.ActualHeight - 220) }
        };
        object? request = null;
        foreach (var alert in view.Alerts)
        {
            var actions = RustyUi.Toolbar();
            void AddAction(string label, string op)
            {
                var button = new Button { Content = label };
                AutomationProperties.SetName(button, $"{label} · {alert.Label}");
                button.Click += (_, _) =>
                {
                    request = new { op, alert.Id };
                    review.Hide();
                };
                actions.Children.Add(button);
            }
            AddAction("Dismiss", "dismiss");
            if (alert.Status != "Snoozed until") AddAction($"Snooze {view.Settings.Snooze} min", "snooze");
            var title = Label(alert.Label);
            title.TextWrapping = TextWrapping.Wrap;
            list.Children.Add(Card(new StackPanel { Spacing = 8, Children =
            {
                Between(title, RustyUi.Badge(alert.Kind)), Hint($"{alert.Status} {alert.When}"), actions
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
            TimerRows.Child = current.Timers.Length == 0
                ? RustyUi.Empty("\uE917", "No timers yet", "Choose a preset to start immediately or add a timer with a custom duration.")
                : RustyUi.Tiles(current.Timers.Select(CreateTimer), 340, 3);
        }
        for (int i = 0; i < current.Timers.Length; i++)
        {
            var timer = current.Timers[i];
            var row = timerControls[i];
            row.Time.Text = timer.Time;
            row.Detail.Text = timer.Detail;
            row.Total.Text = $"{Duration(timer.Seconds * 1000L, false)} total";
            if (!Equals(row.Action.Content, timer.Button))
            {
                row.Action.Content = timer.Button;
                AutomationProperties.SetName(row.Action, $"{timer.Button} {timer.Label}");
            }
            row.Reset.IsEnabled = timer.Detail != "Ready";
            row.Progress.Value = timer.Remaining / (timer.Seconds * 1000d);
        }
    }

    private Border CreateTimer(Countdown timer)
    {
        var time = new TextBlock { Style = StyleFor("TimeReading") };
        var action = new Button { MinWidth = 82, Style = StyleFor("AccentButtonStyle") };
        action.Click += async (_, _) => await EditAsync(new { op = "toggle_timer", timer.Id });
        var reset = IconButton("\uE72C", $"Reset {timer.Label}");
        reset.Click += async (_, _) =>
        {
            if (await ConfirmAsync($"Reset {timer.Label}?", "Return to the original duration and stop counting.", "Reset"))
                await EditAsync(new { op = "reset_timer", timer.Id });
        };
        var controls = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, Children = { action, reset } };
        var detail = Hint("");
        var total = RustyUi.Cell("", numeric: true, muted: true);
        var progress = new ProgressBar { Maximum = 1 };
        AutomationProperties.SetName(progress, $"{timer.Label} time remaining");
        timerControls.Add(new(time, detail, total, action, reset, progress));
        var status = new StackPanel { Spacing = 8, Children = { progress, Between(detail, total) } };
        return ActivityCard(timer.Id, timer.Label, () => TimerDialogAsync(view?.Timers.FirstOrDefault(t => t.Id == timer.Id)),
            time, controls, status);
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
            LapTime.Text = view.Laps.Length >= LapLimit ? "1,000 laps recorded. Copy before resetting." :
                $"Lap {view.Laps.Length + 1}  ·  {Duration(elapsed - view.Laps.LastOrDefault())}";
        }
    }

    private void DrawWatch(ClockView current, ClockView? previous)
    {
        DrawElapsed();
        WatchToggle.Content = WatchButton(current);
        WatchState.Text = current.Running ? "Running" : current.Elapsed > 0 ? "Paused" : "Ready";
        LapButton.IsEnabled = current.Running && current.Laps.Length < LapLimit;
        ResetWatchButton.IsEnabled = current.Running || current.Elapsed > 0;
        if (previous != null && previous.Laps.SequenceEqual(current.Laps)) return;
        var laps = current.Laps;
        LapTitle.Text = laps.Length == 0 ? "Laps" : $"Laps  ·  {laps.Length:N0}";
        CopyButton.IsEnabled = laps.Length > 0;
        NoLaps.Visibility = ShowIf(laps.Length == 0);
        LapHistory.Visibility = ShowIf(laps.Length > 0);
        LapStats.Visibility = ShowIf(laps.Length > 1);
        var splits = laps.Select((total, i) => total - (i == 0 ? 0 : laps[i - 1])).ToArray();
        var fastest = Array.IndexOf(splits, splits.DefaultIfEmpty().Min());
        var slowest = Array.IndexOf(splits, splits.DefaultIfEmpty().Max());
        if (laps.Length > 1)
        {
            static Grid Stat(string label, string lap, long split) => RustyUi.Cells(
                (RustyUi.Cell(label), 1), (RustyUi.Cell(lap, muted: true), .85), (RustyUi.Cell(Duration(split), numeric: true), 1.4));
            LapStats.Child = Card(new StackPanel { Spacing = 10, Children =
            {
                Label("Split times"),
                Stat("Fastest", $"Lap {fastest + 1}", splits[fastest]),
                Stat("Average", "All laps", laps[^1] / laps.Length),
                Stat("Slowest", $"Lap {slowest + 1}", splits[slowest])
            } });
        }
        LapList.ItemsSource = Enumerable.Range(0, laps.Length).Reverse().Select(i =>
        {
            var tag = fastest == slowest ? "" : i == fastest ? "Fastest" : i == slowest ? "Slowest" : "";
            return new LapSummary($"{i + 1}", Duration(splits[i]), Duration(laps[i]), tag);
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
