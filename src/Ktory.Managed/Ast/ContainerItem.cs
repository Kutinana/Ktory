using System;
using System.Collections.Generic;

namespace Ktory.Core.Ast
{
    public class ContainerItem
    {
        public KtoryBlock? Section { get; internal set; }

        public string Id { get; set; } = Guid.NewGuid().ToString("N");
        public int LineNumber { get; set; }
        
        /// <summary>
        /// '*' for single-use item (consumed in session history); '+' for persistent repeatable item.
        /// </summary>
        public char Marker { get; set; } = '*';

        /// <summary>
        /// Display text variants mapped by locale code (e.g. "zh", "en").
        /// </summary>
        public Dictionary<string, string> LabelVariants { get; set; } = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);

        public Dictionary<string, IReadOnlyList<TextSegment>> LabelVariantSegments { get; } = new Dictionary<string, IReadOnlyList<TextSegment>>(StringComparer.OrdinalIgnoreCase);

        /// <summary>
        /// Guard condition expression from ? {expr}
        /// </summary>
        public string? GuardCondition { get; set; }
        internal int GuardColumn { get; set; } = 1;
        internal string? GuardExpressionSource { get; set; }

        /// <summary>
        /// Tags dispatched immediately upon selection.
        /// </summary>
        public List<TagData> Tags { get; set; } = new List<TagData>();

        /// <summary>
        /// Explicit jump or call target if specified (-> Label or => Label or -> break).
        /// </summary>
        public ControlFlowStep? TargetJump { get; set; }

        /// <summary>
        /// Inline steps executed when selected (Case C inline convergence).
        /// </summary>
        public List<StepNode> InlineSteps { get; set; } = new List<StepNode>();

        public bool IsOneTime => Marker == '*';

        public string GetLabel(string? requestedLocale, string? defaultLocale)
            => GetLabel(requestedLocale, defaultLocale, out _);

        public string GetLabel(string? requestedLocale, string? defaultLocale, out string? actualLocale)
            => GetLabel(requestedLocale, defaultLocale, out actualLocale, out _, out _);

        internal string GetLabel(string? requestedLocale, string? defaultLocale, out string? actualLocale, out bool usedAvailableFallback)
            => GetLabel(requestedLocale, defaultLocale, out actualLocale, out usedAvailableFallback, out _);

        internal string GetLabel(string? requestedLocale, string? defaultLocale, out string? actualLocale, out bool usedAvailableFallback, out bool usedUnlocalizedLiteral)
            => LocalizedValueSelector.Select(LabelVariants, requestedLocale, defaultLocale, out actualLocale, out usedAvailableFallback, out usedUnlocalizedLiteral);

        public override string ToString()
        {
            return $"{Marker} [{GetLabel("zh", "zh")}] [Tags: {Tags.Count}] [Inline: {InlineSteps.Count}]";
        }
    }
}
