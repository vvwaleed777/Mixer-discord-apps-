using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows;

namespace WindowsAudioBalancer.Helpers;

public sealed record MonitorInfo(
    int Index,
    string DeviceName,
    bool IsPrimary,
    Rect WorkArea);

/// <summary>
/// Lists displays using Win32 APIs and converts physical monitor coordinates
/// into WPF device-independent pixels (DIPs), respecting taskbar work areas
/// and per-monitor DPI scaling.
/// </summary>
public static class DisplayHelper
{
    private const uint MonitorInfoPrimaryFlag = 1;
    private const int MdtEffectiveDpi = 0;

    public static IReadOnlyList<MonitorInfo> GetMonitors()
    {
        var monitors = new List<MonitorInfo>();
        try
        {
            NativeMethods.EnumDisplayMonitors(
                IntPtr.Zero,
                IntPtr.Zero,
                (IntPtr hMonitor, IntPtr _, ref NativeMethods.Rect _, IntPtr _) =>
                {
                    var info = new NativeMethods.MonitorInfoEx
                    {
                        Size = Marshal.SizeOf<NativeMethods.MonitorInfoEx>()
                    };

                    if (NativeMethods.GetMonitorInfo(hMonitor, ref info))
                    {
                        var (scaleX, scaleY) = GetMonitorScale(hMonitor);
                        var work = new Rect(
                            info.Work.Left / scaleX,
                            info.Work.Top / scaleY,
                            (info.Work.Right - info.Work.Left) / scaleX,
                            (info.Work.Bottom - info.Work.Top) / scaleY);

                        monitors.Add(new MonitorInfo(
                            monitors.Count,
                            info.DeviceName,
                            (info.Flags & MonitorInfoPrimaryFlag) != 0,
                            work));
                    }

                    return true;
                },
                IntPtr.Zero);
        }
        catch
        {
            // Fall back to WPF primary work area below.
        }

        if (monitors.Count == 0)
        {
            monitors.Add(new MonitorInfo(0, "Primary Display", true, SystemParameters.WorkArea));
        }

        return monitors;
    }

    public static Rect GetWorkArea(int screenIndex)
    {
        var monitors = GetMonitors();
        if (screenIndex >= 0 && screenIndex < monitors.Count)
        {
            return monitors[screenIndex].WorkArea;
        }

        return monitors.FirstOrDefault(m => m.IsPrimary)?.WorkArea ?? monitors[0].WorkArea;
    }

    private static (double ScaleX, double ScaleY) GetMonitorScale(IntPtr hMonitor)
    {
        try
        {
            if (NativeMethods.GetDpiForMonitor(hMonitor, MdtEffectiveDpi, out var dpiX, out var dpiY) == 0
                && dpiX > 0 && dpiY > 0)
            {
                return (dpiX / 96.0, dpiY / 96.0);
            }
        }
        catch
        {
            // GetDpiForMonitor may not be available on older environments.
        }

        return (1.0, 1.0);
    }
}
