using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;

namespace RustyClock;

public sealed partial class MainWindow
{
    private readonly List<CityTile> cityTiles = [];
    private sealed record CityTile(string Id, FontIcon Icon, TextBlock Time, TextBlock Day, TextBlock Difference, TextBlock Offset);

    private void BuildDial()
    {
        for (int i = 0; i < 60; i++)
        {
            bool major = i % 5 == 0;
            Dial.Children.Add(new Line
            {
                X1 = 100, X2 = 100, Y1 = 14, Y2 = major ? 21 : 17,
                Style = StyleFor(major ? "DialHour" : "DialTick"),
                StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round,
                RenderTransform = new RotateTransform { Angle = i * 6, CenterX = 100, CenterY = 100 }
            });
        }
        foreach (var (label, x, y) in new[] { ("12", 100, 34), ("3", 166, 100), ("6", 100, 166), ("9", 34, 100) })
        {
            var number = new TextBlock { Text = label, FontSize = 15, Style = StyleFor("Caption"), FontWeight = FontWeights.SemiBold,
                IsTextScaleFactorEnabled = false, Width = 30, TextAlignment = TextAlignment.Center };
            Canvas.SetLeft(number, x - 15);
            Canvas.SetTop(number, y - 10);
            Dial.Children.Add(number);
        }
    }

    private void DrawWorld(ClockView current)
    {
        var main = current.Primary;
        MainCity.Text = main.Name;
        MainTime.Text = main.Time;
        MainDate.Text = main.Day;
        MainOffset.Text = main.Offset;
        HomeButton.Visibility = ShowIf(main.Id != "local");
        HourHand.Angle = main.Second % 43200 / 120d;
        MinuteHand.Angle = main.Second % 3600 / 10d;
        SecondHand.Angle = main.Second % 60 * 6;
        SecondNeedle.Visibility = ShowIf(current.Settings.Seconds);
        var reference = current.Zones.First(z => z.Id == main.Id);
        bool live = current.Shift == 0;
        CompareShift.Text = live ? "Live times" : $"{current.Shift:+0;-0} h  ·  {reference.Name}  {reference.Time}";
        PreviewTime.Text = live ? "Shift the other clocks without changing the main clock." : $"{reference.Day}  ·  Main clock stays live";
        CitiesTitle.Text = live ? "Other clocks" : $"Other clocks  ·  {current.Shift:+0;-0} h";
        NowButton.IsEnabled = !live;
        var cities = current.Zones.Where(z => z.Id != main.Id).ToArray();
        if (CityGrid.Child == null || !cityTiles.Select(t => t.Id).SequenceEqual(cities.Select(c => c.Id)))
        {
            cityTiles.Clear();
            CityGrid.Child = cities.Length == 0
                ? RustyUi.Empty("\uE774", "No cities saved", "Choose Add city to compare another time zone.")
                : RustyUi.Tiles(cities.Select(CreateCityTile), 230);
        }
        for (int i = 0; i < cityTiles.Count; i++)
        {
            var city = cities[i];
            var tile = cityTiles[i];
            bool daylight = city.Second is >= 21600 and < 64800;
            if (tile.Icon.Glyph != (daylight ? "\uE706" : "\uE708"))
                tile.Icon.Style = StyleFor(daylight ? "DayIcon" : "NightIcon");
            tile.Time.Text = city.Time;
            tile.Day.Text = city.Day;
            tile.Difference.Text = city.Id == "local" ? "Local reference" : $"{city.Difference} vs local";
            tile.Offset.Text = city.Offset;
        }
    }

    private Border CreateCityTile(City city)
    {
        var icon = new FontIcon { FontSize = 17 };
        var title = Label(city.Name);
        ToolTipService.SetToolTip(title, ZoneLabel(city.Id));
        var menu = new MenuFlyout();
        var pin = new MenuFlyoutItem { Text = "Show on main clock", Icon = new FontIcon { Glyph = "\uE718" } };
        pin.Click += async (_, _) => await EditAsync(new { op = "primary", zone = city.Id });
        menu.Items.Add(pin);
        if (city.Id != "local")
        {
            var remove = new MenuFlyoutItem { Text = "Remove city", Icon = new SymbolIcon(Symbol.Delete) };
            remove.Click += async (_, _) =>
            {
                if (await ConfirmAsync($"Remove {city.Name}?", "Alarms in this time zone will be kept.", "Remove"))
                    await EditAsync(new { op = "remove_city", zone = city.Id });
            };
            menu.Items.Add(remove);
        }
        var more = IconButton("\uE712", $"{city.Name} options");
        more.Flyout = menu;
        var time = new TextBlock { Style = StyleFor("TimeReading") };
        var day = new TextBlock { TextWrapping = TextWrapping.Wrap };
        var difference = Hint("");
        var offset = Hint("");
        cityTiles.Add(new(city.Id, icon, time, day, difference, offset));
        var content = new StackPanel { Spacing = 4, Children =
        {
            Row(icon, title, more), TimeBox(time), day, difference, offset
        } };
        return Card(content);
    }

    private async void ChangeComparison(object sender, RangeBaseValueChangedEventArgs args)
    {
        if (view != null && (int)Math.Round(args.NewValue) != view.Shift) await RefreshAsync();
    }

    private void ResetComparison(object sender, RoutedEventArgs e) => Compare.Value = 0;
    private async void UseLocalTime(object sender, RoutedEventArgs e) => await EditAsync(new { op = "primary", zone = "local" });
}
