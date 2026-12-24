using System;
using System.Linq;
using System.Windows.Input;

namespace WindowsAudioBalancer.Models;

/// <summary>
/// Persisted user configuration stored as JSON by SettingsService.
/// </summary>
public class AppSettings
{
    public static readonly double[] AllowedStepSizes = { 2, 5, 10, 20 };
    public static readonly string[] AllowedOverlayPositions = { "Top", "Left", "Right" };

    private double _stepSizePercent = 10;
    private double _lastBalance;
    private string _overlayPosition = "Top";
    private string _discordProcessName = "Discord";

    public double StepSizePercent
    {
        get => _stepSizePercent;
        set => _stepSizePercent = AllowedStepSizes.Contains(value) ? value : 10;
    }

    public HotkeyBinding IncreaseGlobalHotkey { get; set; } = new(Key.PageUp);
    public HotkeyBinding IncreaseDiscordHotkey { get; set; } = new(Key.PageDown);

    public string DiscordProcessName
    {
        get => _discordProcessName;
        set => _discordProcessName = string.IsNullOrWhiteSpace(value) ? "Discord" : value.Trim();
    }

    public bool StartMinimizedToTray { get; set; } = true;
    public bool RunAtWindowsStartup { get; set; }
    public bool ShowVolumeOverlay { get; set; } = true;
    public bool HideOverlayFromCapture { get; set; }

    public string IslandAppsColor { get; set; } = "#FF34C759";
    public string IslandDiscordColor { get; set; } = "#FF5865F2";
    public double OverlayPosX { get; set; } = -1;
    public double OverlayPosY { get; set; } = -1;

    public double WindowWidth { get; set; } = 900;
    public double WindowHeight { get; set; } = 760;
    public double WindowLeft { get; set; } = -1;
    public double WindowTop { get; set; } = -1;

    public double LastBalance
    {
        get => _lastBalance;
        set => _lastBalance = double.IsFinite(value) ? Math.Clamp(value, -100, 100) : 0;
    }

    public bool IsDarkTheme { get; set; } = true;
    public bool UseEnglish { get; set; }

    public string OverlayPosition
    {
        get => _overlayPosition;
        set => _overlayPosition = AllowedOverlayPositions.Contains(value, StringComparer.OrdinalIgnoreCase)
            ? AllowedOverlayPositions.First(p => string.Equals(p, value, StringComparison.OrdinalIgnoreCase))
            : "Top";
    }

    /// <summary>Overlay target monitor index (-1 = primary/automatic).</summary>
    public int OverlayScreenIndex { get; set; } = -1;

    public void Normalize()
    {
        IncreaseGlobalHotkey ??= new HotkeyBinding(Key.PageUp);
        IncreaseDiscordHotkey ??= new HotkeyBinding(Key.PageDown);
        DiscordProcessName = _discordProcessName;
        StepSizePercent = _stepSizePercent;
        LastBalance = _lastBalance;
        OverlayPosition = _overlayPosition;

        if (!double.IsFinite(WindowWidth) || WindowWidth < 700) WindowWidth = 900;
        if (!double.IsFinite(WindowHeight) || WindowHeight < 620) WindowHeight = 760;
        if (OverlayScreenIndex < -1) OverlayScreenIndex = -1;
    }

    public AppSettings Clone()
    {
        return new AppSettings
        {
            StepSizePercent = StepSizePercent,
            IncreaseGlobalHotkey = (IncreaseGlobalHotkey ?? new HotkeyBinding(Key.PageUp)).Clone(),
            IncreaseDiscordHotkey = (IncreaseDiscordHotkey ?? new HotkeyBinding(Key.PageDown)).Clone(),
            DiscordProcessName = DiscordProcessName,
            StartMinimizedToTray = StartMinimizedToTray,
            RunAtWindowsStartup = RunAtWindowsStartup,
            ShowVolumeOverlay = ShowVolumeOverlay,
            HideOverlayFromCapture = HideOverlayFromCapture,
            IslandAppsColor = IslandAppsColor,
            IslandDiscordColor = IslandDiscordColor,
            OverlayPosX = OverlayPosX,
            OverlayPosY = OverlayPosY,
            WindowWidth = WindowWidth,
            WindowHeight = WindowHeight,
            WindowLeft = WindowLeft,
            WindowTop = WindowTop,
            LastBalance = LastBalance,
            IsDarkTheme = IsDarkTheme,
            UseEnglish = UseEnglish,
            OverlayPosition = OverlayPosition,
            OverlayScreenIndex = OverlayScreenIndex
        };
    }
}
