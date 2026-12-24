using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Shapes;
using System.Windows.Threading;
using WindowsAudioBalancer.Helpers;
using WindowsAudioBalancer.Models;

namespace WindowsAudioBalancer;

public enum OverlayActiveType
{
    Apps,
    Discord
}

public partial class OverlayWindow : Window
{
    private const int TotalColumns = 8;
    private const int BlocksPerColumn = 3;
    private const int TotalBlocks = TotalColumns * BlocksPerColumn;
    private const double IslandLongSide = 380;
    private const double IslandShortSide = 52;
    private static readonly TimeSpan AnimationDuration = TimeSpan.FromMilliseconds(300);

    private static readonly SolidColorBrush InactiveBrush = CreateFrozenBrush(Color.FromRgb(28, 28, 30));
    private static readonly Color DefaultAppsColor = Color.FromRgb(52, 199, 89);
    private static readonly Color DefaultDiscordColor = Color.FromRgb(88, 101, 242);

    private readonly DispatcherTimer _hideTimer;
    private readonly DispatcherTimer _topmostTimer;
    private readonly List<Rectangle> _appsBlocks = [];
    private readonly List<Rectangle> _discordBlocks = [];

    private Color _appsColor = DefaultAppsColor;
    private Color _discordColor = DefaultDiscordColor;
    private SolidColorBrush _appsBrush;
    private SolidColorBrush _discordBrush;
    private DropShadowEffect _appsEffect;
    private DropShadowEffect _discordEffect;

    private string _activePosition = "Top";
    private int _activeScreenIndex = -1;
    private bool _isVisible;

    public OverlayWindow()
    {
        InitializeComponent();

        _appsBrush = CreateFrozenBrush(_appsColor);
        _discordBrush = CreateFrozenBrush(_discordColor);
        _appsEffect = CreateFrozenGlow(_appsColor);
        _discordEffect = CreateFrozenGlow(_discordColor);

        _appsBlocks.AddRange(CreateBlocks(AppsGrid, FlowDirection.RightToLeft));
        _discordBlocks.AddRange(CreateBlocks(DiscordGrid, FlowDirection.LeftToRight));

        _hideTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(2700) };
        _hideTimer.Tick += (_, _) => BeginHide();
        _topmostTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(500) };
        _topmostTimer.Tick += (_, _) => EnsureTopmost();
        SourceInitialized += (_, _) => SetupWindow();
    }

    public void UpdateColors(AppSettings settings)
    {
        var newAppsColor = ColorHelper.ParseOrDefault(settings.IslandAppsColor, DefaultAppsColor);
        var newDiscordColor = ColorHelper.ParseOrDefault(settings.IslandDiscordColor, DefaultDiscordColor);

        if (newAppsColor != _appsColor)
        {
            _appsColor = newAppsColor;
            _appsBrush = CreateFrozenBrush(_appsColor);
            _appsEffect = CreateFrozenGlow(_appsColor);
        }

        if (newDiscordColor != _discordColor)
        {
            _discordColor = newDiscordColor;
            _discordBrush = CreateFrozenBrush(_discordColor);
            _discordEffect = CreateFrozenGlow(_discordColor);
        }

        AppsText.Foreground = _appsBrush;
        DiscordText.Foreground = _discordBrush;
    }

    public void UpdateCaptureAffinity(bool hideFromCapture)
    {
        var handle = new WindowInteropHelper(this).Handle;
        if (handle == IntPtr.Zero) return;

        NativeMethods.SetWindowDisplayAffinity(
            handle,
            hideFromCapture ? NativeMethods.WDA_EXCLUDEFROMCAPTURE : NativeMethods.WDA_NONE);
    }

    public void ShowVolumes(
        int appsPercent,
        int discordPercent,
        bool isDiscordRunning,
        AppSettings settings,
        OverlayActiveType activeType)
    {
        if (!settings.ShowVolumeOverlay)
        {
            HideOverlay();
            return;
        }

        UpdateColors(settings);
        UpdateCaptureAffinity(settings.HideOverlayFromCapture);

        var positionChanged = !string.Equals(_activePosition, settings.OverlayPosition, StringComparison.OrdinalIgnoreCase)
            || _activeScreenIndex != settings.OverlayScreenIndex;

        _activePosition = settings.OverlayPosition;
        _activeScreenIndex = settings.OverlayScreenIndex;
        ApplyLayout(_activePosition);

        DiscordText.Opacity = isDiscordRunning ? 1.0 : 0.45;
        RenderSide(_appsBlocks, PercentToBlocks(appsPercent), _appsBrush, _appsEffect);
        RenderSide(_discordBlocks, isDiscordRunning ? PercentToBlocks(discordPercent) : 0, _discordBrush, _discordEffect);

        _hideTimer.Stop();
        BeginAnimation(OpacityProperty, null);
        Opacity = 1;

        if (!_isVisible)
        {
            ClearPositionAnimations();
            SetTargetPosition(settings, startOffscreen: true);
            Show();
            EnsureTopmost();
            _topmostTimer.Start();
            BeginShow(settings);
        }
        else if (positionChanged)
        {
            ClearPositionAnimations();
            SetTargetPosition(settings, startOffscreen: false);
            EnsureTopmost();
        }

        _hideTimer.Start();
        _isVisible = true;
    }

    public void HideOverlay()
    {
        _hideTimer.Stop();
        _topmostTimer.Stop();
        _isVisible = false;
        ClearPositionAnimations();
        Opacity = 0;
        Hide();
    }

    public void ResetToCenter()
    {
        var settings = App.CurrentSettings;
        settings.OverlayPosition = "Top";
        settings.OverlayPosX = -1;
        settings.OverlayPosY = -1;
        _activePosition = "Top";
        ApplyLayout("Top");
        ClearPositionAnimations();
        SetTargetPosition(settings, startOffscreen: false);
        App.SaveSettingsNow();
    }

    private void ClearPositionAnimations()
    {
        BeginAnimation(TopProperty, null);
        BeginAnimation(LeftProperty, null);
    }

    private (double Left, double Top) ComputeVisiblePosition(AppSettings settings, Rect area)
    {
        return settings.OverlayPosition switch
        {
            "Left" => (area.Left, area.Top + (area.Height - Height) / 2.0),
            "Right" => (area.Right - Width, area.Top + (area.Height - Height) / 2.0),
            _ => ComputeTopPosition(settings, area)
        };
    }

    private (double Left, double Top) ComputeTopPosition(AppSettings settings, Rect area)
    {
        var hasSavedPosition = settings.OverlayPosX >= area.Left
            && settings.OverlayPosX <= area.Right - Width
            && settings.OverlayPosY >= area.Top
            && settings.OverlayPosY <= area.Bottom - Height;

        return hasSavedPosition
            ? (settings.OverlayPosX, settings.OverlayPosY)
            : (area.Left + (area.Width - Width) / 2.0, area.Top);
    }

    private void SetTargetPosition(AppSettings settings, bool startOffscreen)
    {
        var area = DisplayHelper.GetWorkArea(settings.OverlayScreenIndex);
        var (targetLeft, targetTop) = ComputeVisiblePosition(settings, area);

        if (!startOffscreen)
        {
            Left = targetLeft;
            Top = targetTop;
            return;
        }

        switch (settings.OverlayPosition)
        {
            case "Left":
                Left = area.Left - Width;
                Top = targetTop;
                break;
            case "Right":
                Left = area.Right;
                Top = targetTop;
                break;
            default:
                Left = targetLeft;
                Top = area.Top - Height;
                break;
        }
    }

    private void ApplyLayout(string position)
    {
        var vertical = position is "Left" or "Right";
        Width = vertical ? IslandShortSide : IslandLongSide;
        Height = vertical ? IslandLongSide : IslandShortSide;

        // Flat edge touches the screen border; rounded corners face inward.
        IslandBorder.CornerRadius = new CornerRadius(0, 0, 22, 22);
        IslandBorder.LayoutTransform = position switch
        {
            "Left" => new RotateTransform(-90),
            "Right" => new RotateTransform(90),
            _ => Transform.Identity
        };
    }

    private List<Rectangle> CreateBlocks(ItemsControl grid, FlowDirection flowDirection)
    {
        grid.FlowDirection = flowDirection;
        var blocks = new List<Rectangle>(TotalBlocks);

        for (var column = 0; column < TotalColumns; column++)
        {
            var columnBlocks = new Rectangle[BlocksPerColumn];
            var columnPanel = new StackPanel
            {
                Width = 11,
                Orientation = Orientation.Vertical
            };

            for (var row = BlocksPerColumn - 1; row >= 0; row--)
            {
                var block = new Rectangle
                {
                    Width = 7,
                    Height = 7,
                    RadiusX = 1.5,
                    RadiusY = 1.5,
                    Fill = InactiveBrush,
                    HorizontalAlignment = HorizontalAlignment.Center
                };
                columnBlocks[row] = block;
                columnPanel.Children.Add(block);
            }

            blocks.AddRange(columnBlocks);
            grid.Items.Add(columnPanel);
        }

        return blocks;
    }

    private static void RenderSide(
        IReadOnlyList<Rectangle> blocks,
        int level,
        SolidColorBrush activeBrush,
        DropShadowEffect activeEffect)
    {
        for (var i = 0; i < blocks.Count; i++)
        {
            var isActive = i < level;
            blocks[i].Fill = isActive ? activeBrush : InactiveBrush;
            blocks[i].Effect = isActive ? activeEffect : null;
        }
    }

    private static int PercentToBlocks(int percent)
    {
        var clamped = Math.Clamp(percent, 0, 100);
        return (int)Math.Round(clamped / 100.0 * TotalBlocks);
    }

    private static SolidColorBrush CreateFrozenBrush(Color color)
    {
        var brush = new SolidColorBrush(color);
        brush.Freeze();
        return brush;
    }

    private static DropShadowEffect CreateFrozenGlow(Color color)
    {
        var effect = new DropShadowEffect
        {
            Color = color,
            BlurRadius = 4,
            ShadowDepth = 0,
            Opacity = 1
        };
        effect.Freeze();
        return effect;
    }

    private void EnsureTopmost()
    {
        var handle = new WindowInteropHelper(this).Handle;
        if (handle == IntPtr.Zero) return;

        NativeMethods.SetWindowPos(
            handle,
            NativeMethods.HWND_TOPMOST,
            0, 0, 0, 0,
            NativeMethods.SWP_NOMOVE | NativeMethods.SWP_NOSIZE | NativeMethods.SWP_NOACTIVATE | NativeMethods.SWP_SHOWWINDOW);
    }

    private void SetupWindow()
    {
        var handle = new WindowInteropHelper(this).Handle;
        var style = NativeMethods.GetWindowLong(handle, NativeMethods.GWL_EXSTYLE);
        style |= NativeMethods.WS_EX_NOACTIVATE | NativeMethods.WS_EX_TOOLWINDOW | NativeMethods.WS_EX_TRANSPARENT;
        NativeMethods.SetWindowLong(handle, NativeMethods.GWL_EXSTYLE, style);
        UpdateCaptureAffinity(App.CurrentSettings.HideOverlayFromCapture);
        EnsureTopmost();
    }

    private void BeginShow(AppSettings settings)
    {
        _hideTimer.Stop();
        var area = DisplayHelper.GetWorkArea(settings.OverlayScreenIndex);
        var (targetLeft, targetTop) = ComputeVisiblePosition(settings, area);

        var easing = new CubicEase { EasingMode = EasingMode.EaseOut };
        switch (settings.OverlayPosition)
        {
            case "Left":
                BeginAnimation(LeftProperty, new DoubleAnimation(area.Left - Width, targetLeft, AnimationDuration) { EasingFunction = easing });
                break;
            case "Right":
                BeginAnimation(LeftProperty, new DoubleAnimation(area.Right, targetLeft, AnimationDuration) { EasingFunction = easing });
                break;
            default:
                BeginAnimation(TopProperty, new DoubleAnimation(area.Top - Height, targetTop, AnimationDuration) { EasingFunction = easing });
                break;
        }
    }

    private void BeginHide()
    {
        _hideTimer.Stop();
        _topmostTimer.Stop();
        _isVisible = false;

        var area = DisplayHelper.GetWorkArea(_activeScreenIndex);
        var easing = new CubicEase { EasingMode = EasingMode.EaseIn };

        DoubleAnimation slide;
        DependencyProperty property;
        switch (_activePosition)
        {
            case "Left":
                property = LeftProperty;
                slide = new DoubleAnimation(Left, area.Left - Width, AnimationDuration) { EasingFunction = easing };
                break;
            case "Right":
                property = LeftProperty;
                slide = new DoubleAnimation(Left, area.Right, AnimationDuration) { EasingFunction = easing };
                break;
            default:
                property = TopProperty;
                slide = new DoubleAnimation(Top, area.Top - Height, AnimationDuration) { EasingFunction = easing };
                break;
        }

        slide.Completed += (_, _) =>
        {
            if (!_isVisible)
            {
                Hide();
            }
        };
        BeginAnimation(property, slide);
    }

    protected override void OnClosed(EventArgs e)
    {
        _hideTimer.Stop();
        _topmostTimer.Stop();
        base.OnClosed(e);
    }
}
