using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Graphics;

namespace RustyClock;

public sealed partial class MainWindow
{
    private RectInt32 fullBounds;
    private bool maximized;
    private bool IsMini => Mini?.Visibility == Visibility.Visible;
    private string? MiniKey => (MiniFace.SelectedItem as ComboBoxItem)?.Tag as string;

    private void ToggleMini(object sender, RoutedEventArgs e) => SwitchMini();

    private void SwitchMini()
    {
        if (view == null || AppWindow.Presenter is not OverlappedPresenter window) return;
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        double scale = Root.XamlRoot.RasterizationScale;
        bool enter = !IsMini;
        Nav.Visibility = ShowIf(!enter);
        Mini.Visibility = ShowIf(enter);
        FitHeader();
        window.IsAlwaysOnTop = enter && view.Settings.AlwaysOnTop;
        if (enter)
        {
            maximized = window.State == OverlappedPresenterState.Maximized;
            if (maximized) window.Restore();
            fullBounds = new(AppWindow.Position.X, AppWindow.Position.Y, AppWindow.Size.Width, AppWindow.Size.Height);
            window.IsMaximizable = false;
            window.PreferredMinimumWidth = (int)(340 * scale);
            window.PreferredMinimumHeight = (int)(232 * scale);
            int width = (int)(390 * scale), height = (int)(256 * scale);
            AppWindow.MoveAndResize(new RectInt32(Math.Max(area.X, fullBounds.X + fullBounds.Width - width),
                Math.Max(area.Y, fullBounds.Y), width, height));
            MiniFace.Items.Clear();
            foreach (var city in view.Zones)
                MiniFace.Items.Add(new ComboBoxItem { Content = city.Name, Tag = city.Id });
            foreach (var timer in view.Timers)
                MiniFace.Items.Add(new ComboBoxItem { Content = $"Timer: {timer.Label}", Tag = $"timer:{timer.Id}" });
            MiniFace.Items.Add(new ComboBoxItem { Content = "Stopwatch", Tag = "watch" });
            string selected = page switch
            {
                3 => "watch",
                2 when view.Timers.Length > 0 => $"timer:{view.Timers[0].Id}",
                _ => view.Primary.Id
            };
            MiniFace.SelectedItem = MiniFace.Items.OfType<ComboBoxItem>().First(item => item.Tag as string == selected);
        }
        else
        {
            window.IsMaximizable = true;
            window.PreferredMinimumWidth = Math.Min(area.Width - 32, (int)(720 * scale));
            window.PreferredMinimumHeight = Math.Min(area.Height - 32, (int)(490 * scale));
            AppWindow.MoveAndResize(fullBounds);
            if (maximized) window.Maximize();
        }
        Render(null);
    }

    private void MiniChanged(object sender, SelectionChangedEventArgs e)
    {
        if (IsMini && MiniKey != null) Render(null);
    }

    private void DrawMini()
    {
        if (view == null || MiniKey == null) return;
        bool watch = MiniKey == "watch";
        var timer = view.Timers.FirstOrDefault(t => $"timer:{t.Id}" == MiniKey);
        MiniLap.Visibility = ShowIf(watch);
        MiniLap.IsEnabled = view.Running && view.Laps.Length < LapLimit;
        MiniAction.Visibility = ShowIf(watch || timer != null);
        MiniRemaining.Visibility = ShowIf(timer != null);
        if (watch)
        {
            DrawElapsed();
            MiniDetail.Text = view.Laps.Length < LapLimit ? $"Lap {view.Laps.Length + 1}" : "1,000 laps";
            MiniAction.Content = WatchButton(view);
        }
        else if (timer != null)
        {
            MiniTime.Text = timer.Time;
            MiniDetail.Text = timer.Detail;
            MiniAction.Content = timer.Button;
            MiniRemaining.Value = timer.Remaining / (timer.Seconds * 1000d);
        }
        else if ((view.Primary.Id == MiniKey ? view.Primary : view.Zones.FirstOrDefault(z => z.Id == MiniKey)) is City zone)
        {
            MiniTime.Text = zone.Time;
            MiniDetail.Text = $"{zone.Day}  ·  {zone.Offset}";
        }
    }

    private async void MiniCommand(object sender, RoutedEventArgs e)
    {
        if (MiniKey == "watch") await EditAsync(new { op = "toggle_watch" });
        else if (view?.Timers.FirstOrDefault(t => $"timer:{t.Id}" == MiniKey) is Countdown timer)
            await EditAsync(new { op = "toggle_timer", timer.Id });
    }
}
