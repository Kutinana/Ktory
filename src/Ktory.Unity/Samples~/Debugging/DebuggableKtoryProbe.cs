#nullable enable
using System;
using System.Collections.Generic;
using Ktory.Core.Parser;
using Ktory.Unity;
using Ktory.Core.Runtime;
using UnityEngine;
#if UNITY_EDITOR
using Ktory.Unity.Debugging;
#endif

// Minimal logging host to demonstrate wiring. Adapt these interfaces to your real player;
// do not create a second sequencer alongside an existing game session.
public sealed class DebuggableKtoryProbe : MonoBehaviour
#if UNITY_EDITOR
    , IKtoryDebugTarget, IKtorySecondaryLanguageDebugTarget, IKtoryLaneDebugTarget
#endif
{
    [SerializeField] private TextAsset script = null!;
    [SerializeField] private KtoryClockSource[] clockSources = Array.Empty<KtoryClockSource>();
    private KtorySequencer _sequencer = null!;
    private MultiTrackPresentationController _presentations = null!;
    private readonly Dictionary<string, DisplayLifetimeController> _displays = new Dictionary<string, DisplayLifetimeController>();
    private string? _lastLoggedStatus;
    private string? _requestedLocale;
    private string? _secondaryLocale;
#if UNITY_EDITOR
    private KtoryDebugRegistration? _registration;
    public UnityEngine.Object Owner => this;
    public string DisplayName => name;
    public TextAsset SourceAsset => script;
    public KtorySequencer Sequencer => _sequencer;
    public PresentationController? Presentation => GetDefaultPresentation();
    public bool FollowsDefaultLanguage => _requestedLocale == null;
    public string? InputBlockReason => isActiveAndEnabled ? null : "Player disabled";
#endif

    private void OnEnable()
    {
        if (script == null) return;
        _sequencer = new KtorySequencer(KtoryParser.Parse(script.text))
        {
            ConditionMode = UnknownConditionMode.TreatUnknownAsFalse
        };
        _presentations = new MultiTrackPresentationController(_sequencer);
#if UNITY_EDITOR
        _registration = KtoryDebugRegistry.Register(this);
#endif
        Restart();
    }

    private void OnDisable()
    {
        _sequencer?.InvalidateSession();
        _displays.Clear();
#if UNITY_EDITOR
        _registration?.Dispose();
        _registration = null;
#endif
    }

    private void Update()
    {
        if (_presentations == null) return;
        // Display lifetimes outlive execution; outputs created by this tick start at zero.
        foreach (var display in _displays.Values) Consume(display.Update(Time.unscaledDeltaTime));
        var token = _sequencer.CurrentPresentationToken;
        if (_sequencer.Status != ExecutionStatus.Completed && _sequencer.Status != ExecutionStatus.Error)
        {
            var samples = new Dictionary<string, double?>(StringComparer.Ordinal);
            foreach (var clock in clockSources)
                if (clock != null) samples[clock.SourceName] = clock.ReadPosition();
            Consume(_sequencer.UpdateClocks(Time.unscaledDeltaTime, samples, token.SessionId));
            Consume(_presentations.Synchronize());
            Consume(_sequencer.GetPresentation(token) != null
                ? _presentations.UpdatePresentation(Time.unscaledDeltaTime, token)
                : _presentations.Synchronize());
        }
        // This probe has no typewriter. Each token comes from the lane whose text finished;
        // a real renderer instead captures CapturePrintingCompletion(laneId) per job.
        foreach (var lane in _sequencer.GetActivePresentations())
            if (GetPresentationController(lane.LaneId)?.Phase == PresentationPhase.Printing)
                Consume(_presentations.NotifyPrintingFinished(lane.Token));
    }

    public PresentationController? GetPresentationController(string laneId) => _presentations.GetController(laneId);

    private void Consume(PresentationResult result)
    {
        foreach (var delivery in result.Deliveries)
        {
            switch (delivery.Kind)
            {
                case PresentationDeliveryKind.TurnCompleted:
                    Consume(delivery.Turn!);
                    break;
                case PresentationDeliveryKind.PresentationsChanged:
                case PresentationDeliveryKind.FastForwardRequested:
                    Render(delivery.Status);
                    break;
                case PresentationDeliveryKind.HideRequested:
                    Debug.Log($"Hide display content {delivery.Token?.PresentationId}", this);
                    break;
            }
        }
    }

    private void Consume(TurnResult turn)
    {
#if UNITY_EDITOR
        _registration?.Record(turn);
#endif
        foreach (var delivery in turn.Deliveries)
        {
            switch (delivery.Kind)
            {
                case TurnDeliveryKind.Output:
                    HandleOutput(turn.Outputs[delivery.Index]);
                    break;
                case TurnDeliveryKind.LaneTags:
                    var dispatch = turn.LaneTagDispatches[delivery.Index];
                    foreach (var tag in dispatch.Tags) Debug.Log($"[{dispatch.LaneName}] {tag}", this);
                    break;
                case TurnDeliveryKind.ClockReset:
                    var request = turn.ClockResetRequests[delivery.Index];
                    foreach (var clock in clockSources)
                        if (clock != null && clock.SourceName == request.SourceName) clock.ResetPosition();
                    break;
            }
        }
    }

    private PresentationController? GetDefaultPresentation()
    {
        var active = _sequencer.GetActivePresentations();
        foreach (var lane in active)
            if (lane.RequiresInput) return GetPresentationController(lane.LaneId);
        return active.Count == 1 ? GetPresentationController(active[0].LaneId) : null;
    }

    // Legacy editor commands execute synchronously. Queued game UI always captures a full token.
    public void RequestAdvance(long expectedPresentationId) =>
        RequestAdvance(new PresentationToken(_sequencer.CurrentSessionId, expectedPresentationId));

    public void RequestAdvance(PresentationToken token)
    {
        if (!isActiveAndEnabled) return;
        // Apply the game's own input gates here, in the same method its UI uses.
        Consume(_presentations.HandleUserClick(token));
    }

    public void SubmitChoice(string optionId, long expectedPresentationId) =>
        SubmitChoice(optionId, new PresentationToken(_sequencer.CurrentSessionId, expectedPresentationId));

    public void SubmitChoice(string optionId, PresentationToken token)
    {
        if (!isActiveAndEnabled) return;
        bool current = _sequencer.GetPresentation(token) != null;
        Consume(_sequencer.SubmitChoice(optionId, token));
        if (!current) return;
        Consume(_presentations.Synchronize());
        Render(); // SubmitChoice entered the first branch beat. Never append Step().
    }

    public void SetLanguage(string? requestedLocale) => SetLanguage(requestedLocale, _sequencer.CurrentPresentationToken);

    public void SetLanguage(string? requestedLocale, PresentationToken token)
    {
        if (!isActiveAndEnabled || !IsCurrentSession(token)) return;
        Consume(_sequencer.SetLanguage(requestedLocale, token));
        _requestedLocale = requestedLocale;
        Consume(_presentations.RefreshLanguage(completePrintingOnLanguageSwitch: false));
    }

    public void SetSecondaryLanguage(string? requestedLocale) =>
        SetSecondaryLanguage(requestedLocale, _sequencer.CurrentPresentationToken);

    public void SetSecondaryLanguage(string? requestedLocale, PresentationToken token)
    {
        if (!isActiveAndEnabled || !IsCurrentSession(token)) return;
        Consume(_sequencer.SetSecondaryLanguage(requestedLocale, token));
        _secondaryLocale = _sequencer.SecondaryLanguage;
        Consume(_presentations.RefreshLanguage(completePrintingOnLanguageSwitch: false));
    }

    private bool IsCurrentSession(PresentationToken token) =>
        !string.IsNullOrEmpty(token.SessionId) && token.SessionId == _sequencer.CurrentSessionId &&
        _sequencer.Status != ExecutionStatus.Error;

    public void Restart()
    {
        _displays.Clear();
        _lastLoggedStatus = null;
        _sequencer.InvalidateSession();
        Consume(_sequencer.Start(requestedLocale: _requestedLocale, secondaryLocale: _secondaryLocale));
        Consume(_presentations.Synchronize()); // New session identity discards all previous queued work.
        Render();
    }

    public Action CapturePrintingCompletion()
    {
        var presentation = GetDefaultPresentation() ??
            throw new InvalidOperationException("Specify the lane for a parallel printing job.");
        return CapturePrintingCompletion(presentation);
    }

    public Action CapturePrintingCompletion(string laneId)
    {
        var presentation = GetPresentationController(laneId) ??
            throw new InvalidOperationException("No active presentation for lane '" + laneId + "'.");
        return CapturePrintingCompletion(presentation);
    }

    private Action CapturePrintingCompletion(PresentationController presentation)
    {
        var manager = _presentations;
        var token = presentation.CurrentPresentationToken;
        return () =>
        {
            if (ReferenceEquals(manager, _presentations) && isActiveAndEnabled)
                Consume(manager.NotifyPrintingFinished(token));
        };
    }

    private void HandleOutput(StoryOutput output)
    {
        if (output.Kind == StoryOutputKind.SessionEnded || output.Kind == StoryOutputKind.TrackEnded)
        {
            Debug.Log($"[{output.TrackName ?? output.TrackId}] {output.Kind}", this);
            return; // Ending execution does not remove a display or stop its duration.
        }
        if (output.Payload != null)
        {
            Debug.Log($"[{output.TrackName ?? output.TrackId}] {output.Payload}", this);
            var secondary = output.Payload.Text.Secondary;
            if (secondary != null) Debug.Log($"Secondary: {secondary.Content}", this);
            if (output.Kind == StoryOutputKind.Content && output.Payload.StepType == StepType.Text && output.Payload.Content.Length > 0)
            {
                if (!_displays.TryGetValue(output.TrackId, out var display))
                {
                    display = new DisplayLifetimeController();
                    _displays.Add(output.TrackId, display);
                }
                Consume(display.Show(output.Payload, output.Token));
                Consume(display.NotifyPrintingFinished(output.Token)); // This logging probe displays the whole text immediately.
            }
        }
        if (output.Choice != null)
            foreach (var option in output.Choice.Options)
                Debug.Log($"[{output.TrackName ?? output.TrackId}] {option}", this);
    }

    private void Render(ExecutionStatus? deliveredStatus = null)
    {
        var status = (deliveredStatus ?? _sequencer.Status).ToString();
        if (_lastLoggedStatus == status) return;
        _lastLoggedStatus = status;
        Debug.Log(status, this);
    }
}
