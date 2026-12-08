using System;
using System.Collections.Generic;

namespace Ktory.Core.Ast
{
    public class TextStep : StepNode
    {
        public KtoryBlock? Section { get; internal set; }

        /// <summary>
        /// Speaker name or identifier. Null/empty represents anonymous narration.
        /// </summary>
        public string? Speaker { get; set; }

        /// <summary>Inline segments for a speaker name written directly on this line.</summary>
        public IReadOnlyList<TextSegment>? SpeakerSegments { get; set; }

        /// <summary>
        /// Localized text variants mapped by locale code (e.g. "zh", "en", "ja").
        /// Inline modifiers are carried separately by TextVariantSegments.
        /// </summary>
        public Dictionary<string, string> TextVariants { get; set; } = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);

        /// <summary>Inline segments for variants with literal text or modifiers.</summary>
        public Dictionary<string, IReadOnlyList<TextSegment>> TextVariantSegments { get; } = new Dictionary<string, IReadOnlyList<TextSegment>>(StringComparer.OrdinalIgnoreCase);

        public bool IsNarration => string.IsNullOrWhiteSpace(Speaker);

        public string GetText(string? requestedLocale, string? defaultLocale, out string? actualLocale)
            => GetText(requestedLocale, defaultLocale, out actualLocale, out _, out _);

        internal string GetText(string? requestedLocale, string? defaultLocale, out string? actualLocale, out bool usedAvailableFallback)
            => GetText(requestedLocale, defaultLocale, out actualLocale, out usedAvailableFallback, out _);

        internal string GetText(string? requestedLocale, string? defaultLocale, out string? actualLocale, out bool usedAvailableFallback, out bool usedUnlocalizedLiteral)
            => LocalizedValueSelector.Select(TextVariants, requestedLocale, defaultLocale, out actualLocale, out usedAvailableFallback, out usedUnlocalizedLiteral);

        public override string ToString()
        {
            var sp = IsNarration ? ":" : $"{Speaker}:";
            return $"{sp} ({TextVariants.Count} variants) [{Tags.Count} tags]";
        }
    }
}
