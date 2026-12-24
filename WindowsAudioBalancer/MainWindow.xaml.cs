using System;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using WindowsAudioBalancer.Helpers;
using WindowsAudioBalancer.Models;
using WindowsAudioBalancer.Services;

namespace WindowsAudioBalancer;

public partial class MainWindow : Window
{
    private enum CapturingTarget { None, Global, Discord }
    private CapturingTarget _capturing = CapturingTarget.None;

    private readonly DispatcherTimer _refreshTimer;
    private readonly UpdateService _updateService = new();
    private bool _isCheckingUpdate;
    private bool _isLoadingUi = true;
    private bool _isUpdatingBalance;
    private bool _forceClose;

    private bool IsEnglish => App.CurrentSettings.UseEnglish;

    public MainWindow()
    {
        InitializeComponent();
        LoadFromSettings();

        _refreshTimer = new DispatcherTimer
        {
            Interval = TimeSpan.FromMilliseconds(700)
        };
        _refreshTimer.Tick += (_, _) => RefreshVolumeDisplay();
        _refreshTimer.Start();

        Closing += MainWindow_Closing;
        LocationChanged += (_, _) => SaveWindowPlacement();
        SizeChanged += (_, _) => SaveWindowPlacement();
        StateChanged += (_, _) => SaveWindowPlacement();
        Loaded += (_, _) => RefreshVolumeDisplay();
    }

    private void MainWindow_MouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton == MouseButton.Left && e.ButtonState == MouseButtonState.Pressed)
        {
            try
            {
                DragMove();
            }
            catch (InvalidOperationException)
            {
            }
        }
    }

    private void MinimizeButton_Click(object sender, RoutedEventArgs e)
    {
        WindowState = WindowState.Minimized;
    }

    private void CloseButton_Click(object sender, RoutedEventArgs e)
    {
        if (App.CurrentSettings.StartMinimizedToTray)
        {
            Hide();
        }
        else
        {
            Application.Current.Shutdown();
        }
    }

    private void LoadFromSettings()
    {
        _isLoadingUi = true;
        var s = App.CurrentSettings;

        GlobalHotkeyButton.Content = s.IncreaseGlobalHotkey.ToString();
        DiscordHotkeyButton.Content = s.IncreaseDiscordHotkey.ToString();
        DiscordProcessNameBox.Text = s.DiscordProcessName;
        StartMinimizedCheck.IsChecked = s.StartMinimizedToTray;
        RunAtStartupCheck.IsChecked = s.RunAtWindowsStartup;
        ShowOverlayCheck.IsChecked = s.ShowVolumeOverlay;
        HideOverlayFromCaptureCheck.IsChecked = s.HideOverlayFromCapture;
        IslandAppsColorBox.Text = s.IslandAppsColor;
        IslandDiscordColorBox.Text = s.IslandDiscordColor;
        UpdatePreviewColors(s);

        if (s.WindowWidth >= MinWidth) Width = s.WindowWidth;
        if (s.WindowHeight >= MinHeight) Height = s.WindowHeight;
        if (s.WindowLeft >= 0 && s.WindowTop >= 0)
        {
            Left = s.WindowLeft;
            Top = s.WindowTop;
        }

        StepSizeCombo.SelectedItem = null;
        foreach (ComboBoxItem item in StepSizeCombo.Items)
        {
            if (item.Content?.ToString() == $"{(int)s.StepSizePercent}%")
            {
                StepSizeCombo.SelectedItem = item;
                break;
            }
        }
        if (StepSizeCombo.SelectedItem == null)
        {
            StepSizeCombo.SelectedIndex = 2;
        }

        PopulateScreenCombo(s.OverlayScreenIndex);

        BalanceSlider.TickFrequency = s.StepSizePercent;
        SetBalanceUi(App.Audio.CurrentBalance);
        ThemeButtonIcon.Text = s.IsDarkTheme ? "☀" : "☾";
        VersionText.Text = $"v{UpdateService.GetCurrentVersionText()}";
        ApplyLanguage(s.UseEnglish);

        _isLoadingUi = false;
    }

    private void PopulateScreenCombo(int selectedIndex)
    {
        OverlayScreenCombo.Items.Clear();

        var monitors = DisplayHelper.GetMonitors();
        var primarySuffix = IsEnglish ? " (Primary)" : " (أساسية)";

        foreach (var monitor in monitors)
        {
            var label = monitor.DeviceName + (monitor.IsPrimary ? primarySuffix : string.Empty);
            OverlayScreenCombo.Items.Add(new ComboBoxItem
            {
                Content = label,
                Tag = monitor.Index
            });
        }

        var match = OverlayScreenCombo.Items.OfType<ComboBoxItem>()
            .FirstOrDefault(i => i.Tag is int idx && idx == selectedIndex);
        OverlayScreenCombo.SelectedItem = match ?? (OverlayScreenCombo.Items.Count > 0 ? OverlayScreenCombo.Items[0] : null);
    }

    public void SyncFromHotkey()
    {
        SetBalanceUi(App.Audio.CurrentBalance);
        RefreshVolumeDisplay();
    }

    public void RefreshVolumeDisplaySafe()
    {
        if (!Dispatcher.CheckAccess())
        {
            Dispatcher.BeginInvoke(RefreshVolumeDisplay);
        }
        else
        {
            RefreshVolumeDisplay();
        }
    }

    private void RefreshVolumeDisplay()
    {
        try
        {
            var snapshot = App.Audio.GetSnapshot();
            GlobalVolumeBar.Value = snapshot.GlobalVolumePercent;
            GlobalVolumeText.Text = $"{snapshot.GlobalVolumePercent}%";

            if (snapshot.IsDiscordRunning)
            {
                DiscordVolumeBar.Value = snapshot.DiscordVolumePercent;
                DiscordVolumeText.Text = $"{snapshot.DiscordVolumePercent}%";
                DiscordStatusText.Text = IsEnglish ? "Discord is running" : "ديسكورد يعمل الآن";
            }
            else
            {
                DiscordVolumeBar.Value = 0;
                DiscordVolumeText.Text = "—";
                DiscordStatusText.Text = IsEnglish ? "Discord is not open" : "ديسكورد غير مفتوح حاليًا";
            }
        }
        catch
        {
        }
    }

    private void GlobalHotkeyButton_Click(object sender, RoutedEventArgs e)
    {
        _capturing = CapturingTarget.Global;
        GlobalHotkeyButton.Content = IsEnglish ? "Press any key (Esc cancels)..." : "اضغط أي مفتاح (Esc للإلغاء)...";
        DiscordHotkeyButton.Content = App.CurrentSettings.IncreaseDiscordHotkey.ToString();
    }

    private void DiscordHotkeyButton_Click(object sender, RoutedEventArgs e)
    {
        _capturing = CapturingTarget.Discord;
        DiscordHotkeyButton.Content = IsEnglish ? "Press any key (Esc cancels)..." : "اضغط أي مفتاح (Esc للإلغاء)...";
        GlobalHotkeyButton.Content = App.CurrentSettings.IncreaseGlobalHotkey.ToString();
    }

    private void Window_PreviewKeyDown(object sender, KeyEventArgs e)
    {
        if (_capturing == CapturingTarget.None) return;

        var key = e.Key == Key.System ? e.SystemKey : e.Key;

        if (key == Key.Escape)
        {
            _capturing = CapturingTarget.None;
            GlobalHotkeyButton.Content = App.CurrentSettings.IncreaseGlobalHotkey.ToString();
            DiscordHotkeyButton.Content = App.CurrentSettings.IncreaseDiscordHotkey.ToString();
            e.Handled = true;
            return;
        }

        if (key is Key.LeftCtrl or Key.RightCtrl or Key.LeftAlt or Key.RightAlt
            or Key.LeftShift or Key.RightShift or Key.LWin or Key.RWin)
        {
            return;
        }

        var winDown = NativeMethods.IsKeyDown(NativeMethods.VK_LWIN) || NativeMethods.IsKeyDown(NativeMethods.VK_RWIN);
        var binding = new HotkeyBinding(
            key,
            ctrl: Keyboard.Modifiers.HasFlag(ModifierKeys.Control),
            alt: Keyboard.Modifiers.HasFlag(ModifierKeys.Alt),
            shift: Keyboard.Modifiers.HasFlag(ModifierKeys.Shift),
            win: winDown);

        if (_capturing == CapturingTarget.Global)
        {
            App.CurrentSettings.IncreaseGlobalHotkey = binding;
            App.Hotkeys.IncreaseGlobalHotkey = binding.Clone();
            GlobalHotkeyButton.Content = binding.ToString();
        }
        else if (_capturing == CapturingTarget.Discord)
        {
            App.CurrentSettings.IncreaseDiscordHotkey = binding;
            App.Hotkeys.IncreaseDiscordHotkey = binding.Clone();
            DiscordHotkeyButton.Content = binding.ToString();
        }

        _capturing = CapturingTarget.None;
        SaveSettingsAutomatically();
        e.Handled = true;
    }

    private void StepSizeCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_isLoadingUi || StepSizeCombo.SelectedItem is not ComboBoxItem item) return;
        var text = item.Content?.ToString()?.TrimEnd('%') ?? "10";
        if (double.TryParse(text, out var value))
        {
            App.CurrentSettings.StepSizePercent = value;
            BalanceSlider.TickFrequency = value;
            SaveSettingsAutomatically();
        }
    }

    private void DiscordProcessNameBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (_isLoadingUi) return;
        var name = DiscordProcessNameBox.Text;
        App.CurrentSettings.DiscordProcessName = name;
        App.Audio.DiscordProcessName = name;
        SaveSettingsAutomatically();
    }

    private void SettingCheck_Changed(object sender, RoutedEventArgs e)
    {
        if (_isLoadingUi) return;
        App.CurrentSettings.StartMinimizedToTray = StartMinimizedCheck.IsChecked == true;
        App.CurrentSettings.RunAtWindowsStartup = RunAtStartupCheck.IsChecked == true;
        SaveSettingsAutomatically();
    }

    private void OverlaySetting_Changed(object sender, RoutedEventArgs e)
    {
        if (_isLoadingUi) return;
        App.CurrentSettings.ShowVolumeOverlay = ShowOverlayCheck.IsChecked == true;
        App.CurrentSettings.HideOverlayFromCapture = HideOverlayFromCaptureCheck.IsChecked == true;
        App.Overlay?.UpdateCaptureAffinity(App.CurrentSettings.HideOverlayFromCapture);
        SaveSettingsAutomatically();
    }

    private void OverlayScreenCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_isLoadingUi || OverlayScreenCombo.SelectedItem is not ComboBoxItem item || item.Tag is not int index)
        {
            return;
        }

        App.CurrentSettings.OverlayScreenIndex = index;
        SaveSettingsAutomatically();
    }

    private void IslandAppearance_Changed(object sender, TextChangedEventArgs e)
    {
        if (_isLoadingUi) return;

        var appsColor = ColorHelper.TryParse(IslandAppsColorBox.Text);
        var discordColor = ColorHelper.TryParse(IslandDiscordColorBox.Text);

        if (appsColor.HasValue)
        {
            App.CurrentSettings.IslandAppsColor = ColorHelper.ToHex(appsColor.Value);
        }
        if (discordColor.HasValue)
        {
            App.CurrentSettings.IslandDiscordColor = ColorHelper.ToHex(discordColor.Value);
        }

        var invalid = !appsColor.HasValue || !discordColor.HasValue;
        ColorValidationText.Text = invalid
            ? (IsEnglish ? "Invalid hex color (example: #34C759)" : "صيغة اللون غير صحيحة (مثال: #34C759)")
            : string.Empty;

        UpdatePreviewColors(App.CurrentSettings);
        App.Overlay?.UpdateColors(App.CurrentSettings);
        if (!invalid)
        {
            SaveSettingsAutomatically();
        }
    }

    private void UpdatePreviewColors(AppSettings settings)
    {
        var appsBrush = new SolidColorBrush(ColorHelper.ParseOrDefault(settings.IslandAppsColor, Color.FromRgb(52, 199, 89)));
        var discordBrush = new SolidColorBrush(ColorHelper.ParseOrDefault(settings.IslandDiscordColor, Color.FromRgb(88, 101, 242)));
        appsBrush.Freeze();
        discordBrush.Freeze();

        IslandAppsPreviewText.Foreground = appsBrush;
        IslandAppsPreviewBar.Foreground = appsBrush;
        IslandDiscordPreviewText.Foreground = discordBrush;
    }

    private void ResetBalanceButton_Click(object sender, RoutedEventArgs e)
    {
        ApplyBalance(0, OverlayActiveType.Apps);
    }

    private void QuickModeButton_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string value } || !double.TryParse(value, out var balance)) return;
        ApplyBalance(balance, balance > 0 ? OverlayActiveType.Discord : OverlayActiveType.Apps);
    }

    private void PreviewOverlayButton_Click(object sender, RoutedEventArgs e)
    {
        App.LastOverlayActive = OverlayActiveType.Apps;
        ((App)Application.Current).ShowVolumeOverlay();
    }

    private void ResetOverlayPositionButton_Click(object sender, RoutedEventArgs e)
    {
        App.CurrentSettings.OverlayPosition = "Top";
        App.CurrentSettings.OverlayPosX = -1;
        App.CurrentSettings.OverlayPosY = -1;
        App.Overlay?.ResetToCenter();
        SaveSettingsAutomatically();
        ((App)Application.Current).ShowVolumeOverlay();
    }

    private void OverlayPosition_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string position }) return;
        App.CurrentSettings.OverlayPosition = position;
        SaveSettingsAutomatically();
        ((App)Application.Current).ShowVolumeOverlay();
    }

    private void BalanceSlider_ValueChanged(object sender, RoutedPropertyChangedEventArgs<double> e)
    {
        if (_isLoadingUi || _isUpdatingBalance) return;
        ApplyBalance(e.NewValue, e.NewValue > 0 ? OverlayActiveType.Discord : OverlayActiveType.Apps);
    }

    private void BalanceNudge_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string tag } && int.TryParse(tag, out var direction))
        {
            ApplyBalance(App.Audio.CurrentBalance - direction * App.CurrentSettings.StepSizePercent, OverlayActiveType.Apps);
        }
    }

    private void DiscordNudge_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string tag } && int.TryParse(tag, out var direction))
        {
            ApplyBalance(App.Audio.CurrentBalance + direction * App.CurrentSettings.StepSizePercent, OverlayActiveType.Discord);
        }
    }

    private void ApplyBalance(double balance, OverlayActiveType active)
    {
        App.Audio.ApplyBalancePreset(balance);
        App.LastOverlayActive = active;
        App.CurrentSettings.LastBalance = App.Audio.CurrentBalance;
        ((App)Application.Current).ScheduleSettingsSave();
        SetBalanceUi(App.Audio.CurrentBalance);
        RefreshVolumeDisplay();
        ((App)Application.Current).ShowVolumeOverlay();
    }

    private void SetBalanceUi(double balance)
    {
        _isUpdatingBalance = true;
        BalanceSlider.Value = balance;
        _isUpdatingBalance = false;

        var apps = (int)Math.Round(100 - Math.Max(0, balance));
        var discord = (int)Math.Round(100 - Math.Max(0, -balance));
        BalanceAppsText.Text = $"{apps}%";
        BalanceDiscordText.Text = $"{discord}%";
        IslandAppsPreviewBar.Value = apps;
    }

    private void ThemeButton_Click(object sender, RoutedEventArgs e)
    {
        App.CurrentSettings.IsDarkTheme = !App.CurrentSettings.IsDarkTheme;
        App.ApplyTheme(App.CurrentSettings.IsDarkTheme);
        App.SaveSettingsNow();
        ((App)Application.Current).RecreateMainWindow(this);
    }

    private async void CheckUpdateButton_Click(object sender, RoutedEventArgs e)
    {
        if (_isCheckingUpdate) return;
        _isCheckingUpdate = true;
        CheckUpdateButton.IsEnabled = false;
        CheckUpdateButton.Content = IsEnglish ? "Checking..." : "جارٍ الفحص...";

        try
        {
            var result = await _updateService.CheckForUpdatesAsync();
            if (!result.IsSuccess)
            {
                var errMsg = IsEnglish
                    ? $"Could not check for updates ({result.ErrorMessage}).\nOpen the GitHub releases page?"
                    : $"تعذّر التحقق من التحديثات ({result.ErrorMessage}).\nهل تريد فتح صفحة الإصدارات على GitHub؟";
                if (MessageBox.Show(this, errMsg, "Windows Audio Balancer", MessageBoxButton.YesNo, MessageBoxImage.Warning) == MessageBoxResult.Yes)
                {
                    UpdateService.OpenUrl(result.ReleaseUrl);
                }
                return;
            }

            if (!result.IsUpdateAvailable)
            {
                var upToDateMsg = IsEnglish
                    ? $"You are already on the latest version (v{result.CurrentVersion.ToString(3)})."
                    : $"أنت تستخدم أحدث إصدار بالفعل (v{result.CurrentVersion.ToString(3)}).";
                SavedHintText.Text = IsEnglish ? "Up to date ✓" : "أنت على آخر تحديث ✓";
                MessageBox.Show(this, upToDateMsg, "Windows Audio Balancer", MessageBoxButton.OK, MessageBoxImage.Information);
                return;
            }

            var newVer = result.LatestTag ?? $"v{result.LatestVersion}";
            var prompt = IsEnglish
                ? $"A new version ({newVer}) is available!\nCurrent version: v{result.CurrentVersion.ToString(3)}\n\nDownload and install it now?"
                : $"يوجد إصدار جديد ({newVer})!\nالإصدار الحالي: v{result.CurrentVersion.ToString(3)}\n\nهل تريد التحميل والتحديث تلقائياً الآن؟";

            if (MessageBox.Show(this, prompt, "Windows Audio Balancer", MessageBoxButton.YesNo, MessageBoxImage.Question) != MessageBoxResult.Yes)
            {
                return;
            }

            var progress = new Progress<int>(pct =>
                CheckUpdateButton.Content = IsEnglish ? $"{pct}%" : $"{pct}%");

            var (started, error) = await _updateService.DownloadAndApplyUpdateAsync(result, progress);
            if (started)
            {
                Application.Current.Shutdown();
                return;
            }

            if (!string.IsNullOrEmpty(error))
            {
                var failMsg = IsEnglish
                    ? $"Auto-update could not start:\n{error}\n\nOpen the release page to download manually?"
                    : $"تعذّر التحديث التلقائي:\n{error}\n\nهل تريد فتح صفحة التحميل اليدوي؟";
                if (MessageBox.Show(this, failMsg, "Windows Audio Balancer", MessageBoxButton.YesNo, MessageBoxImage.Warning) == MessageBoxResult.Yes)
                {
                    UpdateService.OpenUrl(result.ReleaseUrl);
                }
            }
        }
        finally
        {
            _isCheckingUpdate = false;
            CheckUpdateButton.IsEnabled = true;
            CheckUpdateButton.Content = IsEnglish ? "Update" : "تحديث";
        }
    }

    private void LanguageButton_Click(object sender, RoutedEventArgs e)
    {
        App.CurrentSettings.UseEnglish = !App.CurrentSettings.UseEnglish;
        ApplyLanguage(App.CurrentSettings.UseEnglish);
        ((App)Application.Current).UpdateTrayLanguage(App.CurrentSettings.UseEnglish);
        var prevLoading = _isLoadingUi;
        _isLoadingUi = true;
        PopulateScreenCombo(App.CurrentSettings.OverlayScreenIndex);
        _isLoadingUi = prevLoading;
        SaveSettingsAutomatically();
    }

    private void ResetAllButton_Click(object sender, RoutedEventArgs e)
    {
        var dark = App.CurrentSettings.IsDarkTheme;
        var english = App.CurrentSettings.UseEnglish;

        App.CurrentSettings = new AppSettings
        {
            IsDarkTheme = dark,
            UseEnglish = english
        };
        App.Audio.DiscordProcessName = App.CurrentSettings.DiscordProcessName;
        App.Audio.ResetToBalanced();
        App.Hotkeys.IncreaseGlobalHotkey = App.CurrentSettings.IncreaseGlobalHotkey.Clone();
        App.Hotkeys.IncreaseDiscordHotkey = App.CurrentSettings.IncreaseDiscordHotkey.Clone();
        App.Overlay?.UpdateColors(App.CurrentSettings);
        App.Overlay?.UpdateCaptureAffinity(App.CurrentSettings.HideOverlayFromCapture);

        LoadFromSettings();
        App.SaveSettingsNow();
        SavedHintText.Text = english ? "Settings reset" : "تمت إعادة ضبط الإعدادات";
    }

    private void SaveSettingsAutomatically()
    {
        ((App)Application.Current).ScheduleSettingsSave();
        SavedHintText.Text = IsEnglish ? "Saved automatically ✓" : "تم الحفظ تلقائياً ✓";
    }

    private void SaveWindowPlacement()
    {
        if (_isLoadingUi) return;
        if (WindowState == WindowState.Normal)
        {
            App.CurrentSettings.WindowWidth = Width;
            App.CurrentSettings.WindowHeight = Height;
            App.CurrentSettings.WindowLeft = Left;
            App.CurrentSettings.WindowTop = Top;
        }
        ((App)Application.Current).ScheduleSettingsSave();
    }

    private void MainWindow_Closing(object? sender, System.ComponentModel.CancelEventArgs e)
    {
        ((App)Application.Current).FlushPendingSave();

        if (_forceClose)
        {
            return;
        }

        if (App.CurrentSettings.StartMinimizedToTray)
        {
            e.Cancel = true;
            Hide();
        }
    }

    protected override void OnClosed(EventArgs e)
    {
        _refreshTimer.Stop();
        base.OnClosed(e);
    }

    public void ForceClose() => _forceClose = true;

    private void ApplyLanguage(bool english)
    {
        FlowDirection = english ? FlowDirection.LeftToRight : FlowDirection.RightToLeft;
        Title = english ? "Windows Audio Balancer" : "موازن الصوت";
        LanguageButton.Content = english ? "ع" : "EN";
        if (!_isCheckingUpdate)
        {
            CheckUpdateButton.Content = english ? "Update" : "تحديث";
        }
        CheckUpdateButton.ToolTip = english
            ? "Check GitHub for updates"
            : "التحقق من التحديثات من GitHub";

        AppTitleText.Text = english ? "Audio Balancer" : "موازن الصوت";
        HeaderStatusText.Text = english ? "Apps & Discord balance" : "توازن Apps و Discord";
        BalanceHeadingText.Text = english ? "Balance point" : "نقطة التوازن";
        BalanceSubtitleText.Text = english
            ? "Controls Apps and Discord as two groups only"
            : "تتحكم في Apps و Discord كمجموعتين فقط";
        ResetBalanceButton.Content = english ? "Reset balance" : "إعادة التوازن";
        ModeBalancedButton.Content = english ? "Balanced" : "متوازن";
        ModeCallButton.Content = english ? "Call" : "مكالمة";
        ModeGamingButton.Content = english ? "Gaming & video" : "لعب ومشاهدة";

        AppsAdjustLabel.Text = english ? "Adjust balance" : "تعديل التوازن";
        DiscordAdjustLabel.Text = english ? "Adjust balance" : "تعديل التوازن";

        IslandPreviewHeadingText.Text = english ? "Island preview" : "معاينة الجزيرة";
        PreviewOverlayButton.Content = english ? "Show island" : "عرض الجزيرة";
        ResetOverlayPosButton.Content = english ? "Center island" : "توسيط الجزيرة";

        ShortcutsExpander.Header = english ? "Shortcuts" : "الاختصارات";
        AppsShortcutLabel.Text = english ? "Apps shortcut" : "اختصار Apps";
        DiscordShortcutLabel.Text = english ? "Discord shortcut" : "اختصار Discord";

        AppearanceExpander.Header = english ? "Appearance & island" : "المظهر والجزيرة";
        OverlayPositionLabel.Text = english ? "Island position" : "موضع الجزيرة";
        PosTopButton.Content = english ? "Top" : "أعلى";
        PosLeftButton.Content = english ? "Left" : "يسار";
        PosRightButton.Content = english ? "Right" : "يمين";
        AppsColorLabel.Text = english ? "Apps color" : "لون Apps";
        DiscordColorLabel.Text = english ? "Discord color" : "لون Discord";
        OverlayScreenLabel.Text = english ? "Island display" : "شاشة عرض الجزيرة";
        ShowOverlayCheck.Content = english ? "Show island while adjusting" : "إظهار الجزيرة عند التحكم";
        HideOverlayFromCaptureCheck.Content = english ? "Hide island from capture / OBS" : "إخفاء الجزيرة عن البث والتصوير (OBS)";

        SystemExpander.Header = english ? "Discord & system" : "Discord والنظام";
        DiscordProcessLabel.Text = english ? "Discord process name(s)" : "اسم عملية Discord";
        StepSizeLabel.Text = english ? "Step size" : "حجم الخطوة";
        StartMinimizedCheck.Content = english ? "Start minimized" : "بدء مصغر";
        RunAtStartupCheck.Content = english ? "Run with Windows" : "تشغيل مع Windows";
        ResetAllButton.Content = english ? "Reset settings" : "إعادة ضبط الإعدادات";

        if (_capturing == CapturingTarget.None)
        {
            GlobalHotkeyButton.Content = App.CurrentSettings.IncreaseGlobalHotkey.ToString();
            DiscordHotkeyButton.Content = App.CurrentSettings.IncreaseDiscordHotkey.ToString();
        }

        if (!string.IsNullOrEmpty(SavedHintText.Text))
        {
            SavedHintText.Text = english ? "Saved automatically ✓" : "تم الحفظ تلقائياً ✓";
        }

        RefreshVolumeDisplay();
    }
}
