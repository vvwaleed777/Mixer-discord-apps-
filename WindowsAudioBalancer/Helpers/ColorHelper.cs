using System;
using System.Windows.Media;

namespace WindowsAudioBalancer.Helpers;

public static class ColorHelper
{
    public static Color? TryParse(string? value)
    {
        var text = value?.Trim();
        if (string.IsNullOrEmpty(text))
        {
            return null;
        }

        if (!text.StartsWith('#') && (text.Length == 3 || text.Length == 6 || text.Length == 8))
        {
            text = $"#{text}";
        }

        if (text.StartsWith('#') && text.Length == 4)
        {
            text = $"#FF{text[1]}{text[1]}{text[2]}{text[2]}{text[3]}{text[3]}";
        }
        else if (text.StartsWith('#') && text.Length == 7)
        {
            text = $"#FF{text[1..]}";
        }

        try
        {
            if (ColorConverter.ConvertFromString(text) is Color color)
            {
                return color;
            }
        }
        catch (FormatException)
        {
        }

        return null;
    }

    public static Color ParseOrDefault(string? value, Color fallback) =>
        TryParse(value) ?? fallback;

    public static string ToHex(Color color) =>
        $"#{color.A:X2}{color.R:X2}{color.G:X2}{color.B:X2}";
}
