using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using Ktory.Core.Common;

namespace Ktory.Core.Runtime
{
    public sealed class ClockResetRequest
    {
        public string SessionId { get; }
        public string SourceName { get; }
        public long ClockId { get; }
        public int LineNumber { get; }

        internal ClockResetRequest(string sessionId, string sourceName, long clockId, int line)
        {
            SessionId = sessionId;
            SourceName = sourceName;
            ClockId = clockId;
            LineNumber = line;
        }
    }

    public sealed partial class ClockSnapshot
    {
        public long ClockId { get; internal set; }
        public string? Name { get; internal set; }
        public string? SourceName { get; internal set; }
        public string OwnerLaneId { get; internal set; } = null!;
        public bool IsExternal { get; internal set; }
        public double? Position { get; internal set; }
        public double DeclaredAtElapsedSeconds { get; internal set; }
        public int LineNumber { get; internal set; }
        internal ClockSnapshot() { }

    }

    public sealed partial class LaneClockGate
    {
        public string LaneId { get; internal set; } = null!;
        public string LaneName { get; internal set; } = null!;
        public PresentationToken Token { get; internal set; }
        public string? ClockName { get; internal set; }
        public long ClockId { get; internal set; }
        public string? SourceName { get; internal set; }
        public double? ClockPosition { get; internal set; }
        public double Position { get; internal set; }
        public int LineNumber { get; internal set; }
        internal LaneClockGate() { }

    }
}
