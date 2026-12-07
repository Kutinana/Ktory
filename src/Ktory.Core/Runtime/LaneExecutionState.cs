using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    public sealed partial class LanePresentation
    {
        internal LanePresentation(string sessionId, LaneExecutionState lane, TextPayload? retainedPayload = null)
        {
            LaneId = lane.Id;
            LaneName = lane.Name;
            IsMain = lane.IsMain;
            Token = new PresentationToken(sessionId, retainedPayload?.PresentationId ?? lane.PresentationId);
            Status = lane.Status;
            Payload = retainedPayload ?? lane.Payload;
            Choice = retainedPayload == null ? lane.Choice : null;
            AutoPolicy = lane.AutoPolicy;
            RequiresInput = (retainedPayload == null || retainedPayload.PresentationId == lane.PresentationId) && KtorySequencer.RequiresInteractiveInput(lane);
        }
    }

    public sealed partial class LaneTagDispatch
    {
        internal LaneTagDispatch(string sessionId, LaneExecutionState lane, int line, IReadOnlyList<TagData> tags)
        {
            SessionId = sessionId;
            LaneId = lane.Id;
            LaneName = lane.Name;
            IsMain = lane.IsMain;
            LineNumber = line;
            Tags = tags;
            CurrentPayload = lane.Payload == null ? null : StoryOutput.Snapshot(lane.Payload);
        }
    }

    // Execution state only: world state and real clocks remain with the host.
    internal sealed class LaneExecutionState
    {
        internal string Id = "root";
        internal string Name = "root";
        internal bool IsMain;
        internal LaneExecutionState? PendingTrack;
        internal StepNode? PendingTrackStep;
        internal int PendingTagIndex;
        internal ExecutionStatus Status = ExecutionStatus.Ready;
        internal TextPayload? Payload;
        internal ChoicePayload? Choice;
        internal AutoPolicy? AutoPolicy;
        internal long PresentationId;
        internal readonly Stack<CallFrame> CallStack = new Stack<CallFrame>();
        internal readonly Stack<(LoopContext Loop, CallFrame ResumeFrame, int CallStackDepth)> ActiveLoops =
            new Stack<(LoopContext, CallFrame, int)>();
        internal readonly HashSet<string> FallbackWarnings = new HashSet<string>(System.StringComparer.Ordinal);
        internal KtoryBlock Block;
        internal List<StepNode> Steps;
        internal int StepIndex;
        internal StepNode? Step;
        internal StepNode? PendingClockStep;
        internal ClockAnchor? ClockAnchor;
        internal ClockState? DefaultClock;
        internal ClockState? PendingClock;

        internal LaneExecutionState(KtoryBlock block, List<StepNode>? steps = null)
        {
            Block = block;
            Steps = steps ?? block.Steps;
        }
    }

}
