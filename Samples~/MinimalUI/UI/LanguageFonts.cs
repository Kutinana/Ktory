using System;
using Ktory.Core.Runtime;
using TMPro;
using UnityEngine;

namespace Ktory.Unity.MinimalUI
{
    public sealed class LanguageFonts : MonoBehaviour
    {
        [Serializable]
        public sealed class Entry
        {
            public string prefix = "";
            public TMP_FontAsset regular;
            public TMP_FontAsset semiBold;
        }

        public Entry[] entries = Array.Empty<Entry>();

        /// <summary>Glyph forms follow the language actually shown, including fallbacks.</summary>
        public static string LanguageOf(ResolvedLocalizedValue value) => value?.ActualLanguage ?? value?.RequestedLanguage;

        public void Apply(TMP_Text text, string language, bool semiBold = false)
        {
            TMP_FontAsset fallback = null;
            foreach (var entry in entries)
            {
                var font = semiBold ? entry.semiBold : entry.regular;
                if (font == null) continue;
                if (string.IsNullOrEmpty(entry.prefix)) fallback = font;
                else if (language != null && language.StartsWith(entry.prefix, StringComparison.OrdinalIgnoreCase))
                {
                    if (text.font != font) text.font = font;
                    return;
                }
            }
            if (fallback != null && text.font != fallback) text.font = fallback;
        }
    }
}
