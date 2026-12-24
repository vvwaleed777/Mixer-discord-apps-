using System.Windows.Input;
using WindowsAudioBalancer.Models;
using Xunit;

namespace WindowsAudioBalancer.Tests;

public class HotkeyBindingTests
{
    [Fact]
    public void Matches_ReturnsTrue_WhenKeyAndModifiersAreIdentical()
    {
        var binding = new HotkeyBinding(Key.PageUp, ctrl: true);

        Assert.True(binding.Matches(Key.PageUp, ctrl: true, alt: false, shift: false, win: false));
    }

    [Fact]
    public void Matches_ReturnsFalse_WhenModifiersDiffer()
    {
        var binding = new HotkeyBinding(Key.PageUp, ctrl: true);

        Assert.False(binding.Matches(Key.PageUp, ctrl: false, alt: false, shift: false, win: false));
    }

    [Fact]
    public void Matches_ReturnsFalse_WhenKeyDiffers()
    {
        var binding = new HotkeyBinding(Key.PageUp);

        Assert.False(binding.Matches(Key.PageDown, ctrl: false, alt: false, shift: false, win: false));
    }

    [Fact]
    public void ToString_IncludesModifiersAndKeyName()
    {
        var binding = new HotkeyBinding(Key.PageDown, ctrl: true, shift: true);

        Assert.Equal("Ctrl + Shift + Page Down", binding.ToString());
    }

    [Fact]
    public void Clone_ProducesEqualButIndependentInstance()
    {
        var original = new HotkeyBinding(Key.PageUp, ctrl: true);
        var clone = original.Clone();

        clone.Ctrl = false;

        Assert.True(original.Ctrl);
        Assert.False(clone.Ctrl);
        Assert.Equal(original.Key, clone.Key);
    }
}
