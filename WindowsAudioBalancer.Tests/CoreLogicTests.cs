using System.Windows.Media;
using WindowsAudioBalancer.Helpers;
using WindowsAudioBalancer.Models;
using WindowsAudioBalancer.Services;
using Xunit;

namespace WindowsAudioBalancer.Tests;

public class CoreLogicTests
{
    [Theory]
    [InlineData("Discord", "Discord", true)]
    [InlineData("discord", "Discord", true)]
    [InlineData("DiscordPTB", "Discord", true)]
    [InlineData("DiscordCanary", "Discord", true)]
    [InlineData("DiscordDevelopment", "Discord", true)]
    [InlineData("BetterDiscordInstaller", "Discord", false)]
    [InlineData("chrome", "Discord", false)]
    [InlineData("Teams", "Discord, Teams", true)]
    [InlineData("Spotify", "Discord, Teams", false)]
    public void MatchesProcessName_HandlesExactVariantsAndLists(string processName, string pattern, bool expected)
    {
        Assert.Equal(expected, AudioService.MatchesProcessName(processName, pattern));
    }

    [Theory]
    [InlineData("#34C759", 255, 52, 199, 89)]
    [InlineData("34C759", 255, 52, 199, 89)]
    [InlineData("#F00", 255, 255, 0, 0)]
    [InlineData("#805865F2", 128, 88, 101, 242)]
    public void ColorHelper_TryParse_AcceptsValidHexFormats(string input, byte a, byte r, byte g, byte b)
    {
        var color = ColorHelper.TryParse(input);
        Assert.NotNull(color);
        Assert.Equal(Color.FromArgb(a, r, g, b), color.Value);
    }

    [Theory]
    [InlineData("")]
    [InlineData("not-a-color")]
    [InlineData("#12345")]
    public void ColorHelper_TryParse_ReturnsNullForInvalidInput(string input)
    {
        Assert.Null(ColorHelper.TryParse(input));
    }

    [Fact]
    public void AppSettings_Normalize_ClampsInvalidValues()
    {
        var settings = new AppSettings
        {
            LastBalance = 500,
            OverlayPosition = "Bottom",
            WindowWidth = 200,
            WindowHeight = 100,
            OverlayScreenIndex = -5,
            DiscordProcessName = "   "
        };

        settings.Normalize();

        Assert.Equal(100, settings.LastBalance);
        Assert.Equal("Top", settings.OverlayPosition);
        Assert.Equal(900, settings.WindowWidth);
        Assert.Equal(760, settings.WindowHeight);
        Assert.Equal(-1, settings.OverlayScreenIndex);
        Assert.Equal("Discord", settings.DiscordProcessName);
    }

    [Theory]
    [InlineData("v1.2.3", 1, 2, 3)]
    [InlineData("V2.0.1-beta.1", 2, 0, 1)]
    [InlineData("1.5.0", 1, 5, 0)]
    public void UpdateService_TryParseVersion_ParsesValidTags(string tag, int major, int minor, int build)
    {
        var parsed = UpdateService.TryParseVersion(tag);
        Assert.NotNull(parsed);
        Assert.Equal(new System.Version(major, minor, build), parsed);
    }

    [Theory]
    [InlineData("")]
    [InlineData("Discord")]
    [InlineData("latest")]
    public void UpdateService_TryParseVersion_ReturnsNullForNonSemverTags(string tag)
    {
        Assert.Null(UpdateService.TryParseVersion(tag));
    }

    [Fact]
    public void UpdateService_SelectBestAsset_PrefersExeOverZip()
    {
        using var doc = System.Text.Json.JsonDocument.Parse("""
            [
              { "name": "AudioSplitter-By.waleed.zip", "browser_download_url": "https://example.com/app.zip", "size": 100 },
              { "name": "WindowsAudioBalancer.exe", "browser_download_url": "https://example.com/app.exe", "size": 200 }
            ]
            """);

        var asset = UpdateService.SelectBestAsset(doc.RootElement);
        Assert.NotNull(asset);
        Assert.Equal("WindowsAudioBalancer.exe", asset!.Name);
    }
}
