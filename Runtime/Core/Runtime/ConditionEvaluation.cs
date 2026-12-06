using System;
using System.Collections.Generic;

namespace Ktory.Core.Runtime
{
    public enum UnknownConditionMode { AskHost, TreatUnknownAsTrue, TreatUnknownAsFalse }

    public sealed class EvaluationRequest
    {
        public long RequestId { get; }
        public string SessionId { get; }
        public string Expression { get; }
        public int LineNumber { get; }
        public int ColumnNumber { get; }

        internal EvaluationRequest(long requestId, string sessionId, string expression, int line, int column)
        {
            RequestId = requestId;
            SessionId = sessionId;
            Expression = expression;
            LineNumber = line;
            ColumnNumber = column;
        }
    }

    public partial class KtorySequencer
    {
        private readonly Dictionary<string, bool> _variables = new Dictionary<string, bool>(StringComparer.OrdinalIgnoreCase);
        private PendingEvaluation? _pendingEvaluation;
        private long _evaluationCounter;

        public UnknownConditionMode ConditionMode { get; set; } = UnknownConditionMode.AskHost;

        public TurnResult SetVariable(string name, bool value)
        {
            EnsureNotExecuting();
            _variables[name] = value;
            return TurnResult.Empty;
        }

        public IReadOnlyList<EvaluationRequest> GetPendingEvaluations()
            => _pendingEvaluation == null ? Array.Empty<EvaluationRequest>() : _pendingEvaluation.Requests.AsReadOnly();

        /// <summary>Answers every request at the suspended decision for this session.</summary>
        public TurnResult ProvideEvaluations(string expectedSessionId, IReadOnlyDictionary<long, bool>? answers)
            => CollectTurn(() =>
            {
                var pending = _pendingEvaluation;
                if (pending == null || expectedSessionId != CurrentSessionId || answers == null ||
                    answers.Count != pending.Requests.Count)
                {
                    TraceIgnoredInput(nameof(ProvideEvaluations), new PresentationToken(expectedSessionId, 0));
                    return;
                }

                var values = new bool[pending.Requests.Count];
                for (int i = 0; i < values.Length; i++)
                {
                    if (!answers.TryGetValue(pending.Requests[i].RequestId, out values[i]))
                    {
                        TraceIgnoredInput(nameof(ProvideEvaluations), new PresentationToken(expectedSessionId, 0));
                        return;
                    }
                }

                _pendingEvaluation = null;
                pending.Answers = values;
                pending.Lane.Status = pending.PreviousStatus;
                ExecuteLaneOperation(pending.Lane, () => ContinueAdvance(pending.Continuation), pending.BatchInstructions, pending.StartingSession);
            });

        private void Advance() => ContinueAdvance(AdvanceCore().GetEnumerator());

        private void ContinueAdvance(IEnumerator<PendingEvaluation> continuation)
        {
            // The iterator retains the exact instruction, loop budget and local results. No node is replayed.
            try
            {
                if (continuation.MoveNext())
                {
                    var pending = continuation.Current;
                    pending.Continuation = continuation;
                    pending.BatchInstructions = _batchInstructions;
                    pending.StartingSession = _startingSession;
                    pending.PreviousStatus = _lane.Status;
                    _lane.Status = ExecutionStatus.WaitingForEvaluation;
                    _pendingEvaluation = pending;
                    _turn!.EvaluationRequests = pending.Requests.AsReadOnly();
                    return;
                }
            }
            finally
            {
                if (_pendingEvaluation == null) continuation.Dispose();
            }
        }

        private void CancelPendingEvaluation()
        {
            _pendingEvaluation?.Continuation.Dispose();
            _pendingEvaluation = null;
            _evaluationCounter = 0;
        }

        private sealed class PendingEvaluation
        {
            private readonly KtorySequencer _owner;
            internal readonly LaneExecutionState Lane;
            internal readonly List<EvaluationRequest> Requests = new List<EvaluationRequest>();
            internal IEnumerator<PendingEvaluation> Continuation = null!;
            internal bool[] Answers = null!;
            internal int BatchInstructions;
            internal bool StartingSession;
            internal ExecutionStatus PreviousStatus;

            internal PendingEvaluation(KtorySequencer owner)
            {
                _owner = owner;
                Lane = owner._lane;
            }

            internal void Add(string expression, int line, int column) =>
                Requests.Add(new EvaluationRequest(++_owner._evaluationCounter, _owner.CurrentSessionId, expression, line, column));
        }

        private bool? ResolveGuard(string? expression, int line)
        {
            if (expression == null) return true;
            if (TryEvaluateKnown(expression, out var result)) return result;
            if (ConditionMode == UnknownConditionMode.AskHost) return null;
            if (ConditionMode == UnknownConditionMode.TreatUnknownAsTrue) return true;
            WarnFallbackOnce($"Unknown condition '{expression}' is treated as false. Define the condition or use host evaluation.", line);
            return false;
        }

        private bool TryEvaluateKnown(string expression, out bool result)
        {
            result = true;
            if (string.IsNullOrWhiteSpace(expression)) return true;

            var trimmed = expression.Trim();
            if (string.Equals(trimmed, "true", StringComparison.OrdinalIgnoreCase) || trimmed == "1") return true;
            if (string.Equals(trimmed, "false", StringComparison.OrdinalIgnoreCase) || trimmed == "0")
            {
                result = false;
                return true;
            }

            // Check if variable is defined
            if (_variables.TryGetValue(trimmed, out var val))
            {
                result = val;
                return true;
            }

            // Check inverted "not expr"
            if (trimmed.StartsWith("not ", StringComparison.OrdinalIgnoreCase))
            {
                var sub = trimmed.Substring(4).Trim();
                if (_variables.TryGetValue(sub, out var subVal))
                {
                    result = !subVal;
                    return true;
                }
            }

            result = false;
            return false;
        }
    }
}
