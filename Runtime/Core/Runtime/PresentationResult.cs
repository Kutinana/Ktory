using System;
using System.Collections.Generic;

namespace Ktory.Core.Runtime
{
    public enum PresentationDeliveryKind
    {
        AdvanceRequested,
        FastForwardRequested,
        HideRequested,
        BeatChanged,
        PresentationsChanged,
        TurnCompleted,
        LanguageRefreshed,
        BatchAdvanceLimitReached
    }

    /// <summary>A notification captured at its original position in the operation.</summary>
    public sealed class PresentationDelivery
    {
        public PresentationDeliveryKind Kind { get; }
        public PresentationToken? Token { get; }
        public TurnResult? Turn { get; }
        public ExecutionStatus? Status { get; }
        public IReadOnlyList<LanePresentation>? Presentations { get; }
        public int? AdvanceCount { get; }

        internal PresentationDelivery(PresentationDeliveryKind kind, PresentationToken? token = null,
            TurnResult? turn = null, ExecutionStatus? status = null,
            IReadOnlyList<LanePresentation>? presentations = null, int? advanceCount = null)
        {
            Kind = kind;
            Token = token;
            Turn = turn;
            Status = status;
            Presentations = presentations;
            AdvanceCount = advanceCount;
        }
    }

    /// <summary>Ordered data produced by one synchronous presentation policy operation.</summary>
    public sealed class PresentationResult
    {
        internal static PresentationResult Empty { get; } = new PresentationResult();

        private List<PresentationDelivery>? _deliveries;
        public IReadOnlyList<PresentationDelivery> Deliveries { get; private set; } = Array.Empty<PresentationDelivery>();

        internal PresentationResult() { }

        internal void Add(PresentationDelivery delivery)
        {
            if (_deliveries == null)
            {
                _deliveries = new List<PresentationDelivery>();
                Deliveries = _deliveries.AsReadOnly();
            }
            _deliveries.Add(delivery);
        }

        internal void AddTurn(TurnResult turn, PresentationToken token) =>
            Add(new PresentationDelivery(PresentationDeliveryKind.TurnCompleted, token, turn));

        internal void AttachTo(Exception error)
        {
            if (!error.Data.IsReadOnly) error.Data[typeof(PresentationResult)] = this;
        }

        /// <summary>Retrieves policy deliveries made before a sequencer operation threw.
        /// The failing turn itself is available through TurnResult.FromException.</summary>
        public static PresentationResult? FromException(Exception error) =>
            error.Data[typeof(PresentationResult)] as PresentationResult;
    }
}
