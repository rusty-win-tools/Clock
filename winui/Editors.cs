using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace RustyClock;

public sealed partial class MainWindow
{
    private async void AddNew(object sender, RoutedEventArgs e) => await EditorAsync();

    private Task EditorAsync() => page switch
    {
        0 => CityDialogAsync(),
        1 => AlarmDialogAsync(null),
        2 => TimerDialogAsync(null),
        _ => Task.CompletedTask
    };

    private static string ZoneLabel(string id) => id == "local" ? "Local time" : id.Replace('_', ' ');

    private static TextBox NameField(string label) => new() { Header = "Name", Text = label, MaxLength = 60 };

    private static ContentDialog Editor(string title, string button) => new()
    {
        Title = title, PrimaryButtonText = button, CloseButtonText = "Cancel",
        DefaultButton = ContentDialogButton.Primary
    };

    private async Task EditDialogAsync(ContentDialog editor, StackPanel form, Func<object> request)
    {
        var error = new InfoBar { Severity = InfoBarSeverity.Error, IsClosable = false };
        form.Children.Add(error);
        editor.Content = form;
        bool saving = false, changed = false;
        async Task SaveAsync()
        {
            if (client == null || saving || !editor.IsPrimaryButtonEnabled || disconnected || closing) return;
            saving = true;
            try
            {
                await client.ReadAsync<bool>(request());
                changed = true;
                editor.Hide();
            }
            catch (ClockException failure)
            {
                if (failure.Disconnected)
                {
                    editor.Hide();
                    Report(failure.Message, true);
                }
                else
                {
                    error.Message = failure.Message;
                    error.IsOpen = true;
                    error.StartBringIntoView();
                }
            }
            finally { saving = false; }
        }
        editor.PrimaryButtonClick += async (_, args) =>
        {
            args.Cancel = true;
            await SaveAsync();
        };
        var submit = new KeyboardAccelerator { Key = VirtualKey.Enter, Modifiers = VirtualKeyModifiers.Control };
        submit.Invoked += async (_, args) =>
        {
            args.Handled = true;
            await SaveAsync();
        };
        form.KeyboardAccelerators.Add(submit);
        await ShowDialogAsync(editor);
        if (changed) await RefreshAsync(true);
    }

    private async Task CityDialogAsync()
    {
        if (client == null || view == null) return;
        string[] all;
        try { all = await client.ReadAsync<string[]>(new { op = "cities" }); }
        catch (ClockException error)
        {
            Report(error.Message, error.Disconnected);
            return;
        }
        var saved = view.Zones.Select(z => z.Id).ToHashSet();
        var available = all.Where(id => !saved.Contains(id)).OrderBy(ZoneLabel).ToArray();
        var editor = Editor("Add city", "Add city");
        var search = new TextBox { Header = "City or region", PlaceholderText = "New York or Asia", MaxLength = 80 };
        var list = new ListView { SelectionMode = ListViewSelectionMode.Single, ItemContainerStyle = StyleFor("ResultItem") };
        AutomationProperties.SetName(list, "Available time zones");
        var empty = RustyUi.Empty("\uE721", "No new time zones found", "Try a different city or region. Saved zones are excluded.");
        var results = new Grid { Height = Math.Clamp(Root.ActualHeight - 310, 120, 300), Children = { list, empty } };
        var hint = Hint("");
        string[] choices = [];
        void Filter()
        {
            string query = search.Text.Trim().Replace('_', ' ');
            choices = available.Where(id => ZoneLabel(id).Contains(query, StringComparison.OrdinalIgnoreCase)).ToArray();
            list.ItemsSource = choices.Select(ZoneLabel).ToArray();
            list.SelectedIndex = choices.Length > 0 ? 0 : -1;
            editor.IsPrimaryButtonEnabled = choices.Length > 0;
            list.Visibility = ShowIf(choices.Length > 0);
            empty.Visibility = ShowIf(choices.Length == 0);
            hint.Text = choices.Length == 1 ? "1 available time zone" : $"{choices.Length} available time zones";
        }
        list.SelectionChanged += (_, _) => editor.IsPrimaryButtonEnabled = list.SelectedIndex >= 0;
        search.TextChanged += (_, _) => Filter();
        Filter();
        editor.Opened += (_, _) => search.Focus(FocusState.Programmatic);
        var form = new StackPanel { MinWidth = 350, Spacing = 10, Children = { search, hint, results } };
        await EditDialogAsync(editor, form, () => new { op = "add_city", zone = choices[list.SelectedIndex] });
    }

    private async Task TimerDialogAsync(Countdown? timer)
    {
        var editor = Editor(timer == null ? "Add timer" : "Edit timer", "Save");
        var name = NameField(timer?.Label ?? "Timer");
        static NumberBox Part(string header, int value, int max) => new()
        {
            Header = header, Value = value, HorizontalAlignment = HorizontalAlignment.Stretch, Minimum = 0, Maximum = max,
            SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Compact, SmallChange = 1
        };
        int total = timer?.Seconds ?? 300;
        var hours = Part("Hours", total / 3600, 99);
        var minutes = Part("Minutes", total / 60 % 60, 59);
        var seconds = Part("Seconds", total % 60, 59);
        var fields = RustyUi.Cells((hours, 1), (minutes, 1), (seconds, 1));
        var start = new CheckBox { Content = "Start immediately", IsChecked = timer == null };
        var range = Hint("Use whole numbers for a duration from 1 second to 99:59:59.");
        var form = new StackPanel { MinWidth = 350, Spacing = 12, Children = { name, fields, range, start } };
        if (timer != null) form.Children.Add(RustyUi.Inset(Hint("Saving resets this timer and clears its alert.")));
        var parts = new[] { hours, minutes, seconds };
        int DurationSeconds() => (int)hours.Value * 3600 + (int)minutes.Value * 60 + (int)seconds.Value;
        void Validate()
        {
            bool valid = parts.All(p => double.IsInteger(p.Value)) && DurationSeconds() > 0;
            editor.IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(name.Text) && valid;
            range.Visibility = ShowIf(!valid);
        }
        name.TextChanged += (_, _) => Validate();
        foreach (var box in parts) box.ValueChanged += (_, _) => Validate();
        Validate();
        editor.Opened += (_, _) => name.SelectAll();
        await EditDialogAsync(editor, form, () => new { op = "timer", id = timer?.Id, label = name.Text,
            seconds = DurationSeconds(), start = start.IsChecked == true });
    }

    private async Task AlarmDialogAsync(Alarm? alarm)
    {
        if (client == null || view == null) return;
        var editor = Editor(alarm == null ? "Add alarm" : "Edit alarm", "Save");
        var name = NameField(alarm?.Label ?? "Alarm");
        var enabled = new ToggleSwitch { IsOn = alarm == null || alarm.Next != null, VerticalAlignment = VerticalAlignment.Bottom };
        AutomationProperties.SetName(enabled, "Enable alarm");
        var time = new TimePicker
        {
            Header = "Alarm time",
            ClockIdentifier = view.Settings.Hour24 ? "24HourClock" : "12HourClock",
            Time = new TimeSpan(alarm?.Hour ?? 7, alarm?.Minute ?? 0, 0),
            HorizontalAlignment = HorizontalAlignment.Stretch
        };
        var selected = alarm?.Zone ?? "local";
        var ids = view.Zones.Select(z => z.Id).Append(selected).Distinct().ToArray();
        var zone = new ComboBox { Header = "Time zone", ItemsSource = ids.Select(ZoneLabel).ToArray(),
            SelectedIndex = Array.IndexOf(ids, selected), HorizontalAlignment = HorizontalAlignment.Stretch };
        var days = new Grid { ColumnSpacing = 4 };
        var presets = RustyUi.Toolbar();
        var schedule = Caption("");
        schedule.VerticalAlignment = VerticalAlignment.Center;
        var next = Hint("");
        var fields = new StackPanel { MinWidth = 362, Spacing = 10, Children =
        {
            Between(name, enabled), time, zone, Between(Label("Repeat"), schedule), presets, days, RustyUi.Inset(next)
        } };
        int mask = alarm?.Days ?? 0;
        int preview = 0;
        string ZoneId() => ids[zone.SelectedIndex];
        async Task PreviewAsync()
        {
            int revision = ++preview;
            schedule.Text = mask switch { 0 => "Once", 31 => "Weekdays", 96 => "Weekends", 127 => "Daily", _ => "Custom" };
            if (!enabled.IsOn)
            {
                next.Text = "This alarm is off.";
                return;
            }
            if (zone.SelectedIndex < 0 || time.Time < TimeSpan.Zero) return;
            try
            {
                string local = await client.ReadAsync<string>(new
                {
                    op = "preview_alarm", zone = ZoneId(), hour = time.Time.Hours, minute = time.Time.Minutes, days = mask
                });
                if (revision == preview) next.Text = $"Next: {local}";
            }
            catch (ClockException error)
            {
                if (revision == preview) next.Text = error.Message;
            }
        }
        var dayNames = new[] { "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun" };
        for (int i = 0; i < dayNames.Length; i++)
        {
            int bit = 1 << i;
            var day = new ToggleButton { Content = dayNames[i], IsChecked = (mask & bit) != 0, Padding = new(2),
                MinWidth = 0, HorizontalAlignment = HorizontalAlignment.Stretch };
            Grid.SetColumn(day, i);
            days.ColumnDefinitions.Add(new ColumnDefinition());
            day.Click += async (_, _) =>
            {
                mask = day.IsChecked == true ? mask | bit : mask & ~bit;
                await PreviewAsync();
            };
            days.Children.Add(day);
        }
        foreach (var (label, bits) in new[] { ("Once", 0), ("Weekdays", 31), ("Weekends", 96), ("Daily", 127) })
        {
            var pick = new Button { Content = label };
            pick.Click += async (_, _) =>
            {
                mask = bits;
                for (int i = 0; i < days.Children.Count; i++)
                    ((ToggleButton)days.Children[i]).IsChecked = (mask & (1 << i)) != 0;
                await PreviewAsync();
            };
            presets.Children.Add(pick);
        }
        enabled.Toggled += async (_, _) => await PreviewAsync();
        zone.SelectionChanged += async (_, _) => await PreviewAsync();
        time.TimeChanged += async (_, _) => await PreviewAsync();
        name.TextChanged += (_, _) => editor.IsPrimaryButtonEnabled = !string.IsNullOrWhiteSpace(name.Text);
        editor.Opened += async (_, _) =>
        {
            name.SelectAll();
            await PreviewAsync();
        };
        await EditDialogAsync(editor, fields, () => new
        {
            op = "alarm", id = alarm?.Id, label = name.Text, enabled = enabled.IsOn, zone = ZoneId(),
            hour = time.Time.Hours, minute = time.Time.Minutes, days = mask
        });
    }
}
