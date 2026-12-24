using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows.Input;
using WindowsAudioBalancer.Helpers;
using WindowsAudioBalancer.Models;

namespace WindowsAudioBalancer.Services;

/// <summary>
/// Captures global hotkeys via WH_KEYBOARD_LL even while fullscreen games have focus.
/// Keep event subscribers lightweight or dispatch work asynchronously so Windows
/// does not time out and drop the keyboard hook.
/// </summary>
public sealed class HotkeyService : IDisposable
{
    private readonly NativeMethods.LowLevelKeyboardProc _proc;
    private IntPtr _hookId = IntPtr.Zero;

    private volatile HotkeyBinding _increaseGlobalHotkey = new(Key.PageUp);
    private volatile HotkeyBinding _increaseDiscordHotkey = new(Key.PageDown);

    public HotkeyBinding IncreaseGlobalHotkey
    {
        get => _increaseGlobalHotkey;
        set => _increaseGlobalHotkey = value ?? new HotkeyBinding(Key.PageUp);
    }

    public HotkeyBinding IncreaseDiscordHotkey
    {
        get => _increaseDiscordHotkey;
        set => _increaseDiscordHotkey = value ?? new HotkeyBinding(Key.PageDown);
    }

    public bool IsHookActive => _hookId != IntPtr.Zero;

    public event Action? IncreaseGlobalRequested;
    public event Action? IncreaseDiscordRequested;

    public HotkeyService()
    {
        _proc = HookCallback;
    }

    public void Start()
    {
        if (_hookId != IntPtr.Zero) return;

        using var curProcess = Process.GetCurrentProcess();
        using var curModule = curProcess.MainModule;
        var moduleHandle = curModule != null
            ? NativeMethods.GetModuleHandle(curModule.ModuleName)
            : IntPtr.Zero;

        _hookId = NativeMethods.SetWindowsHookEx(
            NativeMethods.WH_KEYBOARD_LL,
            _proc,
            moduleHandle,
            0);

        if (_hookId == IntPtr.Zero)
        {
            throw new InvalidOperationException("تعذّر تسجيل اختصارات لوحة المفاتيح العامة.");
        }
    }

    public void Stop()
    {
        if (_hookId == IntPtr.Zero) return;
        NativeMethods.UnhookWindowsHookEx(_hookId);
        _hookId = IntPtr.Zero;
    }

    private IntPtr HookCallback(int nCode, IntPtr wParam, IntPtr lParam)
    {
        try
        {
            if (nCode >= 0
                && lParam != IntPtr.Zero
                && (wParam == (IntPtr)NativeMethods.WM_KEYDOWN || wParam == (IntPtr)NativeMethods.WM_SYSKEYDOWN))
            {
                var data = Marshal.PtrToStructure<NativeMethods.KBDLLHOOKSTRUCT>(lParam);
                var key = KeyInterop.KeyFromVirtualKey((int)data.vkCode);

                var ctrl = NativeMethods.IsKeyDown(NativeMethods.VK_CONTROL);
                var alt = NativeMethods.IsKeyDown(NativeMethods.VK_MENU);
                var shift = NativeMethods.IsKeyDown(NativeMethods.VK_SHIFT);
                var win = NativeMethods.IsKeyDown(NativeMethods.VK_LWIN) || NativeMethods.IsKeyDown(NativeMethods.VK_RWIN);

                if (_increaseGlobalHotkey.Matches(key, ctrl, alt, shift, win))
                {
                    IncreaseGlobalRequested?.Invoke();
                }
                else if (_increaseDiscordHotkey.Matches(key, ctrl, alt, shift, win))
                {
                    IncreaseDiscordRequested?.Invoke();
                }
            }
        }
        catch
        {
            // Never let exceptions escape a low-level keyboard hook.
        }

        return NativeMethods.CallNextHookEx(_hookId, nCode, wParam, lParam);
    }

    public void Dispose() => Stop();
}
