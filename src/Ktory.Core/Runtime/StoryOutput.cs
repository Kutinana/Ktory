using System;
using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    public sealed partial class StoryOutput
    {
        internal StoryOutput(StoryOutputKind kind, long sequence, string sessionId, LaneExecutionState lane,
            long presentationId, TextPayload? payload = null, ChoicePayload? choice = null,
            LanguageRefreshChange languageChange = LanguageRefreshChange.Unchanged)
        {
            Kind = kind; Sequence = sequence; SessionId = sessionId; TrackId = lane.Id;
            TrackName = lane.Name.Length == 0 ? null : lane.Name; IsMain = lane.IsMain;
            Token = new PresentationToken(sessionId, presentationId);
            Payload = payload == null ? null : Snapshot(payload);
            Choice = choice == null ? null : Snapshot(choice);
            LanguageChange = languageChange;
        }
    }

    internal sealed class RetainedOutput
    {
        internal LaneExecutionState Lane = null!;
        internal TextStep Step = null!;
        internal TextPayload Payload = null!;
    }

    public partial class KtorySequencer
    {
        private readonly Dictionary<string, RetainedOutput> _retainedOutputs = new Dictionary<string, RetainedOutput>(StringComparer.Ordinal);
        private PresentationToken _releasedMainOutput;
        private long _outputSequence;
        private void PublishContent()
        {
            // A playhead has one current statement, regardless of how its host routes displays.
            // Waiting at the next statement's clock gate does not publish it or retire this one.
            _retainedOutputs.Remove(_lane.Id);
            if (_lane.Step is TextStep text && _lane.Payload != null && _lane.Payload.Content.Length > 0)
                _retainedOutputs[_lane.Id] = new RetainedOutput { Lane = _lane, Step = text, Payload = _lane.Payload };
            PublishOutput(StoryOutputKind.Content, _lane, _lane.Payload, _lane.Choice);
        }

        private void PublishOutput(StoryOutputKind kind, LaneExecutionState lane, TextPayload? payload = null,
            ChoicePayload? choice = null, LanguageRefreshChange languageChange = LanguageRefreshChange.Unchanged)
        {
            var output = new StoryOutput(kind, ++_outputSequence, CurrentSessionId, lane,
                payload?.PresentationId ?? choice?.PresentationId ?? 0, payload, choice, languageChange);
            _turn!.Add(output);
        }

        /// <summary>
        /// Returns the current text per playhead and the current Main choice.
        /// Retained display content is not input authority. Ended auxiliary text remains refreshable.
        /// </summary>
        public IReadOnlyList<LanePresentation> GetRetainedPresentations()
        {
            var result = new List<LanePresentation>();
            foreach (var retained in _retainedOutputs.Values)
                result.Add(new LanePresentation(CurrentSessionId, retained.Lane, retained.Payload));
            if (_rootLane.Status == ExecutionStatus.AwaitingChoice)
                result.Add(new LanePresentation(CurrentSessionId, _rootLane));
            return result.AsReadOnly();
        }

        /// <summary>
        /// A host may release content after removing it from its last display. It will no longer refresh.
        /// </summary>
        public TurnResult ReleaseOutput(PresentationToken token)
        {
            EnsureNotExecuting();
            if (token.SessionId != CurrentSessionId) return TurnResult.Empty;
            if (_rootLane.Payload?.PresentationId == token.PresentationId) _releasedMainOutput = token;
            string? laneId = null;
            foreach (var entry in _retainedOutputs)
                if (entry.Value.Payload.PresentationId == token.PresentationId) { laneId = entry.Key; break; }
            if (laneId != null) _retainedOutputs.Remove(laneId);
            return TurnResult.Empty;
        }

        private void RefreshAllLanguageOutputs()
        {
            _operationDepth++;
            try
            {
                bool refreshedMainPayload = false;
                foreach (var retained in _retainedOutputs.Values)
                {
                    _lane = retained.Lane;
                    if (ReferenceEquals(retained.Payload, _rootLane.Payload)) refreshedMainPayload = true;
                    var change = RefreshTextPayload(retained.Step, retained.Payload);
                    PublishOutput(StoryOutputKind.LanguageRefresh, _lane, retained.Payload, languageChange: change);
                }
                _lane = _rootLane;
                if (_rootLane.Status == ExecutionStatus.AwaitingChoice &&
                    _rootLane.Step is ContainerStep container && _rootLane.Choice is ChoicePayload choice)
                {
                    var change = RefreshCurrentChoiceLanguage(container, choice);
                    PublishOutput(StoryOutputKind.LanguageRefresh, _rootLane, choice: choice, languageChange: change);
                }
                else if (_rootLane.Status == ExecutionStatus.SuspendedAtBeat &&
                    _rootLane.Step is TextStep text && _rootLane.Payload is TextPayload payload && !refreshedMainPayload)
                {
                    // A released (hidden) Main sentence still owns timing/input state. Refresh that
                    // payload, but do not republish display content which the host already removed.
                    var change = RefreshTextPayload(text, payload);
                    if (payload.Content.Length == 0 &&
                        _releasedMainOutput != new PresentationToken(CurrentSessionId, payload.PresentationId))
                        PublishOutput(StoryOutputKind.LanguageRefresh, _rootLane, payload, languageChange: change);
                }
            }
            finally { _operationDepth--; _lane = _rootLane; }
        }
    }
}
