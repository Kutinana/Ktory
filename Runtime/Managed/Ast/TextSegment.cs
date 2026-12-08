namespace Ktory.Core.Ast
{
    public enum TextSegmentKind { Text, Tag, EndTag }

    /// <summary>A piece of display text or an inline modifier.</summary>
    public sealed class TextSegment
    {
        private string _name = string.Empty;

        public TextSegmentKind Kind { get; set; }
        public string Content { get; set; } = string.Empty;
        /// <summary>Literal text must be displayed without interpreting markup.</summary>
        public bool IsLiteral { get; set; }
        /// <summary>Arguments for an opening or single-point modifier.</summary>
        public TagData? Tag { get; set; }
        /// <summary>Canonical modifier name, including on closing segments.</summary>
        public string Name { get => Tag?.Name ?? _name; set => _name = value; }

        internal bool SameDisplay(TextSegment other)
        {
            if (Kind != other.Kind) return false;
            if (Kind == TextSegmentKind.Text)
                return Content == other.Content && IsLiteral == other.IsLiteral;
            if (Name != other.Name) return false;
            if (Kind == TextSegmentKind.EndTag || ReferenceEquals(Tag, other.Tag)) return true;
            if (Tag == null || other.Tag == null ||
                Tag.PositionalArgs.Count != other.Tag.PositionalArgs.Count ||
                Tag.NamedArgs.Count != other.Tag.NamedArgs.Count) return false;
            for (int i = 0; i < Tag.PositionalArgs.Count; i++)
                if (!Equals(Tag.PositionalArgs[i], other.Tag.PositionalArgs[i])) return false;
            foreach (var pair in Tag.NamedArgs)
                if (!other.Tag.NamedArgs.TryGetValue(pair.Key, out var argument) || !Equals(pair.Value, argument))
                    return false;
            return true;
        }
    }
}
