using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Net.Http;
using System.Reflection;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace WindowsAudioBalancer.Services;

public sealed record ReleaseAssetInfo(string Name, string DownloadUrl, long Size);

public sealed record UpdateCheckResult(
    bool IsSuccess,
    bool IsUpdateAvailable,
    Version CurrentVersion,
    Version? LatestVersion,
    string? LatestTag,
    string ReleaseUrl,
    ReleaseAssetInfo? Asset,
    string? ErrorMessage);

/// <summary>
/// Checks GitHub Releases for newer versions and performs safe in-place updates
/// for the single-file executable by staging the download and applying it via a
/// helper script after the current process exits.
/// </summary>
public sealed class UpdateService
{
    public const string RepoOwner = "vvwaleed777";
    public const string RepoName = "Mixer-discord-apps-";
    public const string ReleasesPageUrl = $"https://github.com/{RepoOwner}/{RepoName}/releases";
    private const string LatestReleaseApiUrl = $"https://api.github.com/repos/{RepoOwner}/{RepoName}/releases/latest";

    private static readonly HttpClient Http = CreateHttpClient();

    private static HttpClient CreateHttpClient()
    {
        var client = new HttpClient { Timeout = TimeSpan.FromSeconds(15) };
        client.DefaultRequestHeaders.UserAgent.ParseAdd($"WindowsAudioBalancer/{GetCurrentVersionText()}");
        client.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
        return client;
    }

    public static Version GetCurrentVersion()
    {
        var version = Assembly.GetExecutingAssembly().GetName().Version;
        return version == null
            ? new Version(1, 1, 0)
            : new Version(
                Math.Max(0, version.Major),
                Math.Max(0, version.Minor),
                Math.Max(0, version.Build));
    }

    public static string GetCurrentVersionText()
    {
        var v = GetCurrentVersion();
        return $"{v.Major}.{v.Minor}.{v.Build}";
    }

    public static Version? TryParseVersion(string? tagOrVersion)
    {
        if (string.IsNullOrWhiteSpace(tagOrVersion)) return null;

        var trimmed = tagOrVersion.Trim();
        if (trimmed.StartsWith('v') || trimmed.StartsWith('V'))
        {
            trimmed = trimmed[1..];
        }

        // Strip pre-release suffix if present (e.g. 1.2.0-beta.1).
        var dashIdx = trimmed.IndexOf('-');
        if (dashIdx > 0)
        {
            trimmed = trimmed[..dashIdx];
        }

        if (!Version.TryParse(trimmed, out var parsed))
        {
            return null;
        }

        return new Version(
            Math.Max(0, parsed.Major),
            Math.Max(0, parsed.Minor),
            Math.Max(0, parsed.Build));
    }

    public static ReleaseAssetInfo? SelectBestAsset(JsonElement assetsElement)
    {
        if (assetsElement.ValueKind != JsonValueKind.Array) return null;

        ReleaseAssetInfo? bestExe = null;
        ReleaseAssetInfo? bestZip = null;

        foreach (var item in assetsElement.EnumerateArray())
        {
            var name = item.TryGetProperty("name", out var n) ? n.GetString() : null;
            var url = item.TryGetProperty("browser_download_url", out var u) ? u.GetString() : null;
            var size = item.TryGetProperty("size", out var s) && s.TryGetInt64(out var sz) ? sz : 0;

            if (string.IsNullOrWhiteSpace(name) || string.IsNullOrWhiteSpace(url)) continue;

            if (name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
            {
                bestExe ??= new ReleaseAssetInfo(name, url, size);
            }
            else if (name.EndsWith(".zip", StringComparison.OrdinalIgnoreCase))
            {
                bestZip ??= new ReleaseAssetInfo(name, url, size);
            }
        }

        return bestExe ?? bestZip;
    }

    public async Task<UpdateCheckResult> CheckForUpdatesAsync(CancellationToken ct = default)
    {
        var current = GetCurrentVersion();

        try
        {
            using var response = await Http.GetAsync(LatestReleaseApiUrl, ct).ConfigureAwait(false);
            if (!response.IsSuccessStatusCode)
            {
                return new UpdateCheckResult(
                    IsSuccess: false,
                    IsUpdateAvailable: false,
                    CurrentVersion: current,
                    LatestVersion: null,
                    LatestTag: null,
                    ReleaseUrl: ReleasesPageUrl,
                    Asset: null,
                    ErrorMessage: $"HTTP {(int)response.StatusCode}");
            }

            await using var stream = await response.Content.ReadAsStreamAsync(ct).ConfigureAwait(false);
            using var doc = await JsonDocument.ParseAsync(stream, cancellationToken: ct).ConfigureAwait(false);
            var root = doc.RootElement;

            var tag = root.TryGetProperty("tag_name", out var tagEl) ? tagEl.GetString() : null;
            var htmlUrl = root.TryGetProperty("html_url", out var urlEl) && !string.IsNullOrWhiteSpace(urlEl.GetString())
                ? urlEl.GetString()!
                : ReleasesPageUrl;

            var latest = TryParseVersion(tag);
            var asset = root.TryGetProperty("assets", out var assetsEl)
                ? SelectBestAsset(assetsEl)
                : null;

            if (latest == null)
            {
                return new UpdateCheckResult(
                    IsSuccess: true,
                    IsUpdateAvailable: false,
                    CurrentVersion: current,
                    LatestVersion: null,
                    LatestTag: tag,
                    ReleaseUrl: htmlUrl,
                    Asset: asset,
                    ErrorMessage: null);
            }

            return new UpdateCheckResult(
                IsSuccess: true,
                IsUpdateAvailable: latest > current,
                CurrentVersion: current,
                LatestVersion: latest,
                LatestTag: tag,
                ReleaseUrl: htmlUrl,
                Asset: asset,
                ErrorMessage: null);
        }
        catch (Exception ex)
        {
            return new UpdateCheckResult(
                IsSuccess: false,
                IsUpdateAvailable: false,
                CurrentVersion: current,
                LatestVersion: null,
                LatestTag: null,
                ReleaseUrl: ReleasesPageUrl,
                Asset: null,
                ErrorMessage: ex.Message);
        }
    }

    public async Task<(bool Started, string? ErrorMessage)> DownloadAndApplyUpdateAsync(
        UpdateCheckResult update,
        IProgress<int>? progress = null,
        CancellationToken ct = default)
    {
        if (update.Asset == null)
        {
            OpenUrl(update.ReleaseUrl);
            return (false, "No downloadable asset found; opened releases page.");
        }

        var currentExe = Environment.ProcessPath;
        if (string.IsNullOrWhiteSpace(currentExe)
            || !currentExe.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)
            || currentExe.EndsWith("dotnet.exe", StringComparison.OrdinalIgnoreCase))
        {
            OpenUrl(update.ReleaseUrl);
            return (false, "Not running as a packaged executable; opened releases page.");
        }

        var tempDir = Path.Combine(Path.GetTempPath(), $"WindowsAudioBalancer-update-{Guid.NewGuid():N}");
        Directory.CreateDirectory(tempDir);

        try
        {
            var downloadedPath = Path.Combine(tempDir, update.Asset.Name);
            using (var response = await Http.GetAsync(update.Asset.DownloadUrl, HttpCompletionOption.ResponseHeadersRead, ct).ConfigureAwait(false))
            {
                response.EnsureSuccessStatusCode();
                var totalBytes = response.Content.Headers.ContentLength ?? update.Asset.Size;

                await using var netStream = await response.Content.ReadAsStreamAsync(ct).ConfigureAwait(false);
                await using var fileStream = new FileStream(downloadedPath, FileMode.Create, FileAccess.Write, FileShare.None, 81920, true);

                var buffer = new byte[81920];
                long readTotal = 0;
                int lastPercent = -1;
                int bytesRead;

                while ((bytesRead = await netStream.ReadAsync(buffer, ct).ConfigureAwait(false)) > 0)
                {
                    await fileStream.WriteAsync(buffer.AsMemory(0, bytesRead), ct).ConfigureAwait(false);
                    readTotal += bytesRead;
                    if (totalBytes > 0)
                    {
                        var percent = (int)Math.Clamp(readTotal * 100 / totalBytes, 0, 100);
                        if (percent != lastPercent)
                        {
                            lastPercent = percent;
                            progress?.Report(percent);
                        }
                    }
                }
            }

            string newExePath;
            if (downloadedPath.EndsWith(".zip", StringComparison.OrdinalIgnoreCase))
            {
                var extractDir = Path.Combine(tempDir, "extracted");
                ZipFile.ExtractToDirectory(downloadedPath, extractDir, overwriteFiles: true);
                var exeCandidate = Directory.GetFiles(extractDir, "*.exe", SearchOption.AllDirectories)
                    .OrderByDescending(f => Path.GetFileName(f).Equals("WindowsAudioBalancer.exe", StringComparison.OrdinalIgnoreCase))
                    .FirstOrDefault();

                if (exeCandidate == null)
                {
                    throw new InvalidOperationException("Downloaded archive does not contain an executable.");
                }
                newExePath = exeCandidate;
            }
            else
            {
                newExePath = downloadedPath;
            }

            if (!IsValidPeExecutable(newExePath))
            {
                throw new InvalidOperationException("Downloaded file is not a valid Windows executable.");
            }

            var scriptPath = Path.Combine(tempDir, "apply_update.cmd");
            var pid = Environment.ProcessId;
            var script =
                $"""
                @echo off
                setlocal
                set "PID={pid}"
                set "SRC={newExePath}"
                set "DST={currentExe}"
                set "TMPDIR={tempDir}"
                :waitloop
                tasklist /FI "PID eq %PID%" 2>NUL | find /I "%PID%" >NUL
                if not errorlevel 1 (
                    timeout /t 1 /nobreak >NUL
                    goto waitloop
                )
                set /a TRIES=0
                :copyloop
                copy /Y "%SRC%" "%DST%" >NUL 2>&1
                if errorlevel 1 (
                    set /a TRIES+=1
                    if %TRIES% GEQ 10 goto failed
                    timeout /t 1 /nobreak >NUL
                    goto copyloop
                )
                start "" "%DST%"
                :failed
                rmdir /S /Q "%TMPDIR%" >NUL 2>&1
                exit /b 0
                """;
            File.WriteAllText(scriptPath, script);

            Process.Start(new ProcessStartInfo
            {
                FileName = "cmd.exe",
                Arguments = $"/C \"{scriptPath}\"",
                UseShellExecute = false,
                CreateNoWindow = true,
                WindowStyle = ProcessWindowStyle.Hidden
            });

            return (true, null);
        }
        catch (Exception ex)
        {
            try { Directory.Delete(tempDir, recursive: true); } catch { }
            return (false, ex.Message);
        }
    }

    private static bool IsValidPeExecutable(string path)
    {
        var info = new FileInfo(path);
        if (!info.Exists || info.Length < 1024) return false;

        using var fs = File.OpenRead(path);
        var header = new byte[2];
        return fs.Read(header, 0, 2) == 2 && header[0] == 'M' && header[1] == 'Z';
    }

    public static void OpenUrl(string url)
    {
        try
        {
            Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
        }
        catch
        {
        }
    }
}
