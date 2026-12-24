using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using NAudio.CoreAudioApi;

namespace WindowsAudioBalancer.Services;

public readonly record struct AudioSnapshot(
    int GlobalVolumePercent,
    int DiscordVolumePercent,
    bool IsDiscordRunning);

/// <summary>
/// Controls two independent audio session groups via WASAPI Core Audio:
/// - "Discord": sessions belonging to processes matching DiscordProcessName
///   (supports comma-separated names and automatically matches official Discord variants
///   such as DiscordPTB / DiscordCanary when set to "Discord").
/// - "Global": all other active audio sessions.
/// Enumerates both default Multimedia and Communications render devices (deduplicated by ID)
/// so users with a separate headset for Discord calls are fully supported.
/// </summary>
public sealed class AudioService : IDisposable
{
    private static readonly int SelfProcessId = Environment.ProcessId;
    private readonly MMDeviceEnumerator _enumerator = new();
    private readonly object _sync = new();
    private string _discordProcessName = "Discord";
    private double _balance;

    public string DiscordProcessName
    {
        get
        {
            lock (_sync) return _discordProcessName;
        }
        set
        {
            lock (_sync)
            {
                _discordProcessName = string.IsNullOrWhiteSpace(value) ? "Discord" : value.Trim();
            }
        }
    }

    /// <summary>Current balance point (-100 to +100). 0 = both groups at 100%.</summary>
    public double CurrentBalance
    {
        get
        {
            lock (_sync) return _balance;
        }
    }

    public static bool MatchesProcessName(string processName, string configuredNames)
    {
        if (string.IsNullOrWhiteSpace(processName))
        {
            return false;
        }

        var patternText = string.IsNullOrWhiteSpace(configuredNames) ? "Discord" : configuredNames;
        var entries = patternText.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        if (entries.Length == 0)
        {
            entries = ["Discord"];
        }

        foreach (var entry in entries)
        {
            if (string.Equals(processName, entry, StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }

            // When targeting the default "Discord", also match official variants without
            // accidentally catching unrelated apps like "BetterDiscordInstaller".
            if (string.Equals(entry, "Discord", StringComparison.OrdinalIgnoreCase)
                && (string.Equals(processName, "DiscordPTB", StringComparison.OrdinalIgnoreCase)
                    || string.Equals(processName, "DiscordCanary", StringComparison.OrdinalIgnoreCase)
                    || string.Equals(processName, "DiscordDevelopment", StringComparison.OrdinalIgnoreCase)))
            {
                return true;
            }
        }

        return false;
    }

    private List<MMDevice> GetTargetRenderDevices()
    {
        var devices = new List<MMDevice>();
        var seenIds = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        foreach (var role in new[] { Role.Multimedia, Role.Communications })
        {
            MMDevice? device = null;
            try
            {
                device = _enumerator.GetDefaultAudioEndpoint(DataFlow.Render, role);
                if (seenIds.Add(device.ID))
                {
                    devices.Add(device);
                    device = null; // Ownership transferred to list.
                }
            }
            catch
            {
                // Device role may be unavailable when no endpoint is connected.
            }
            finally
            {
                device?.Dispose();
            }
        }

        return devices;
    }

    private void WithCategorizedSessions(
        Action<List<AudioSessionControl>, List<AudioSessionControl>> action)
    {
        var discordSessions = new List<AudioSessionControl>();
        var globalSessions = new List<AudioSessionControl>();
        var devices = GetTargetRenderDevices();
        var configuredName = DiscordProcessName;

        try
        {
            foreach (var device in devices)
            {
                try
                {
                    var sessions = device.AudioSessionManager.Sessions;
                    for (var i = 0; i < sessions.Count; i++)
                    {
                        AudioSessionControl? session = null;
                        var ownedByList = false;
                        try
                        {
                            session = sessions[i];
                            var pid = (int)session.GetProcessID;
                            if (pid <= 0 || pid == SelfProcessId)
                            {
                                continue;
                            }

                            using var process = Process.GetProcessById(pid);
                            if (MatchesProcessName(process.ProcessName, configuredName))
                            {
                                discordSessions.Add(session);
                            }
                            else
                            {
                                globalSessions.Add(session);
                            }
                            ownedByList = true;
                        }
                        catch
                        {
                            // Process may have exited between enumeration and inspection.
                        }
                        finally
                        {
                            if (!ownedByList)
                            {
                                session?.Dispose();
                            }
                        }
                    }
                }
                catch
                {
                    // Skip unavailable device session managers cleanly.
                }
            }

            action(globalSessions, discordSessions);
        }
        finally
        {
            foreach (var s in globalSessions)
            {
                try { s.Dispose(); } catch { }
            }
            foreach (var s in discordSessions)
            {
                try { s.Dispose(); } catch { }
            }
            foreach (var d in devices)
            {
                try { d.Dispose(); } catch { }
            }
        }
    }

    private static float GetAverageVolume(List<AudioSessionControl> sessions, float emptyFallback)
    {
        if (sessions.Count == 0)
        {
            return emptyFallback;
        }

        double total = 0;
        var count = 0;
        foreach (var session in sessions)
        {
            try
            {
                total += session.SimpleAudioVolume.Volume;
                count++;
            }
            catch
            {
            }
        }

        return count == 0 ? emptyFallback : (float)(total / count);
    }

    private static void SetVolume(List<AudioSessionControl> sessions, float value)
    {
        value = Math.Clamp(value, 0f, 1f);
        foreach (var session in sessions)
        {
            try
            {
                // Intentionally preserve manual Mute state set by the user in Volume Mixer.
                session.SimpleAudioVolume.Volume = value;
            }
            catch
            {
            }
        }
    }

    private void ApplyBalance()
    {
        double balance;
        lock (_sync) balance = _balance;

        var globalScalar = (float)((100.0 - Math.Max(0, balance)) / 100.0);
        var discordScalar = (float)((100.0 - Math.Max(0, -balance)) / 100.0);

        WithCategorizedSessions((globalSessions, discordSessions) =>
        {
            SetVolume(globalSessions, globalScalar);
            SetVolume(discordSessions, discordScalar);
        });
    }

    public AudioSnapshot GetSnapshot()
    {
        var globalPct = 100;
        var discordPct = 0;
        var discordRunning = false;

        WithCategorizedSessions((globalSessions, discordSessions) =>
        {
            var globalScalar = GetAverageVolume(globalSessions, 1.0f);
            globalPct = (int)Math.Round(Math.Clamp(globalScalar, 0f, 1f) * 100);

            discordRunning = discordSessions.Count > 0;
            if (discordRunning)
            {
                var discordScalar = GetAverageVolume(discordSessions, 0f);
                discordPct = (int)Math.Round(Math.Clamp(discordScalar, 0f, 1f) * 100);
            }
        });

        return new AudioSnapshot(globalPct, discordPct, discordRunning);
    }

    public void ShiftBalanceTowardGlobal(double stepPercent)
    {
        lock (_sync)
        {
            _balance = Math.Clamp(_balance - Math.Abs(stepPercent), -100.0, 100.0);
        }
        ApplyBalance();
    }

    public void ShiftBalanceTowardDiscord(double stepPercent)
    {
        lock (_sync)
        {
            _balance = Math.Clamp(_balance + Math.Abs(stepPercent), -100.0, 100.0);
        }
        ApplyBalance();
    }

    public void ApplyBalancePreset(double balance)
    {
        lock (_sync)
        {
            _balance = double.IsFinite(balance) ? Math.Clamp(balance, -100.0, 100.0) : 0;
        }
        ApplyBalance();
    }

    public void ResetToBalanced()
    {
        lock (_sync)
        {
            _balance = 0;
        }
        ApplyBalance();
    }

    public void Dispose() => _enumerator.Dispose();
}
