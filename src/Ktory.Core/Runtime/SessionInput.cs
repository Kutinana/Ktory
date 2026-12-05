using System;

namespace Ktory.Core.Runtime
{
    public partial class KtorySequencer
    {
        public string CurrentSessionId { get; private set; } = string.Empty;
        public PresentationToken CurrentPresentationToken => new PresentationToken(CurrentSessionId, CurrentPresentationId);

        private void BeginSession() => CurrentSessionId = Guid.NewGuid().ToString("N");

        /// <summary>
        /// Stops this session without entering nodes or dispatching tags. Call before replacing or
        /// closing a session so callbacks that still hold this instance cannot execute old story work.
        /// Repeated calls are harmless; Start establishes a new session with a different token.
        /// </summary>
        public TurnResult InvalidateSession()
        {
            EnsureNotExecuting();
            InvalidateSessionCore();
            return TurnResult.Empty;
        }

        private void InvalidateSessionCore()
        {
            ResetExecutionLanes();
            CurrentSessionId = string.Empty;
            CurrentPresentationId = 0;
            CurrentPayload = null;
            CurrentChoice = null;
            ActiveAutoPolicy = null;
            _currentStep = null;
            CallStack.Clear();
            _activeLoops.Clear();
            VisitedItemIds.Clear();
            Status = ExecutionStatus.Completed;
        }

        /// <summary>Session-aware input. Invalid or expired tokens produce diagnostics only.</summary>
        public TurnResult Step(PresentationToken expected) =>
            AcceptInput(expected) ? Step(expected.PresentationId) : IgnoreInput(nameof(Step), expected);

        public TurnResult SubmitChoice(string choiceIdentifier, PresentationToken expected) =>
            AcceptInput(expected) ? SubmitChoice(choiceIdentifier, expected.PresentationId) : IgnoreInput(nameof(SubmitChoice), expected);

        public TurnResult Break(PresentationToken expected) =>
            AcceptInput(expected) ? ExecuteInput(nameof(Break), expected.PresentationId, BreakCore) : IgnoreInput(nameof(Break), expected);

        public TurnResult SetLanguage(string? requestedLocale, PresentationToken expected) =>
            AcceptLanguageInput(expected) ? SetLanguage(requestedLocale) : IgnoreInput(nameof(SetLanguage), expected);

        public TurnResult SetSecondaryLanguage(string? requestedLocale, PresentationToken expected) =>
            AcceptLanguageInput(expected) ? SetSecondaryLanguage(requestedLocale) : IgnoreInput(nameof(SetSecondaryLanguage), expected);

        public TurnResult SetLanguageOutput(string? primaryLocale, string? secondaryLocale, PresentationToken expected) =>
            AcceptLanguageInput(expected) ? SetLanguageOutput(primaryLocale, secondaryLocale) : IgnoreInput(nameof(SetLanguageOutput), expected);

        public TurnResult SetSectionLanguageOutput(string section, string primaryLocale, string? secondaryLocale, PresentationToken expected) =>
            AcceptLanguageInput(expected) ? SetSectionLanguageOutput(section, primaryLocale, secondaryLocale)
                : IgnoreInput(nameof(SetSectionLanguageOutput), expected);

        public TurnResult ClearSectionLanguageOutput(string section, PresentationToken expected) =>
            AcceptLanguageInput(expected) ? ClearSectionLanguageOutput(section) : IgnoreInput(nameof(ClearSectionLanguageOutput), expected);

        // Language is a session preference. An old beat can still belong to the current session.
        private bool AcceptLanguageInput(PresentationToken expected) =>
            !string.IsNullOrEmpty(expected.SessionId) &&
            string.Equals(expected.SessionId, CurrentSessionId, StringComparison.Ordinal) &&
            Status != ExecutionStatus.Error;

        internal bool MatchesCurrentPresentation(PresentationToken expected) => FindPresentationLane(expected) != null;

        internal TurnResult IgnoreInput(string operation, PresentationToken expected) =>
            CollectTurn(() => TraceIgnoredInput(operation, expected));

        private void TraceIgnoredInput(string operation, PresentationToken expected)
        {
            Trace(ExecutionTraceKind.InputIgnored,
                $"Ignored {operation} for presentation {expected}; current presentation is {CurrentPresentationToken} ({Status}).");
        }

        private bool AcceptInput(PresentationToken expected) => _pendingEvaluation == null && MatchesCurrentPresentation(expected);
    }
}
