using System;
using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    public enum TurnDeliveryKind { Output, LaneTags, Diagnostic, ClockReset }

    /// <summary>An index into the corresponding result list, in execution order.</summary>
    public sealed class TurnDelivery
    {
        public TurnDeliveryKind Kind { get; }
        public int Index { get; }

        internal TurnDelivery(TurnDeliveryKind kind, int index)
        {
            Kind = kind;
            Index = index;
        }
    }

    /// <summary>Data produced by one synchronous session operation.</summary>
    public sealed class TurnResult
    {
        internal static TurnResult Empty { get; } = new TurnResult();

        private readonly List<StoryOutput> _outputs = new List<StoryOutput>();
        private readonly List<IReadOnlyList<TagData>> _tagDispatches = new List<IReadOnlyList<TagData>>();
        private readonly List<LaneTagDispatch> _laneTagDispatches = new List<LaneTagDispatch>();
        private readonly List<ExecutionTrace> _diagnostics = new List<ExecutionTrace>();
        private readonly List<ClockResetRequest> _clockResetRequests = new List<ClockResetRequest>();
        private readonly List<TurnDelivery> _deliveries = new List<TurnDelivery>();

        public IReadOnlyList<StoryOutput> Outputs { get; }
        public IReadOnlyList<IReadOnlyList<TagData>> TagDispatches { get; }
        public IReadOnlyList<LaneTagDispatch> LaneTagDispatches { get; }
        public IReadOnlyList<ExecutionTrace> Diagnostics { get; }
        public IReadOnlyList<ClockResetRequest> ClockResetRequests { get; }
        public IReadOnlyList<TurnDelivery> Deliveries { get; }
        public IReadOnlyList<EvaluationRequest> EvaluationRequests { get; internal set; } = Array.Empty<EvaluationRequest>();

        internal TurnResult()
        {
            Outputs = _outputs.AsReadOnly();
            TagDispatches = _tagDispatches.AsReadOnly();
            LaneTagDispatches = _laneTagDispatches.AsReadOnly();
            Diagnostics = _diagnostics.AsReadOnly();
            ClockResetRequests = _clockResetRequests.AsReadOnly();
            Deliveries = _deliveries.AsReadOnly();
        }

        internal void Add(StoryOutput output) => AddDelivery(TurnDeliveryKind.Output, _outputs, output);

        internal void Add(LaneTagDispatch dispatch)
        {
            _tagDispatches.Add(dispatch.Tags);
            AddDelivery(TurnDeliveryKind.LaneTags, _laneTagDispatches, dispatch);
        }

        internal void Add(ExecutionTrace diagnostic) => AddDelivery(TurnDeliveryKind.Diagnostic, _diagnostics, diagnostic);
        internal void Add(ClockResetRequest request) => AddDelivery(TurnDeliveryKind.ClockReset, _clockResetRequests, request);

        private void AddDelivery<T>(TurnDeliveryKind kind, List<T> list, T value)
        {
            _deliveries.Add(new TurnDelivery(kind, list.Count));
            list.Add(value);
        }

        /// <summary>Retrieves the deliveries made before an operation threw its usual exception.</summary>
        public static TurnResult? FromException(Exception error) => error.Data[typeof(TurnResult)] as TurnResult;
    }

    public partial class KtorySequencer
    {
        private TurnResult? _turn;

        private TurnResult CollectTurn(Action operation)
        {
            EnsureNotExecuting();
            var result = new TurnResult();
            _turn = result;
            try
            {
                operation();
                return result;
            }
            catch (Exception error)
            {
                TraceError(error);
                if (!error.Data.IsReadOnly) error.Data[typeof(TurnResult)] = result;
                throw;
            }
            finally { _turn = null; _lastTracedError = null; }
        }
    }
}
