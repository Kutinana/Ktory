using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    /// <summary>An active output and its execution context. Reading it never dispatches tags.</summary>
    public sealed partial class LanePresentation
    {
        public string LaneId { get; internal set; } = null!;
        public string LaneName { get; internal set; } = null!;
        public bool IsMain { get; internal set; }
        public PresentationToken Token { get; internal set; }
        public ExecutionStatus Status { get; internal set; }
        public TextPayload? Payload { get; internal set; }
        public ChoicePayload? Choice { get; internal set; }
        public AutoPolicyData? AutoPolicy { get; internal set; }
        public bool RequiresInput { get; internal set; }

        internal LanePresentation() { }

    }

    /// <summary>A tag dispatch with its origin, not evidence of successful host execution.</summary>
    public sealed partial class LaneTagDispatch
    {
        public string SessionId { get; internal set; } = null!;
        public string LaneId { get; internal set; } = null!;
        public string LaneName { get; internal set; } = null!;
        public bool IsMain { get; internal set; }
        public int LineNumber { get; internal set; }
        public IReadOnlyList<TagData> Tags { get; internal set; } = null!;
        public TextPayload? CurrentPayload { get; internal set; }
        internal LaneTagDispatch() { }

    }
}
