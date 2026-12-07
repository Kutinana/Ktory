using System;
using System.Collections.Generic;

namespace Ktory.Core.Runtime
{
    public sealed partial class CallFrameInfo
    {
        internal CallFrameInfo(CallFrame frame)
        {
            Block = frame.Block.Label;
            Type = frame.FrameType;
            ReturnsToContainer = frame.ReturnToContainer;
            ResumeLine = frame.ReturnToContainer ? frame.SourceContainer?.LineNumber ?? 0
                : frame.StepIndex < frame.Steps.Count ? frame.Steps[frame.StepIndex].LineNumber : 0;
        }
    }

    public sealed partial class LoopInfo
    {
        internal LoopInfo(string block, LoopContext loop)
        {
            Block = block;
            LineNumber = loop.TargetNode.LineNumber;
            Iteration = loop.IterationCount;
            Limit = loop.MaxIterations;
        }
    }

    public partial class KtorySequencer
    {
        public string CurrentBlockLabel => _currentBlock.Label;
        public int CurrentLineNumber => _currentStep?.LineNumber ?? 0;
        public string CurrentNodeType => _currentStep?.GetType().Name ?? "None";

        public IReadOnlyList<CallFrameInfo> GetCallStackSnapshot()
        {
            var result = new List<CallFrameInfo>();
            foreach (var frame in CallStack) result.Add(new CallFrameInfo(frame));
            return result.AsReadOnly();
        }

        public IReadOnlyList<LoopInfo> GetActiveLoopsSnapshot()
        {
            var result = new List<LoopInfo>();
            foreach (var entry in _activeLoops) result.Add(new LoopInfo(entry.ResumeFrame.Block.Label, entry.Loop));
            return result.AsReadOnly();
        }

        private void Trace(ExecutionTraceKind kind, string message, int? line = null)
        {
            _turn?.Add(new ExecutionTrace(kind, CurrentBlockLabel, line ?? CurrentLineNumber, message, _lane.Id, _lane.Name));
        }

        private void DispatchTags(IReadOnlyList<Ast.TagData> tags, int line)
        {
            foreach (var tag in tags) Trace(ExecutionTraceKind.Tag, tag.ToString(), line);
            _turn!.Add(new LaneTagDispatch(CurrentSessionId, _lane, line, tags));
        }

        private Exception? _lastTracedError;

        private void TraceError(Exception error)
        {
            if (ReferenceEquals(_lastTracedError, error)) return;
            _lastTracedError = error;
            int line = error is Common.KtoryException ktory && ktory.Line > 0 ? ktory.Line : CurrentLineNumber;
            Trace(ExecutionTraceKind.Error, error.Message, line);
        }
    }
}
