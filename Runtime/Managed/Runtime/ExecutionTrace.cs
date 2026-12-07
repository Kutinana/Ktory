using System;
using System.Collections.Generic;

namespace Ktory.Core.Runtime
{
    [Flags]
    public enum ExecutionTraceKind
    {
        Node = 1, Tag = 2, Choice = 4, Call = 8, Return = 16,
        Jump = 32, End = 64, Error = 128, Warning = 256, InputIgnored = 512,
        All = Node | Tag | Choice | Call | Return | Jump | End | Error | Warning | InputIgnored
    }

    /// <summary>A diagnostic record. Tag entries describe dispatch attempts.</summary>
    public sealed class ExecutionTrace
    {
        public ExecutionTraceKind Kind { get; }
        public string Block { get; }
        public int LineNumber { get; }
        public string Message { get; }
        public string LaneId { get; }
        public string LaneName { get; }

        public ExecutionTrace(ExecutionTraceKind kind, string block, int lineNumber, string message, string laneId = "root", string laneName = "root")
        {
            Kind = kind;
            Block = block;
            LineNumber = lineNumber;
            Message = message;
            LaneId = laneId;
            LaneName = laneName;
        }
    }

    public sealed partial class CallFrameInfo
    {
        public string Block { get; internal set; } = null!;
        public int ResumeLine { get; internal set; }
        public CallFrameType Type { get; internal set; }
        public bool ReturnsToContainer { get; internal set; }

        internal CallFrameInfo() { }

    }

    public sealed partial class LoopInfo
    {
        public string Block { get; internal set; } = null!;
        public int LineNumber { get; internal set; }
        public int Iteration { get; internal set; }
        public int Limit { get; internal set; }

        internal LoopInfo() { }

    }
}
