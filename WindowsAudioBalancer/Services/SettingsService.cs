using System;
using System.IO;
using System.Text.Json;
using Microsoft.Win32;
using WindowsAudioBalancer.Models;

namespace WindowsAudioBalancer.Services;

/// <summary>
/// Persists user settings atomically to %AppData%\WindowsAudioBalancer\settings.json
/// and manages the Windows Startup Run key only when the setting actually changes.
/// </summary>
public sealed class SettingsService
{
    private static readonly string SettingsDirectory = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "WindowsAudioBalancer");

    private static readonly string SettingsFilePath = Path.Combine(SettingsDirectory, "settings.json");

    private const string RunRegistryKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string RunRegistryValueName = "WindowsAudioBalancer";

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true
    };

    private bool? _lastStartupState;

    public AppSettings Load()
    {
        try
        {
            if (File.Exists(SettingsFilePath))
            {
                var json = File.ReadAllText(SettingsFilePath);
                var settings = JsonSerializer.Deserialize<AppSettings>(json, JsonOptions);
                if (settings != null)
                {
                    settings.Normalize();
                    _lastStartupState = settings.RunAtWindowsStartup;
                    return settings;
                }
            }
        }
        catch
        {
            // Fall back to defaults if the JSON file is corrupted or unreadable.
        }

        var defaults = new AppSettings();
        defaults.Normalize();
        return defaults;
    }

    public void Save(AppSettings settings)
    {
        ArgumentNullException.ThrowIfNull(settings);
        settings.Normalize();

        Directory.CreateDirectory(SettingsDirectory);
        var json = JsonSerializer.Serialize(settings, JsonOptions);
        var tempPath = SettingsFilePath + ".tmp";
        File.WriteAllText(tempPath, json);
        File.Move(tempPath, SettingsFilePath, overwrite: true);

        if (_lastStartupState != settings.RunAtWindowsStartup)
        {
            ApplyStartupRegistration(settings.RunAtWindowsStartup);
            _lastStartupState = settings.RunAtWindowsStartup;
        }
    }

    public void SyncStartupRegistration(bool enabled)
    {
        ApplyStartupRegistration(enabled);
        _lastStartupState = enabled;
    }

    private static void ApplyStartupRegistration(bool enabled)
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunRegistryKeyPath, writable: true);
            if (key == null) return;

            if (enabled)
            {
                var exePath = Environment.ProcessPath ?? Path.Combine(AppContext.BaseDirectory, "WindowsAudioBalancer.exe");
                key.SetValue(RunRegistryValueName, $"\"{exePath}\" --minimized");
            }
            else if (key.GetValue(RunRegistryValueName) != null)
            {
                key.DeleteValue(RunRegistryValueName, throwOnMissingValue: false);
            }
        }
        catch
        {
            // Registry errors should not prevent saving JSON settings.
        }
    }
}
