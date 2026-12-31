using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.Graphics;
using Windows.System;

namespace RustyClock;

public sealed partial class MainWindow : Window
{
    private readonly DispatcherTimer tick = new() { Interval = TimeSpan.FromMilliseconds(500) };
    private readonly DispatcherTimer smooth = new() { Interval = TimeSpan.FromMilliseconds(33) };
    private readonly WorksetsDialog worksets = new();
    private readonly WindowAppearance windowAppearance;
    private readonly HashSet<uint> announced = [];
    private readonly NavigationViewItem[] pages;
    private readonly FrameworkElement[] panels;
    private ClockClient? client;
    private ClockView? view;
    private ContentDialog? dialog;
    private int page;
    private bool polling, rendering, disconnected, closing, allowClose, narrow;
    private long receivedAt;

    public MainWindow()
    {
        InitializeComponent();
        windowAppearance = new(Root, Nav, request =>
            (client ?? throw new ClockException("Connect to Clock first.")).ReadAsync<WindowPreferences>(request),
            message => Report(message));
        pages = [.. Nav.MenuItems.OfType<NavigationViewItem>(), (NavigationViewItem)Nav.FooterMenuItems[1]];
        panels = [World, Alarms, Timers, Watch, Preferences];
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(DragRegion);
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Clock.ico"));
        AppWindow.Closing += OnClosing;
        tick.Tick += async (_, _) => await RefreshAsync();
        smooth.Tick += (_, _) => DrawElapsed();
        BuildDial();
        BuildControls();
        AddShortcuts();
        GoTo(0);
    }

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        Root.Loaded -= OnLoaded;
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        var scale = Root.XamlRoot.RasterizationScale;
        var width = Math.Min((int)(1120 * scale), area.Width - 32);
        var height = Math.Min((int)(758 * scale), area.Height - 32);
        AppWindow.MoveAndResize(new RectInt32(area.X + (area.Width - width) / 2,
            area.Y + (area.Height - height) / 2, width, height));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = Math.Min(width, (int)(720 * scale));
            presenter.PreferredMinimumHeight = Math.Min(height, (int)(490 * scale));
        }
        await ConnectAsync();
    }

    private async Task ConnectAsync()
    {
        SetConnected(false);
        disconnected = false;
        try
        {
            if (client != null)
            {
                var old = client;
                client = null;
                await old.DisposeAsync();
            }
            if (closing) return;
            client = new ClockClient(WinRT.Interop.WindowNative.GetWindowHandle(this));
            await client.ReadAsync<bool>(null);
            Notice.IsOpen = false;
            SetConnected(true);
            await windowAppearance.RestoreAsync();
            await RefreshAsync();
            if (!disconnected) tick.Start();
        }
        catch (ClockException error)
        {
            Report(error.Message, true);
        }
    }

    private async Task RefreshAsync(bool requested = false)
    {
        if (client == null || disconnected || closing || (polling && !requested)) return;
        polling = true;
        try
        {
            var current = await client.ReadAsync<ClockView>(new { op = "view", shift = IsMini ? 0 : (int)Math.Round(Compare.Value) });
            if (closing) return;
            var previous = view;
            view = current;
            receivedAt = System.Diagnostics.Stopwatch.GetTimestamp();
            Render(previous);
            if (current.SaveError is string saveError)
                Report($"Changes could not be saved. {saveError}", retry: true);
            if (current.AlertError is string alertError) Report(alertError);
            announced.RemoveWhere(id => !current.Alerts.Any(a => a.Id == id && a.Status == "Due"));
            if (dialog == null && current.Alerts.FirstOrDefault(a => a.Status == "Due" && !announced.Contains(a.Id)) is Alert due)
            {
                announced.Add(due.Id);
                if (IsMini) SwitchMini();
                await RingAsync(due);
            }
        }
        catch (ClockException error)
        {
            Report(error.Message, error.Disconnected);
        }
        finally
        {
            polling = false;
        }
    }

    private async Task EditAsync(object request)
    {
        if (client == null || disconnected || closing) return;
        try
        {
            await client.ReadAsync<bool>(request);
            await RefreshAsync(true);
        }
        catch (ClockException error)
        {
            Report(error.Message, error.Disconnected);
        }
    }

    private void SetConnected(bool connected)
    {
        foreach (var item in pages) item.IsEnabled = connected;
        ThemeItem.IsEnabled = connected;
        ((NavigationViewItem)Nav.FooterMenuItems[0]).IsEnabled = connected;
        MiniButton.IsEnabled = NewButton.IsEnabled = AlertsButton.IsEnabled = Scroller.IsEnabled = connected;
    }

    private void Report(string text, bool lost = false, bool retry = false)
    {
        if (closing) return;
        if (IsMini) SwitchMini();
        if (lost)
        {
            disconnected = true;
            SetConnected(false);
            tick.Stop();
            smooth.Stop();
        }
        Notice.Title = lost ? "Clock could not connect" : "Clock";
        Notice.Message = text;
        Notice.IsClosable = !lost;
        RetryButton.Visibility = ShowIf(lost || retry);
        Notice.IsOpen = true;
    }

    private async void Retry(object sender, RoutedEventArgs e)
    {
        RetryButton.IsEnabled = false;
        Notice.IsOpen = false;
        if (disconnected) await ConnectAsync();
        else await EditAsync(new { op = "retry" });
        RetryButton.IsEnabled = true;
    }

    private void Render(ClockView? previous)
    {
        if (view == null) return;
        rendering = true;
        try
        {
            AlertsButton.Visibility = ShowIf(view.Alerts.Length > 0);
            AlertsButton.Content = view.Alerts.Length == 1 ? "1 alert" : $"{view.Alerts.Length} alerts";
            if (IsMini) DrawMini();
            else switch (page)
            {
                case 0: DrawWorld(view); break;
                case 1:
                    if (previous == null || !previous.Alarms.SequenceEqual(view.Alarms)) DrawAlarms(view);
                    break;
                case 2: DrawTimers(view, previous); break;
                case 3: DrawWatch(view, previous); break;
                case 4: DrawSettings(view.Settings); break;
            }
            if (view.Running && (IsMini ? MiniKey == "watch" : page == 3))
                smooth.Start();
            else smooth.Stop();
        }
        finally
        {
            rendering = false;
        }
    }

    private void GoTo(int index)
    {
        page = index;
        Nav.SelectedItem = pages[index];
        PageTitle.Text = pages[index].Content.ToString();
        for (int i = 0; i < panels.Length; i++) panels[i].Visibility = ShowIf(i == index);
        NewButton.Visibility = ShowIf(index <= 2);
        NewLabel.Text = index switch { 0 => "Add city", 1 => "Add alarm", _ => "Add timer" };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(NewButton, NewLabel.Text);
        Scroller.ChangeView(null, 0, null, true);
        Render(null);
    }

    private async void Navigate(NavigationView sender, NavigationViewItemInvokedEventArgs args)
    {
        if (args.InvokedItemContainer is not NavigationViewItem item || dialog != null) return;
        int index = Array.IndexOf(pages, item);
        if (index >= 0) GoTo(index);
        else if (item == ThemeItem) windowAppearance.ShowMenu(item);
        else if (item.Tag as string == "desk") await ShowWorksetsAsync();
    }

    private async Task ShowWorksetsAsync()
    {
        if (client == null || disconnected || IsMini || dialog != null) return;
        try
        {
            await worksets.PrepareAsync(client, pages, page);
            await ShowDialogAsync(worksets);
            if (worksets.Destination is int destination) GoTo(destination);
        }
        catch (ClockException error)
        {
            Report(error.Message, error.Disconnected);
        }
    }

    private async Task<ContentDialogResult> ShowDialogAsync(ContentDialog content)
    {
        if (dialog != null) return ContentDialogResult.None;
        dialog = content;
        content.XamlRoot = Root.XamlRoot;
        content.RequestedTheme = Root.RequestedTheme;
        try { return await content.ShowAsync(); }
        finally { dialog = null; }
    }

    private async Task<bool> ConfirmAsync(string title, string detail, string button) =>
        await ShowDialogAsync(new ContentDialog
        {
            Title = title, Content = detail, PrimaryButtonText = button, CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Close
        }) == ContentDialogResult.Primary;

    private async void OnClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (allowClose) return;
        args.Cancel = true;
        if (closing || dialog != null) return;
        closing = true;
        if (view is { } current && !disconnected &&
            (current.Scheduled || current.Running || current.Alerts.Any(a => a.Status == "Due") || current.SaveError != null))
        {
            if (IsMini) SwitchMini();
            var choice = await ShowDialogAsync(new ContentDialog
            {
                Title = "Close Clock?",
                Content = current.SaveError != null ? "Unsaved changes will be lost." :
                    "Alerts stop while Clock is closed. Running timers and the stopwatch continue counting.",
                PrimaryButtonText = "Minimize", SecondaryButtonText = "Close", CloseButtonText = "Cancel"
            });
            if (choice != ContentDialogResult.Secondary)
            {
                closing = false;
                if (choice == ContentDialogResult.Primary && sender.Presenter is OverlappedPresenter presenter)
                    presenter.Minimize();
                return;
            }
        }
        tick.Stop();
        smooth.Stop();
        await Task.Yield();
        if (client != null) await client.DisposeAsync();
        allowClose = true;
        Close();
    }

    private void OnSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (IsMini || Nav == null) return;
        bool compact = e.NewSize.Width < 935;
        if (compact != narrow)
        {
            narrow = compact;
            windowAppearance.Fit(compact);
            PageBody.Margin = compact ? new(18, 16, 18, 0) : new(28, 20, 28, 0);
        }
        Hero.Height = e.NewSize.Height < 665 ? 192 : 238;
        DialBox.Width = Hero.Height - 42;
    }

    private async void TogglePane(object sender, RoutedEventArgs e) => await windowAppearance.TogglePaneAsync();

    private void AddShortcuts()
    {
        void Add(VirtualKey key, VirtualKeyModifiers modifiers, Action action)
        {
            var shortcut = new KeyboardAccelerator { Key = key, Modifiers = modifiers };
            shortcut.Invoked += (_, args) =>
            {
                if (dialog != null || closing || disconnected || view == null) return;
                if (IsMini && key is not (VirtualKey.M or VirtualKey.Escape)) return;
                if (!IsMini && key == VirtualKey.Escape) return;
                if (modifiers == VirtualKeyModifiers.None && key != VirtualKey.Escape && page != 3) return;
                args.Handled = true;
                action();
            };
            Root.KeyboardAccelerators.Add(shortcut);
        }
        const VirtualKeyModifiers ctrl = VirtualKeyModifiers.Control;
        for (int i = 0; i < pages.Length; i++)
        {
            int index = i;
            Add(VirtualKey.Number1 + i, ctrl, () => GoTo(index));
        }
        Add(VirtualKey.B, ctrl, async () => await windowAppearance.TogglePaneAsync());
        Add(VirtualKey.J, ctrl | VirtualKeyModifiers.Menu, async () => await ShowWorksetsAsync());
        Add(VirtualKey.N, ctrl, async () => await EditorAsync());
        Add(VirtualKey.M, ctrl, SwitchMini);
        Add(VirtualKey.Escape, VirtualKeyModifiers.None, SwitchMini);
        Add(VirtualKey.Space, VirtualKeyModifiers.None, async () => await EditAsync(new { op = "toggle_watch" }));
        Add(VirtualKey.L, VirtualKeyModifiers.None, async () => await EditAsync(new { op = "lap" }));
        Add(VirtualKey.R, VirtualKeyModifiers.None, async () => await ResetWatchAsync());
    }

    internal static Visibility ShowIf(bool show) => show ? Visibility.Visible : Visibility.Collapsed;
}
