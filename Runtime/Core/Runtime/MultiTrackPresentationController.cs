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
        private readonly Dictionary<string, PresentationController> _controllers = new Dictionary<string, PresentationController>();
        private readonly Queue<PresentationToken> _pending = new Queue<PresentationToken>();
        private readonly HashSet<PresentationToken> _queued = new HashSet<PresentationToken>();
        private string _sessionId = string.Empty;
        public int MaxAdvancesPerBatch { get; set; } = 64;
        public bool HasDeferredAdvance => _pending.Count > 0;

        public MultiTrackPresentationController(KtorySequencer sequencer)
        {
            _sequencer = sequencer ?? throw new ArgumentNullException(nameof(sequencer));
        }

        public PresentationController? GetController(string laneId) => _controllers.TryGetValue(laneId, out var controller) ? controller : null;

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
                _controllers.Clear();
                _pending.Clear();
                _queued.Clear();
                _sessionId = _sequencer.CurrentSessionId;
            }
            var active = _sequencer.GetActivePresentations();
            var remaining = new HashSet<string>(_controllers.Keys);
            // Only Main receives a printing/input policy. Auxiliary execution never waits for this controller.
            foreach (var presentation in active)
            {
                if (!presentation.IsMain) continue;
                remaining.Remove(presentation.LaneId);
                if (!_controllers.TryGetValue(presentation.LaneId, out var controller))
                {
                    controller = new PresentationController(_sequencer, presentation.LaneId) { AutoStepSequencer = false };
                    _controllers.Add(presentation.LaneId, controller);
                }
                if (controller.CurrentPresentationToken != presentation.Token)
                {
                    changed = true;
                    Collect(controller.SetupForCurrentBeat(), result);
                }
            }
            foreach (var laneId in remaining) _controllers.Remove(laneId);
            return changed || remaining.Count > 0;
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
            // Existing presentations each receive this delta once; newly released/created beats start at zero.
            var active = _sequencer.GetActivePresentations();
            if (!string.IsNullOrEmpty(_sequencer.CurrentSessionId) && _sequencer.Status != ExecutionStatus.Completed && _sequencer.Status != ExecutionStatus.Error)
            {
                var token = _sequencer.CurrentPresentationToken;
                result.AddTurn(_sequencer.UpdateClocks(deltaTime, token.SessionId), token);
            }
            if (SynchronizeCore(result)) RecordPresentations(result);
            foreach (var presentation in active)
                if (_controllers.TryGetValue(presentation.LaneId, out var controller))
                    Collect(controller.Update(deltaTime, presentation.Token), result);
            Drain(result);
            return result;
        }

        /// <summary>Ticks only the specified presentation after the host has updated clocks and synchronized.</summary>
        public PresentationResult UpdatePresentation(double deltaTime, PresentationToken token)
        {
            ValidateDelta(deltaTime);
            var result = new PresentationResult();
            var presentation = _sequencer.GetPresentation(token);
            if (presentation == null || !_controllers.TryGetValue(presentation.LaneId, out var controller) ||
                controller.CurrentPresentationToken != token)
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
            var presentation = _sequencer.GetPresentation(token);
            if (presentation == null || !_controllers.TryGetValue(presentation.LaneId, out var controller))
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
            var presentation = _sequencer.GetPresentation(token);
            if (presentation == null || !_controllers.TryGetValue(presentation.LaneId, out var controller))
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

        /// <summary>Refreshes each active presentation according to its actual primary display change.</summary>
        /// <param name="secondaryOnly">Retained for compatibility. Actual changes determine timing behavior.</param>
        /// <param name="completePrintingOnLanguageSwitch">Whether a primary change completes printing.</param>
        public PresentationResult RefreshLanguage(bool secondaryOnly = false, bool completePrintingOnLanguageSwitch = true)
        {
            var result = new PresentationResult();
            foreach (var presentation in _sequencer.GetActivePresentations())
            {
                if (!_controllers.TryGetValue(presentation.LaneId, out var controller)) continue;
                Collect(controller.RefreshLanguage(completePrintingOnLanguageSwitch), result);
            }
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
