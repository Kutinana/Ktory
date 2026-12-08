using System;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    public enum PresentationPhase
    {
        Idle,
        Printing,   // Typing / fading in text
        Holding,    // Display complete, holding before next advance
        Completed   // Ready for next Step
    }

    /// <summary>
    /// Standard presentation timing controller complying with Ktory Specification §2.6.
    /// Manages Main presentation input and named .skippable/.next/.wait timing. Display lifetime is independent.
    /// </summary>
    public partial class PresentationController
    {
        private readonly KtorySequencer _sequencer;
        private PresentationToken _presentationToken;
        private ResolvedLocalizedValue? _primaryText;
        private ResolvedLocalizedValue? _primarySpeaker;
        private readonly string? _laneId;
        private LanePresentation? BoundPresentation => _laneId == null
            ? _sequencer.GetPresentation(_sequencer.CurrentPresentationToken)
            : _sequencer.GetLanePresentation(_laneId);
        private TextPayload? CurrentPayload => BoundPresentation?.Payload;
        private ExecutionStatus CurrentStatus => BoundPresentation?.Status ?? ExecutionStatus.Completed;

        /// <summary>Capture this token when scheduling work for the currently configured beat.</summary>
        public PresentationToken CurrentPresentationToken => _presentationToken;

        public PresentationPhase Phase { get; private set; } = PresentationPhase.Idle;
        public double ElapsedInPhase { get; private set; }
        /// <summary>Compatibility property: blocked user input is discarded, never queued.</summary>
        public bool QueuedAdvance => false;

        public bool CanFastForward { get; private set; } = true;
        public double FastForwardLockDuration { get; private set; } = 0;

        /// <summary>The longer of the configured minimum wait and automatic advance delay.</summary>
        public double HoldDuration { get; private set; } = 0;
        public bool AutoAdvanceOnHoldEnd { get; private set; } = false;
        public bool AllowClickInterruptHold => ElapsedInPhase >= _minimumHoldDuration;

        // Read-only telemetry. Reading these properties never starts a timer or requests an advance.
        public double MinimumHoldDuration => _minimumHoldDuration;
        public double AutoAdvanceDuration => _autoAdvanceDuration;
        public bool UsesEstimatedWait => _usesEstimatedWait;
        public bool UsesEstimatedAuto => _usesEstimatedAuto;
        public string AutoAdvanceSource { get; private set; } = "None";
        public double FastForwardLockRemaining => Phase != PresentationPhase.Printing || CanFastForward ? 0
            : FastForwardLockDuration == double.MaxValue ? double.PositiveInfinity
            : Math.Max(0, FastForwardLockDuration - ElapsedInPhase);
        public double MinimumHoldRemaining => Phase == PresentationPhase.Printing ? _minimumHoldDuration
            : Phase == PresentationPhase.Holding ? Math.Max(0, _minimumHoldDuration - ElapsedInPhase) : 0;
        public double AutoAdvanceRemaining => !AutoAdvanceOnHoldEnd ? 0
            : Phase == PresentationPhase.Printing ? _autoAdvanceDuration
            : Phase == PresentationPhase.Holding ? Math.Max(0, _autoAdvanceDuration - _elapsedForAutoAdvance) : 0;
        public bool CanHandleUserClick => _sequencer.MatchesCurrentPresentation(_presentationToken) &&
            CurrentStatus == ExecutionStatus.SuspendedAtBeat &&
            ((Phase == PresentationPhase.Printing && CanFastForward && ElapsedInPhase >= FastForwardLockDuration) ||
             (Phase == PresentationPhase.Holding && AllowClickInterruptHold));

        private double _minimumHoldDuration;
        private double _autoAdvanceDuration;
        private double _elapsedForAutoAdvance;
        private bool _usesEstimatedWait;
        private bool _usesEstimatedAuto;

        /// <summary>
        /// Maximum number of immediate auto-advances processed in a single batch/frame.
        /// Prevents infinite zero-second directive loops (#do.loop.next) from blocking the host main thread.
        /// When exceeded in a single batch, remaining advances are deferred to the next Update() tick.
        /// Default is 64.
        /// </summary>
        public int MaxAutoAdvancesPerBatch { get; set; } = 64;

        /// <summary>
        /// True if the last batch of auto-advances hit MaxAutoAdvancesPerBatch and has more advances deferred to next Update().
        /// </summary>
        public bool HasDeferredAdvance => _hasDeferredAdvance;

        /// <summary>
        /// If true (default), this controller also steps the sequencer when it requests an advance.
        /// If false, the host uses the returned request token to step and then sets up the next beat.
        /// </summary>
        public bool AutoStepSequencer { get; set; } = true;

        private int _pendingAdvances;
        private bool _hasDeferredAdvance;

        public PresentationController(KtorySequencer sequencer, string? laneId = null)
        {
            _sequencer = sequencer ?? throw new ArgumentNullException(nameof(sequencer));
            _laneId = laneId;
        }

        public PresentationResult SetupForCurrentBeat()
        {
            var result = new PresentationResult();
            ApplyBeatState();
            ProcessAdvances(result);
            return result;
        }

        /// <summary>
        /// Refreshes the presentation state following a language change on the active beat (via sequencer.SetLanguage),
        /// preserving active hold timers or reading time progress without restarting the beat presentation.
        /// </summary>
        /// <param name="completePrintingOnLanguageSwitch">
        /// If true (default), switching while in Printing phase immediately finishes text printing and enters the hold phase.
        /// If false and currently Printing, preserves elapsed printing progress and adjusts fast-forward duration if needed.
        /// </param>
        public PresentationResult RefreshLanguage(bool completePrintingOnLanguageSwitch = true)
        {
            var result = new PresentationResult();
            if (!AcceptInput(_presentationToken, nameof(RefreshLanguage), result)) return result;
            var payload = CurrentPayload;
            if (CurrentStatus != ExecutionStatus.SuspendedAtBeat || payload == null)
            {
                result.Add(new PresentationDelivery(PresentationDeliveryKind.LanguageRefreshed, _presentationToken));
                return result;
            }

            // Compare with the last values applied to this beat, even if a host batches
            // changes or has released its display before refreshing the timing policy.
            bool primaryChanged = !ResolvedLocalizedValue.SameDisplay(_primaryText, payload.Text.Primary) ||
                                  !ResolvedLocalizedValue.SameDisplay(_primarySpeaker, payload.SpeakerName?.Primary);
            _primaryText = payload.Text.Primary;
            _primarySpeaker = payload.SpeakerName?.Primary;

            if (payload.StepType == StepType.Directive || !primaryChanged)
            {
                result.Add(new PresentationDelivery(PresentationDeliveryKind.LanguageRefreshed, _presentationToken));
                return result;
            }

            if (Phase == PresentationPhase.Printing)
            {
                if (completePrintingOnLanguageSwitch)
                {
                    Phase = PresentationPhase.Holding;
                    ElapsedInPhase = 0;
                    SetupHoldPhase(payload);
                }
                else
                {
                    // Pending estimated durations follow the refreshed text; the printing clock/lock stays intact.
                    ConfigureHoldTiming(payload);
                }
            }
            else if (Phase == PresentationPhase.Holding)
            {
                double newDuration = EstimateReadingTime(payload);
                if (_usesEstimatedWait)
                {
                    double progress = _minimumHoldDuration > 0 ? Math.Min(1, ElapsedInPhase / _minimumHoldDuration) : 1;
                    _minimumHoldDuration = newDuration;
                    ElapsedInPhase = progress * newDuration;
                }
                if (_usesEstimatedAuto)
                {
                    double progress = _autoAdvanceDuration > 0 ? Math.Min(1, _elapsedForAutoAdvance / _autoAdvanceDuration) : 1;
                    _autoAdvanceDuration = newDuration;
                    _elapsedForAutoAdvance = progress * newDuration;
                    ElapsedInPhase = _elapsedForAutoAdvance;
                }
                HoldDuration = Math.Max(_minimumHoldDuration, _autoAdvanceDuration);
            }

            result.Add(new PresentationDelivery(PresentationDeliveryKind.LanguageRefreshed, _presentationToken));
            return result;
        }

        /// <summary>Requests a secondary-only redraw without touching primary printing or timing.</summary>
        public PresentationResult RefreshSecondaryLanguage()
        {
            var result = new PresentationResult();
            if (AcceptInput(_presentationToken, nameof(RefreshSecondaryLanguage), result))
                result.Add(new PresentationDelivery(PresentationDeliveryKind.LanguageRefreshed, _presentationToken));
            return result;
        }

        public PresentationResult NotifyPrintingFinished() => NotifyPrintingFinished(_presentationToken);

        public PresentationResult NotifyPrintingFinished(PresentationToken expected)
        {
            var result = new PresentationResult();
            if (AcceptInput(expected, nameof(NotifyPrintingFinished), result))
                FinishPrinting(expected, result);
            return result;
        }

        private void FinishPrinting(PresentationToken expected, PresentationResult result)
        {
            if (Phase != PresentationPhase.Printing)
            {
                result.AddTurn(_sequencer.IgnoreInput("duplicate printing completion", expected), expected);
                return;
            }

            ElapsedInPhase = 0;
            if (CurrentPayload != null)
            {
                SetupHoldPhase(CurrentPayload);
            }
            else
            {
                Phase = PresentationPhase.Holding;
            }

            // Only an explicit automatic policy can advance when printing finishes.
            if (AutoAdvanceOnHoldEnd && HoldDuration <= 0)
                RequestAdvanceCore(expected, result);
        }

        public PresentationResult HandleUserClick() => HandleUserClick(_presentationToken);

        public PresentationResult HandleUserClick(PresentationToken expected)
        {
            var result = new PresentationResult();
            if (!AcceptInput(expected, nameof(HandleUserClick), result) || CurrentStatus == ExecutionStatus.AwaitingChoice)
                return result;

            if (Phase == PresentationPhase.Printing && CanFastForward && ElapsedInPhase >= FastForwardLockDuration)
            {
                result.Add(new PresentationDelivery(PresentationDeliveryKind.FastForwardRequested, expected, status: CurrentStatus));
                FinishPrinting(expected, result);
            }
            else if (Phase == PresentationPhase.Holding && AllowClickInterruptHold)
            {
                // A fresh click may interrupt the automatic delay once the minimum wait expires.
                RequestAdvanceCore(expected, result);
            }
            return result;
        }

        public PresentationResult Update(double deltaTime)
        {
            // Ordinary frame updates need no diagnostic while there is no active presentation work.
            if ((Phase == PresentationPhase.Idle || Phase == PresentationPhase.Completed) && !_hasDeferredAdvance)
                return PresentationResult.Empty;
            return Update(deltaTime, _presentationToken);
        }

        public PresentationResult Update(double deltaTime, PresentationToken expected)
        {
            var result = new PresentationResult();
            if (!AcceptInput(expected, nameof(Update), result)) return result;
            if (_hasDeferredAdvance)
            {
                ProcessAdvances(result);
                return result;
            }
            if (Phase == PresentationPhase.Idle || Phase == PresentationPhase.Completed) return result;

            ElapsedInPhase += deltaTime;

            if (Phase == PresentationPhase.Printing && !CanFastForward && ElapsedInPhase >= FastForwardLockDuration)
                CanFastForward = true;

            if (Phase == PresentationPhase.Holding)
            {
                _elapsedForAutoAdvance += deltaTime;
                if (AutoAdvanceOnHoldEnd && AllowClickInterruptHold && _elapsedForAutoAdvance >= _autoAdvanceDuration)
                    RequestAdvanceCore(expected, result);
            }
            return result;
        }

        /// <summary>
        /// Requests an advance to the next beat, discarding requests blocked by the active
        /// fast-forward lock or minimum wait. Raw user input should use HandleUserClick().
        /// </summary>
        public PresentationResult RequestAdvance() => RequestAdvance(_presentationToken);

        public PresentationResult RequestAdvance(PresentationToken expected)
        {
            var result = new PresentationResult();
            if (AcceptInput(expected, nameof(RequestAdvance), result))
                RequestAdvanceCore(expected, result);
            return result;
        }

        private void RequestAdvanceCore(PresentationToken expected, PresentationResult result)
        {
            if (Phase != PresentationPhase.Printing && Phase != PresentationPhase.Holding)
            {
                result.AddTurn(_sequencer.IgnoreInput("duplicate advance request", expected), expected);
                return;
            }
            if ((Phase == PresentationPhase.Printing && (!CanFastForward || ElapsedInPhase < FastForwardLockDuration)) ||
                (Phase == PresentationPhase.Holding && !AllowClickInterruptHold))
            {
                return;
            }
            _pendingAdvances = 1;
            ProcessAdvances(result);
        }

        private bool AcceptInput(PresentationToken expected, string operation, PresentationResult result)
        {
            if (expected == _presentationToken && _sequencer.MatchesCurrentPresentation(expected)) return true;
            result.AddTurn(_sequencer.IgnoreInput(operation, expected), expected);
            return false;
        }

        private void ApplyBeatState()
        {
            var presentation = BoundPresentation;
            var payload = presentation?.Payload;
            _presentationToken = presentation?.Token ?? new PresentationToken(_sequencer.CurrentSessionId, 0);
            _primaryText = payload?.Text.Primary;
            _primarySpeaker = payload?.SpeakerName?.Primary;
            _pendingAdvances = 0;
            _hasDeferredAdvance = false;
            ElapsedInPhase = 0;
            _minimumHoldDuration = 0;
            _autoAdvanceDuration = 0;
            _elapsedForAutoAdvance = 0;
            AutoAdvanceOnHoldEnd = false;
            AutoAdvanceSource = "None";
            HoldDuration = 0;
            CanFastForward = true;
            FastForwardLockDuration = 0;
            _usesEstimatedWait = false;
            _usesEstimatedAuto = false;

            if (presentation?.Status != ExecutionStatus.SuspendedAtBeat || payload == null)
            {
                Phase = PresentationPhase.Idle;
                return;
            }

            // Directives do not print text, they go straight to holding or advance
            if (payload.StepType == StepType.Directive || !payload.HasDisplayText)
            {
                SetupHoldPhase(payload);
                return;
            }

            // Text step: start in Printing phase
            ConfigureHoldTiming(payload);
            Phase = PresentationPhase.Printing;

            // Check .skippable(enabled=bool, seconds=t)
            var skippableTag = FindTag(payload, BuiltinTags.Skippable);
            if (skippableTag != null)
            {
                if (skippableTag.GetNamed<bool>("enabled", true) == false)
                {
                    CanFastForward = false;
                    FastForwardLockDuration = skippableTag.HasArg("seconds")
                        ? skippableTag.GetNamed<double>("seconds", 0)
                        : double.MaxValue;
                }
                else
                {
                    CanFastForward = true;
                    FastForwardLockDuration = 0;
                }
            }
            else
            {
                CanFastForward = true;
                FastForwardLockDuration = 0;
            }
        }

        private bool ShouldAutoAdvanceImmediately()
        {
            if (CurrentStatus != ExecutionStatus.SuspendedAtBeat)
            {
                return false;
            }

            return Phase == PresentationPhase.Holding && AutoAdvanceOnHoldEnd && HoldDuration <= 0;
        }

        private void ProcessAdvances(PresentationResult result)
        {
            _hasDeferredAdvance = false;
            int advancesThisBatch = 0;

            try
            {
                while (CurrentStatus == ExecutionStatus.SuspendedAtBeat &&
                    _sequencer.MatchesCurrentPresentation(_presentationToken) &&
                    (_pendingAdvances > 0 || ShouldAutoAdvanceImmediately()))
                {
                    if (advancesThisBatch >= MaxAutoAdvancesPerBatch)
                    {
                        _hasDeferredAdvance = true;
                        result.Add(new PresentationDelivery(PresentationDeliveryKind.BatchAdvanceLimitReached,
                            _presentationToken, advanceCount: advancesThisBatch));
                        break;
                    }

                    _pendingAdvances = 0;
                    Phase = PresentationPhase.Completed;
                    var token = _presentationToken;
                    result.Add(new PresentationDelivery(PresentationDeliveryKind.AdvanceRequested, token));
                    if (!AutoStepSequencer) break;

                    result.AddTurn(_sequencer.Step(token), token);
                    advancesThisBatch++;
                    ApplyBeatState();
                    result.Add(new PresentationDelivery(PresentationDeliveryKind.BeatChanged, _presentationToken,
                        status: _sequencer.Status, presentations: _sequencer.GetActivePresentations()));
                }

                if (CurrentStatus != ExecutionStatus.SuspendedAtBeat)
                    _pendingAdvances = 0;
            }
            catch (Exception error)
            {
                result.AttachTo(error);
                throw;
            }
        }

        private void SetupHoldPhase(TextPayload payload)
        {
            Phase = PresentationPhase.Holding;
            ElapsedInPhase = 0;
            _elapsedForAutoAdvance = 0;

            ConfigureHoldTiming(payload);
        }

        private void ConfigureHoldTiming(TextPayload payload)
        {
            var nextTag = FindTag(payload, BuiltinTags.Next);
            var waitTag = FindTag(payload, BuiltinTags.Wait);
            var autoPolicy = payload.AutoPolicy;
            _usesEstimatedWait = waitTag != null && !waitTag.HasArg("seconds");
            _usesEstimatedAuto = false;
            _minimumHoldDuration = waitTag == null ? 0 : _usesEstimatedWait
                ? EstimateReadingTime(payload)
                : Math.Max(0, waitTag.GetNamed<double>("seconds", 0));
            AutoAdvanceOnHoldEnd = nextTag != null || (autoPolicy != null && autoPolicy.Enabled) || payload.StepType == StepType.Directive;
            AutoAdvanceSource = nextTag != null ? "." + BuiltinTags.Next : autoPolicy?.Enabled == true ? "#AUTO" : payload.StepType == StepType.Directive ? "#" : "None";

            if (nextTag != null)
            {
                _autoAdvanceDuration = Math.Max(0, nextTag.GetNamed<double>("seconds", 0));
            }
            else if (waitTag == null && autoPolicy != null && autoPolicy.Enabled)
            {
                _usesEstimatedAuto = autoPolicy.UseEstimatedReadingTime && payload.StepType == StepType.Text;
                _autoAdvanceDuration = _usesEstimatedAuto
                    ? EstimateReadingTime(payload)
                    : Math.Max(0, autoPolicy.DefaultWaitSeconds);
            }
            else
            {
                // A local wait replaces the AUTO default duration but does not itself enable AUTO.
                _autoAdvanceDuration = 0;
            }
            HoldDuration = Math.Max(_minimumHoldDuration, _autoAdvanceDuration);
        }

        private static double EstimateReadingTime(TextPayload payload)
        {
            var seconds = EstimateTextReadingTime(payload.Content, payload.ActualLanguage);
            if (payload.Text.Primary.Segments != null)
                foreach (var segment in payload.Text.Primary.Segments)
                {
                    var tag = segment.Tag;
                    if (segment.Kind != TextSegmentKind.Tag || tag?.Name != BuiltinTags.Wait) continue;
                    var pause = tag.HasArg("seconds") ? tag.GetNamed<double>("seconds") : tag.GetPositional<double>(0);
                    if (pause >= 0 && !double.IsInfinity(pause)) seconds += pause;
                }
            return seconds;
        }

        private static double EstimateTextReadingTime(string text, string? language)
        {
            if (string.IsNullOrEmpty(text)) return 1.0;
            // Chinese/Japanese or containing CJK characters: ~6-8 chars per second; English: ~3-4 words per second
            if (string.Equals(language, "zh", StringComparison.OrdinalIgnoreCase) ||
                string.Equals(language, "ja", StringComparison.OrdinalIgnoreCase) ||
                (string.IsNullOrEmpty(language) && ContainsCjk(text)))
            {
                return Math.Max(1.0, text.Length / 7.0);
            }
            var words = text.Split(' ', StringSplitOptions.RemoveEmptyEntries).Length;
            return Math.Max(1.0, words / 3.5);
        }

        private static bool ContainsCjk(string text)
        {
            foreach (var c in text)
            {
                if ((c >= 0x4E00 && c <= 0x9FFF) || (c >= 0x3040 && c <= 0x30FF))
                    return true;
            }
            return false;
        }

        private static TagData? FindTag(TextPayload payload, string name)
        {
            foreach (var t in payload.Tags)
            {
                if (string.Equals(t.Name, name, StringComparison.OrdinalIgnoreCase))
                    return t;
            }
            return null;
        }
    }
}
