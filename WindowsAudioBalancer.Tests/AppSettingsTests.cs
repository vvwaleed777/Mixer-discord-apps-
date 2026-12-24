using WindowsAudioBalancer.Models;
using Xunit;

namespace WindowsAudioBalancer.Tests;

public class AppSettingsTests
{
    [Theory]
    [InlineData(2)]
    [InlineData(5)]
    [InlineData(10)]
    [InlineData(20)]
    public void StepSizePercent_AcceptsAllowedValues(double value)
    {
        var settings = new AppSettings { StepSizePercent = value };
        Assert.Equal(value, settings.StepSizePercent);
    }

    [Fact]
    public void StepSizePercent_FallsBackToTenPercent_WhenValueNotAllowed()
    {
        var settings = new AppSettings { StepSizePercent = 7 };
        Assert.Equal(10, settings.StepSizePercent);
    }

    [Fact]
    public void Clone_CreatesDeepCopyOfHotkeys()
    {
        var original = new AppSettings();
        var clone = original.Clone();

        clone.IncreaseGlobalHotkey.Ctrl = true;

        Assert.False(original.IncreaseGlobalHotkey.Ctrl);
        Assert.True(clone.IncreaseGlobalHotkey.Ctrl);
    }

    [Fact]
    public void DiscordProcessName_DefaultsToDiscord()
    {
        var settings = new AppSettings();
        Assert.Equal("Discord", settings.DiscordProcessName);
    }
}
