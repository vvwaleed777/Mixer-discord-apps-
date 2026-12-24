using System;
using System.Globalization;
using System.Linq;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Hardcodet.Wpf.TaskbarNotification;
using WindowsAudioBalancer.Models;
using WindowsAudioBalancer.Services;

namespace WindowsAudioBalancer;

public partial class App : Application
{
    private const string SingleInstanceMutexName = @"Local\WindowsAudioBalancer_SingleInstance";

    public static AudioService Audio { get; private set; } = null!;
    public static HotkeyService Hotkeys { get; private set; } = null!;
    public static SettingsService SettingsStore { get; private set; } = null!;
    public static AppSettings CurrentSettings { get; set; } = null!;
    public static OverlayActiveType LastOverlayActive { get; set; } = OverlayActiveType.Apps;

    private Mutex? _singleInstanceMutex;
    private bool _ownsMutex;
    private TaskbarIcon? _trayIcon;
    private MenuItem? _openMenuItem;
    private MenuItem? _exitMenuItem;
    private MainWindow? _mainWindow;
    private OverlayWindow? _overlayWindow;
    private DispatcherTimer? _saveDebounceTimer;

    public static OverlayWindow? Overlay { get; private set; }

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);

        DispatcherUnhandledException += OnDispatcherUnhandledException;

        _singleInstanceMutex = new Mutex(initiallyOwned: true, SingleInstanceMutexName, out _ownsMutex);
        if (!_ownsMutex)
        {
            MessageBox.Show(
                "البرنامج يعمل بالفعل في الخلفية بجانب الساعة.\nWindows Audio Balancer is already running in the system tray.",
                "Windows Audio Balancer",
                MessageBoxButton.OK,
                MessageBoxImage.Information);
            Shutdown();
            return;
        }

        try
        {
            SettingsStore = new SettingsService();
            CurrentSettings = SettingsStore.Load();

            ApplyTheme(CurrentSettings.IsDarkTheme);

            Audio = new AudioService { DiscordProcessName = CurrentSettings.DiscordProcessName };
            Audio.ApplyBalancePreset(CurrentSettings.LastBalance);

            _saveDebounceTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(350) };
            _saveDebounceTimer.Tick += (_, _) => FlushPendingSave();

            Hotkeys = new HotkeyService
            {
                IncreaseGlobalHotkey = CurrentSettings.IncreaseGlobalHotkey.Clone(),
                IncreaseDiscordHotkey = CurrentSettings.IncreaseDiscordHotkey.Clone()
            };

            // Dispatch immediately so the WH_KEYBOARD_LL callback never blocks on COM or disk I/O.
            Hotkeys.IncreaseGlobalRequested += () =>
                Dispatcher.BeginInvoke(() => HandleHotkeyShift(towardDiscord: false));
            Hotkeys.IncreaseDiscordRequested += () =>
                Dispatcher.BeginInvoke(() => HandleHotkeyShift(towardDiscord: true));

            try
            {
                Hotkeys.Start();
            }
            catch (Exception ex)
            {
                var message = CurrentSettings.UseEnglish
                    ? $"Global hotkeys could not be registered; you can still use the slider:\n{ex.Message}"
                    : $"تعذّر تسجيل الاختصارات العالمية، لكن يمكنك استخدام البرنامج من الواجهة:\n{ex.Message}";
                MessageBox.Show(message, "Windows Audio Balancer", MessageBoxButton.OK, MessageBoxImage.Warning);
            }

            SetupTrayIcon();

            _mainWindow = new MainWindow();

            // A regular double-click always opens the control panel. Only Windows startup
            // registration passes --minimized to start silently in the system tray.
            var startMinimized = CurrentSettings.StartMinimizedToTray
                && e.Args.Any(arg => string.Equals(arg, "--minimized", StringComparison.OrdinalIgnoreCase));
            if (!startMinimized)
            {
                _mainWindow.Show();
            }
        }
        catch (Exception ex)
        {
            MessageBox.Show(
                $"تعذّر تشغيل البرنامج:\n{ex.Message}",
                "Windows Audio Balancer",
                MessageBoxButton.OK,
                MessageBoxImage.Error);
            Shutdown();
        }
    }

    private void OnDispatcherUnhandledException(object sender, DispatcherUnhandledExceptionEventArgs e)
    {
        e.Handled = true;
    }

    private void HandleHotkeyShift(bool towardDiscord)
    {
        LastOverlayActive = towardDiscord ? OverlayActiveType.Discord : OverlayActiveType.Apps;

        if (towardDiscord)
        {
            Audio.ShiftBalanceTowardDiscord(CurrentSettings.StepSizePercent);
        }
        else
        {
            Audio.ShiftBalanceTowardGlobal(CurrentSettings.StepSizePercent);
        }

        CurrentSettings.LastBalance = Audio.CurrentBalance;
        ScheduleSettingsSave();
        _mainWindow?.SyncFromHotkey();
        ShowVolumeOverlay();
    }

    private void SetupTrayIcon()
    {
        _trayIcon = new TaskbarIcon
        {
            ToolTipText = "Windows Audio Balancer",
            Visibility = Visibility.Visible
        };

        try
        {
            var iconUri = new Uri("pack://application:,,,/Assets/app.ico", UriKind.Absolute);
            _trayIcon.IconSource = new BitmapImage(iconUri);
        }
        catch
        {
        }

        var contextMenu = new ContextMenu();

        _openMenuItem = new MenuItem();
        _openMenuItem.Click += (_, _) => ShowMainWindow();
        contextMenu.Items.Add(_openMenuItem);

        contextMenu.Items.Add(new Separator());

        _exitMenuItem = new MenuItem();
        _exitMenuItem.Click += (_, _) => Shutdown();
        contextMenu.Items.Add(_exitMenuItem);

        _trayIcon.ContextMenu = contextMenu;
        _trayIcon.TrayMouseDoubleClick += (_, _) => ShowMainWindow();
        _trayIcon.TrayLeftMouseUp += (_, _) => ShowMainWindow();

        UpdateTrayLanguage(CurrentSettings.UseEnglish);
    }

    public void UpdateTrayLanguage(bool english)
    {
        if (_openMenuItem != null) _openMenuItem.Header = english ? "Open" : "فتح";
        if (_exitMenuItem != null) _exitMenuItem.Header = english ? "Exit" : "خروج";
    }

    public void ShowMainWindow()
    {
        _mainWindow ??= new MainWindow();
        _mainWindow.Show();
        _mainWindow.WindowState = WindowState.Normal;
        _mainWindow.Activate();
    }

    public void RecreateMainWindow(MainWindow previous)
    {
        var left = previous.Left;
        var top = previous.Top;
        var width = previous.Width;
        var height = previous.Height;

        previous.ForceClose();
        previous.Close();

        _mainWindow = new MainWindow
        {
            Left = left,
            Top = top,
            Width = width,
            Height = height
        };
        _mainWindow.Show();
        _mainWindow.Activate();
    }

    public void ShowVolumeOverlay()
    {
        Dispatcher.BeginInvoke(() =>
        {
            if (Audio == null || CurrentSettings == null) return;

            _overlayWindow ??= new OverlayWindow();
            Overlay = _overlayWindow;
            var snapshot = Audio.GetSnapshot();
            _overlayWindow.ShowVolumes(
                snapshot.GlobalVolumePercent,
                snapshot.DiscordVolumePercent,
                snapshot.IsDiscordRunning,
                CurrentSettings,
                LastOverlayActive);
        });
    }

    public void ScheduleSettingsSave()
    {
        if (_saveDebounceTimer == null)
        {
            SaveSettingsNow();
            return;
        }

        _saveDebounceTimer.Stop();
        _saveDebounceTimer.Start();
    }

    public void FlushPendingSave()
    {
        if (_saveDebounceTimer?.IsEnabled == true)
        {
            _saveDebounceTimer.Stop();
            SaveSettingsNow();
        }
    }

    public static void SaveSettingsNow()
    {
        if (SettingsStore == null || CurrentSettings == null) return;
        if (Audio != null) CurrentSettings.LastBalance = Audio.CurrentBalance;
        SettingsStore.Save(CurrentSettings);
    }

    public static void ApplyTheme(bool isDark)
    {
        var dict = Current.Resources.MergedDictionaries;
        dict.Clear();
        dict.Add(new ResourceDictionary
        {
            Source = new Uri(isDark ? "Themes/DarkTheme.xaml" : "Themes/LightTheme.xaml", UriKind.Relative)
        });
    }

    protected override void OnExit(ExitEventArgs e)
    {
        try
        {
            FlushPendingSave();
        }
        catch
        {
        }

        Hotkeys?.Dispose();
        Audio?.Dispose();
        _overlayWindow?.Close();
        _trayIcon?.Dispose();

        if (_ownsMutex && _singleInstanceMutex != null)
        {
            try { _singleInstanceMutex.ReleaseMutex(); } catch { }
        }
        _singleInstanceMutex?.Dispose();

        base.OnExit(e);
    }
}

public class SliderWidthConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, CultureInfo culture)
    {
        if (value is double sliderValue)
        {
            return Math.Max(0, (sliderValue + 100) / 200.0);
        }
        return 0.5;
    }

    public object ConvertBack(object value, Type targetType, object parameter, CultureInfo culture)
        => Binding.DoNothing;
}

public class SliderThumbConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, CultureInfo culture)
    {
        if (value is double sliderValue)
        {
            var percent = Math.Max(0, (sliderValue + 100) / 200.0);
            return percent * 1.0 - 12;
        }
        return -12;
    }

    public object ConvertBack(object value, Type targetType, object parameter, CultureInfo culture)
        => Binding.DoNothing;
}

public class CompactThumbConverter : IValueConverter
{
    public object Convert(object value, Type targetType, object parameter, CultureInfo culture)
    {
        if (value is double sliderValue)
        {
            var percent = Math.Max(0, (sliderValue + 100) / 200.0);
            return percent * 1.0 - 9;
        }
        return -9;
    }

    public object ConvertBack(object value, Type targetType, object parameter, CultureInfo culture)
        => Binding.DoNothing;
}
