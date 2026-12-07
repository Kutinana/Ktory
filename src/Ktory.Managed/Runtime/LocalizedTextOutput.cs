using System;
using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    /// <summary>A resolved value with the requested and actual language kept distinct.</summary>
    public sealed class ResolvedLocalizedValue
    {
        public string Content { get; set; } = string.Empty;
        /// <summary>When present, render literal pieces as text and other pieces as rich text. Content is their concatenation.</summary>
        public IReadOnlyList<TextSegment>? Segments { get; set; }
        public string? RequestedLanguage { get; set; }
        public string? ActualLanguage { get; set; }

        internal static bool SameDisplay(ResolvedLocalizedValue? first, ResolvedLocalizedValue? second)
        {
            if (ReferenceEquals(first, second)) return true;
            if (first == null || second == null || first.Content != second.Content ||
                !string.Equals(first.ActualLanguage, second.ActualLanguage, StringComparison.OrdinalIgnoreCase))
                return false;

            var a = first.Segments;
            var b = second.Segments;
            if (ReferenceEquals(a, b)) return true;
            if (a == null || b == null || a.Count != b.Count) return false;
            for (int i = 0; i < a.Count; i++)
                if (a[i].Content != b[i].Content || a[i].IsLiteral != b[i].IsLiteral) return false;
            return true;
        }
    }

    /// <summary>
    /// Independent language results for one field. Layout and visibility belong to the renderer.
    /// </summary>
    public sealed class LocalizedTextOutput
    {
        public ResolvedLocalizedValue Primary { get; set; } = new ResolvedLocalizedValue();
        public ResolvedLocalizedValue? Secondary { get; set; }

        internal static LanguageRefreshChange GetChange(LocalizedTextOutput? previous, LocalizedTextOutput? current)
        {
            if (!ResolvedLocalizedValue.SameDisplay(previous?.Primary, current?.Primary))
                return LanguageRefreshChange.PrimaryChanged;
            return ResolvedLocalizedValue.SameDisplay(previous?.Secondary, current?.Secondary)
                ? LanguageRefreshChange.Unchanged
                : LanguageRefreshChange.SecondaryOnly;
        }
    }
}
