using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.UI;

namespace RustyClock;

public sealed partial class MainWindow
{
    private readonly RotateTransform hourHand = new(), minuteHand = new(), secondHand = new();
    private readonly List<CityTile> cityTiles = [];
    private Line? seconds;
    private int columns;

    private sealed record CityTile(string Id, FontIcon Icon, Border Badge, TextBlock Time, TextBlock Day, TextBlock Offset);

    private static SolidColorBrush Brush(byte red, byte green, byte blue, byte alpha = 255) =>
        new(Color.FromArgb(alpha, red, green, blue));

    private void BuildDial()
    {
        var ivory = Brush(255, 248, 232);
        var amber = Brush(255, 191, 115);
        var dim = Brush(178, 197, 224);
        void Circle(double diameter, Brush fill, Brush? stroke = null)
        {
            var disc = new Ellipse { Width = diameter, Height = diameter, Fill = fill, Stroke = stroke };
            Canvas.SetLeft(disc, 100 - diameter / 2);
            Canvas.SetTop(disc, 100 - diameter / 2);
            Dial.Children.Add(disc);
        }
        Line Needle(double length, double tail, double weight, Brush color, RotateTransform transform)
        {
            transform.CenterX = transform.CenterY = 100;
            var hand = new Line
            {
                X1 = 100, X2 = 100, Y1 = 100 - length, Y2 = 100 + tail,
                Stroke = color, StrokeThickness = weight, StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round, RenderTransform = transform
            };
            Dial.Children.Add(hand);
            return hand;
        }
        Circle(200, Brush(255, 231, 203, 40), Brush(255, 230, 202, 110));
        Circle(190, Brush(16, 31, 53, 245), Brush(255, 219, 173, 176));
        for (int i = 0; i < 60; i++)
        {
            bool major = i % 5 == 0;
            Needle(86, major ? -79 : -83, major ? 2.6 : 1, major ? ivory : dim, new() { Angle = i * 6 });
        }
        foreach (var (label, x, y) in new[] { ("12", 100, 34), ("3", 166, 100), ("6", 100, 166), ("9", 34, 100) })
        {
            var number = new TextBlock { Text = label, FontSize = 15, Foreground = dim, FontWeight = FontWeights.SemiBold,
                Width = 30, TextAlignment = TextAlignment.Center };
            Canvas.SetLeft(number, x - 15);
            Canvas.SetTop(number, y - 10);
            Dial.Children.Add(number);
        }
        Needle(45, 6, 6, ivory, hourHand);
        Needle(69, 8, 4, ivory, minuteHand);
        seconds = Needle(78, 15, 1.8, amber, secondHand);
        Circle(11, amber);
        Circle(4, Brush(16, 31, 53));
    }

    private void DrawWorld(ClockView current)
    {
        var main = current.Primary;
        MainCity.Text = main.Name;
        MainTime.Text = main.Time;
        MainDate.Text = main.Day;
        MainOffset.Text = main.Offset;
        HomeButton.Visibility = ShowIf(main.Id != "local");
        hourHand.Angle = main.Second % 43200 / 120d;
        minuteHand.Angle = main.Second % 3600 / 10d;
        secondHand.Angle = main.Second % 60 * 6;
        if (seconds != null) seconds.Visibility = ShowIf(current.Settings.Seconds);
        var reference = current.Zones.First(z => z.Id == main.Id);
        PreviewTime.Text = current.Shift == 0 ? "Showing live times" :
            $"{current.Shift:+0;-0} h  ·  {reference.Time}";
        var cities = current.Zones.Where(z => z.Id != main.Id).ToArray();
        int across = CityGrid.ActualWidth switch { < 490 => 1, < 710 => 2, < 1040 => 3, _ => 4 };
        across = Math.Min(across, Math.Max(cities.Length, 1));
        if (columns != across || !cityTiles.Select(t => t.Id).SequenceEqual(cities.Select(c => c.Id)))
        {
            columns = across;
            CityGrid.Children.Clear();
            CityGrid.ColumnDefinitions.Clear();
            CityGrid.RowDefinitions.Clear();
            cityTiles.Clear();
            for (int i = 0; i < columns; i++) CityGrid.ColumnDefinitions.Add(new ColumnDefinition());
            for (int i = 0; i < cities.Length; i++)
            {
                if (i % columns == 0) CityGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
                var tile = CreateCityTile(cities[i]);
                Grid.SetColumn(tile, i % columns);
                Grid.SetRow(tile, i / columns);
                CityGrid.Children.Add(tile);
            }
            if (cities.Length == 0)
                CityGrid.Children.Add(EmptyCard("No cities saved", "Choose Add city to compare another time zone."));
        }
        for (int i = 0; i < cityTiles.Count; i++)
        {
            var city = cities[i];
            var tile = cityTiles[i];
            bool daylight = city.Second is >= 21600 and < 64800;
            string glyph = daylight ? "\uE706" : "\uE708";
            if (tile.Icon.Glyph != glyph)
            {
                tile.Icon.Glyph = glyph;
                tile.Icon.Foreground = daylight ? Brush(254, 199, 112) : Brush(177, 199, 255);
                tile.Badge.Background = daylight ? Brush(84, 60, 38) : Brush(40, 53, 87);
            }
            tile.Time.Text = city.Time;
            tile.Day.Text = city.Id == "local" ? city.Day : $"{city.Difference} vs local";
            tile.Offset.Text = city.Offset;
        }
    }

    private Border CreateCityTile(City city)
    {
        var icon = new FontIcon { FontSize = 16 };
        var badge = new Border { Child = icon, Width = 32, Height = 32, CornerRadius = new(16) };
        var title = new TextBlock { Text = city.Name, FontWeight = FontWeights.SemiBold, FontSize = 16,
            TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
        ToolTipService.SetToolTip(title, city.Id.Replace('_', ' '));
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
        var header = Row(badge, title, more);
        var time = new TextBlock { FontSize = 34, FontWeight = FontWeights.SemiBold };
        var day = Caption("");
        var offset = Caption("");
        cityTiles.Add(new(city.Id, icon, badge, time, day, offset));
        var content = new StackPanel { Spacing = 4, Children =
        {
            header,
            new Viewbox { Child = time, Height = 48, StretchDirection = StretchDirection.DownOnly,
                HorizontalAlignment = HorizontalAlignment.Left, Margin = new(0, 4, 0, 0) },
            day, offset
        } };
        return Card(content);
    }

    private void CityGridResized(object sender, SizeChangedEventArgs args)
    {
        if (view != null && page == 0 && args.PreviousSize.Width != args.NewSize.Width) DrawWorld(view);
    }

    private async void ChangeComparison(object sender, RangeBaseValueChangedEventArgs args)
    {
        if (view != null && (int)Math.Round(args.NewValue) != view.Shift) await RefreshAsync();
    }

    private void ResetComparison(object sender, RoutedEventArgs e) => Compare.Value = 0;
    private async void UseLocalTime(object sender, RoutedEventArgs e) => await EditAsync(new { op = "primary", zone = "local" });
}
