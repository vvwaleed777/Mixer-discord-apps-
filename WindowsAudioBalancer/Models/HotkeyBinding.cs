using System.Windows.Input;

namespace WindowsAudioBalancer.Models;

/// <summary>
/// يمثل اختصار لوحة مفاتيح واحد (مفتاح رئيسي + مفاتيح تعديل اختيارية مثل Ctrl/Alt/Shift).
/// يُخزَّن بصيغة قابلة للتسلسل (JSON) وقابلة للتحويل إلى أكواد Win32 الافتراضية.
/// </summary>
public class HotkeyBinding
{
    /// <summary>المفتاح الرئيسي (مثال: PageUp) بصيغة System.Windows.Input.Key</summary>
    public Key Key { get; set; }

    public bool Ctrl { get; set; }
    public bool Alt { get; set; }
    public bool Shift { get; set; }
    public bool Win { get; set; }

    public HotkeyBinding() { }

    public HotkeyBinding(Key key, bool ctrl = false, bool alt = false, bool shift = false, bool win = false)
    {
        Key = key;
        Ctrl = ctrl;
        Alt = alt;
        Shift = shift;
        Win = win;
    }

    /// <summary>عرض نصي مبسّط للاختصار، مثال: "Ctrl + Page Up"</summary>
    public override string ToString()
    {
        var parts = new System.Collections.Generic.List<string>();
        if (Ctrl) parts.Add("Ctrl");
        if (Alt) parts.Add("Alt");
        if (Shift) parts.Add("Shift");
        if (Win) parts.Add("Win");
        parts.Add(KeyToDisplayName(Key));
        return string.Join(" + ", parts);
    }

    private static string KeyToDisplayName(Key key) => key switch
    {
        Key.PageUp => "Page Up",
        Key.PageDown => "Page Down",
        _ => key.ToString()
    };

    /// <summary>يقارن بين مفتاحين تم ضغطهما فعليًا وبين هذا الاختصار المُعرَّف.</summary>
    public bool Matches(Key pressedKey, bool ctrl, bool alt, bool shift, bool win)
    {
        return pressedKey == Key
            && ctrl == Ctrl
            && alt == Alt
            && shift == Shift
            && win == Win;
    }

    public HotkeyBinding Clone() => new(Key, Ctrl, Alt, Shift, Win);
}
