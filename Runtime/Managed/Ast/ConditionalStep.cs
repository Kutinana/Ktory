using System.Collections.Generic;

namespace Ktory.Core.Ast
{
    public class ConditionalStep : StepNode
    {
        public List<ConditionalBranch> Branches { get; } = new List<ConditionalBranch>();
    }

    public class ConditionalBranch
    {
        /// <summary>Host expression, or null for an else branch.</summary>
        public string? Expression { get; set; }
        public int LineNumber { get; set; }
        public int ColumnNumber { get; set; } = 1;
        public List<TagData> Tags { get; } = new List<TagData>();
        public List<StepNode> Steps { get; } = new List<StepNode>();
        /// <summary>Half-open range in the containing choice's options, when this is a choice branch.</summary>
        public (int Start, int End)? ChoiceRange { get; set; }
    }
}
