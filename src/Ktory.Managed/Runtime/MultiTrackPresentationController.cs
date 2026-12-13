using System;
using System.Collections.Generic;

namespace Ktory.Core.Runtime
{
    /// <summary>
    /// Optional host presentation policy for the Main playhead only. Feed real frame deltas and
    /// printing notifications from the host. Automatic requests are processed in bounded FIFO
    /// batches, rather than letting one lane recursively advance the whole session.
    /// </summary>
    public sealed class MultiTrackPresentationController
    {
        private readonly KtorySequencer _sequencer;
        private PresentationController? _main;
        private string? _mainLane;
        private readonly Queue<PresentationToken> _pending = new Queue<PresentationToken>();
        private readonly HashSet<PresentationToken> _queued = new HashSet<PresentationToken>();
        private string _sessionId = string.Empty;
        public int MaxAdvancesPerBatch { get; set; } = 64;
        public bool HasDeferredAdvance => _pending.Count > 0;

        public MultiTrackPresentationController(KtorySequencer sequencer)
        {
            _sequencer = sequencer ?? throw new ArgumentNullException(nameof(sequencer));
        }

        public PresentationController? GetController(string laneId)
        {
            if (laneId == null) throw new ArgumentNullException(nameof(laneId));
            return laneId == _mainLane ? _main : null;
        }

        private PresentationController? ControllerFor(PresentationToken token) =>
            _sequencer.MatchesCurrentPresentation(token) ? _main : null;

        /// <summary>Call after Start or a host-owned choice/clock operation; unchanged lanes retain their timers.</summary>
        public PresentationResult Synchronize()
        {
            var result = PrepareCurrentPresentation();
            Drain(result);
            return result;
        }

        /// <summary>Synchronizes policies and queues automatic work without draining it.</summary>
        public PresentationResult PrepareCurrentPresentation()
        {
            var result = new PresentationResult();
            if (SynchronizeCore(result)) RecordPresentations(result);
            return result;
        }

        private bool SynchronizeCore(PresentationResult result)
        {
            bool changed = false;
            if (_sessionId != _sequencer.CurrentSessionId)
            {
                changed = true;
                _main = null;
                _pending.Clear();
                _queued.Clear();
                _sessionId = _sequencer.CurrentSessionId;
            }
            var main = _sequencer.ActiveMain;
            if (main == null)
            {
                changed |= _main != null;
                _main = null;
                return changed;
            }
            if (_main == null || _mainLane != main.LaneId)
            {
                _mainLane = main.LaneId;
                _main = new PresentationController(_sequencer, main.LaneId) { AutoStepSequencer = false };
            }
            if (_main.CurrentPresentationToken == main.Token) return changed;
            Collect(_main.SetupForCurrentBeat(), result);
            return true;
        }

        private void Collect(PresentationResult child, PresentationResult result)
        {
            foreach (var delivery in child.Deliveries)
            {
                if (delivery.Kind == PresentationDeliveryKind.AdvanceRequested &&
                    delivery.Token is PresentationToken token && _queued.Add(token))
                    _pending.Enqueue(token);
                result.Add(delivery);
            }
        }

        private void RecordPresentations(PresentationResult result) =>
            result.Add(new PresentationDelivery(PresentationDeliveryKind.PresentationsChanged,
                _sequencer.CurrentPresentationToken, status: _sequencer.Status,
                presentations: _sequencer.GetActivePresentations()));

        public PresentationResult Update(double deltaTime)
        {
            ValidateDelta(deltaTime);
            var result = new PresentationResult();
            // Clock updates can replace the beat. Only tick the one active on entry.
            var active = _sequencer.ActiveMain;
            if (!string.IsNullOrEmpty(_sequencer.CurrentSessionId) && _sequencer.Status != ExecutionStatus.Completed && _sequencer.Status != ExecutionStatus.Error)
            {
                var token = _sequencer.CurrentPresentationToken;
                result.AddTurn(_sequencer.UpdateClocks(deltaTime, token.SessionId), token);
            }
            if (SynchronizeCore(result)) RecordPresentations(result);
            if (active != null && _main != null)
                Collect(_main.Update(deltaTime, active.Token), result);
            Drain(result);
            return result;
        }

        /// <summary>Ticks only the specified presentation after the host has updated clocks and synchronized.</summary>
        public PresentationResult UpdatePresentation(double deltaTime, PresentationToken token)
        {
            ValidateDelta(deltaTime);
            var result = new PresentationResult();
            var controller = ControllerFor(token);
            if (controller == null || controller.CurrentPresentationToken != token)
            {
                result.AddTurn(_sequencer.IgnoreInput(nameof(UpdatePresentation), token), token);
                return result;
            }
            Collect(controller.Update(deltaTime, token), result);
            Drain(result);
            return result;
        }

        private static void ValidateDelta(double deltaTime)
        {
            if (double.IsNaN(deltaTime) || double.IsInfinity(deltaTime) || deltaTime < 0)
                throw new ArgumentOutOfRangeException(nameof(deltaTime));
        }

        public PresentationResult NotifyPrintingFinished(PresentationToken token)
        {
            var result = new PresentationResult();
            var controller = ControllerFor(token);
            if (controller == null)
            {
                result.AddTurn(_sequencer.IgnoreInput(nameof(NotifyPrintingFinished), token), token);
                return result;
            }
            // The lane policy reports duplicate or stale completions as ignored input (§5.2.2).
            var printing = controller.CurrentPresentationToken == token && controller.Phase == PresentationPhase.Printing;
            Collect(controller.NotifyPrintingFinished(token), result);
            if (printing) Drain(result);
            return result;
        }

        public PresentationResult HandleUserClick(PresentationToken token)
        {
            var result = new PresentationResult();
            var controller = ControllerFor(token);
            if (controller == null)
            {
                result.AddTurn(_sequencer.IgnoreInput(nameof(HandleUserClick), token), token);
                return result;
            }
            if (controller.CurrentPresentationToken == token && controller.CanHandleUserClick)
            {
                Collect(controller.HandleUserClick(token), result);
                Drain(result);
            }
            return result;
        }

        /// <summary>Refreshes the Main timing policy according to the actual primary display change.</summary>
        /// <param name="secondaryOnly">Retained for compatibility. Actual changes determine timing behavior.</param>
        /// <param name="completePrintingOnLanguageSwitch">Whether a primary change completes printing.</param>
        public PresentationResult RefreshLanguage(bool secondaryOnly = false, bool completePrintingOnLanguageSwitch = true)
        {
            var result = new PresentationResult();
            if (_sequencer.ActiveMain != null && _main != null)
                Collect(_main.RefreshLanguage(completePrintingOnLanguageSwitch), result);
            RecordPresentations(result);
            return result;
        }

        private void Drain(PresentationResult result)
        {
            if (MaxAdvancesPerBatch <= 0) throw new ArgumentOutOfRangeException(nameof(MaxAdvancesPerBatch));
            try
            {
                int processed = 0;
                while (_pending.Count > 0 && processed++ < MaxAdvancesPerBatch)
                {
                    var token = _pending.Dequeue();
                    _queued.Remove(token);
                    if (_sequencer.GetPresentation(token) == null) continue;
                    result.AddTurn(_sequencer.Step(token), token);
                    SynchronizeCore(result);
                    RecordPresentations(result);
                }
            }
            catch (Exception error)
            {
                result.AttachTo(error);
                throw;
            }
        }
    }
}
