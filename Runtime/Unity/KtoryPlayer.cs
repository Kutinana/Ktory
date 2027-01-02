using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using Ktory.Core.Common;
using System.Linq;
using Ktory.Core.Runtime;
using UnityEngine;
#if UNITY_EDITOR
using Ktory.Unity.Debugging;
#endif

namespace Ktory.Unity
{
    /// <summary>UI-independent Main input, ordered multi-track outputs, and session lifetime.</summary>
    public sealed class KtoryPlayer : MonoBehaviour
#if UNITY_EDITOR
        , IKtoryDebugTarget, IKtoryLaneDebugTarget, IKtorySecondaryLanguageDebugTarget
#endif
    {
        /// <summary>Routes a named auxiliary track or the default surface.</summary>
        [Serializable]
        public sealed class TrackPresenter
        {
            /// <summary>Empty matches otherwise unrouted auxiliary tracks.</summary>
            public string trackName = "";
            /// <summary>Target presentation surface.</summary>
            public KtoryLinePresenter presenter = null!;
        }

        /// <summary>Imported narrative asset.</summary>
        public TextAsset script = null!;
        /// <summary>Optional imported Ktory project asset.</summary>
        public KtoryProjectAsset project = null!;
        /// <summary>Empty starts the root section.</summary>
        public string entryLabel = "";
        /// <summary>Empty follows the script default.</summary>
        public string primaryLanguage = "";
        /// <summary>Empty disables secondary output.</summary>
        public string secondaryLanguage = "";
        /// <summary>Start automatically on Start.</summary>
        public bool playOnStart = true;
        /// <summary>Main text surface.</summary>
        public KtoryLinePresenter mainLinePresenter = null!;
        /// <summary>Main choice surface.</summary>
        public KtoryChoicePresenter choicePresenter = null!;
        /// <summary>Named auxiliary surfaces and optional default.</summary>
        public List<TrackPresenter> trackPresenters = new List<TrackPresenter>();
        /// <summary>Project tag receivers in dispatch order.</summary>
        public KtoryTagHandler[] tagHandlers = Array.Empty<KtoryTagHandler>();
        /// <summary>Uniquely named project clock sources.</summary>
        public KtoryClockSource[] clockSources = Array.Empty<KtoryClockSource>();
        /// <summary>Policy for conditions that Core cannot resolve from its variables.</summary>
        public UnknownConditionMode conditionMode = UnknownConditionMode.AskHost;
        /// <summary>Optional synchronous game-side handler for an evaluation request.</summary>
        public Func<EvaluationRequest, bool>? EvaluateCondition { get; set; }
        /// <summary>Disable automatic frame ticking for deterministic hosts/tests.</summary>
        public bool manualTick;
        /// <summary>Subscribe before Play to opt into Stage Standard v1. Frames contain target state and new actions only.</summary>
        public event Action<string>? StageFrame;

        /// <summary>Read project presets by target from a StageFrame. Built-in presets need no extra decoding.</summary>
        public static IReadOnlyDictionary<string, ParameterizedValue> ReadCustomAnimations(string frameJson)
        {
            var values = new Dictionary<string, ParameterizedValue>(StringComparer.Ordinal);
            var animations = SnapshotJson.Read(frameJson).FindField("animations");
            if (animations != null)
                foreach (var animation in animations.Elements())
                    if (animation.FindField("custom") is SnapshotJson value)
                        values[animation.Str("target")] = (ParameterizedValue)NativeProjection.ReadArgument(value, false);
            return values;
        }

        /// <summary>Accepted Main click or choice, before the next frame is presented.</summary>
        public event Action? StageSkip;
        /// <summary>Disable automatic transition delays on the next Play or LoadSnapshot.</summary>
        public bool ReduceStageMotion { get; set; }
        /// <summary>Natural execution end; final display lifetimes may continue.</summary>
        public event Action? Completed;
        /// <summary>Explicit session stop or disable.</summary>
        public event Action? Stopped;
        /// <summary>Parsing, execution or presentation failure; session has already stopped.</summary>
        public event Action<Exception>? Error;
        /// <summary>True while an execution or retained display session exists.</summary>
        public bool HasSession => _seq != null && !string.IsNullOrEmpty(_seq.CurrentSessionId);
        /// <summary>
        /// True while any routed Main or auxiliary display has an unexpired finite lifetime,
        /// including while it prints before the countdown begins. This can outlast Completed.
        /// </summary>
        public bool HasPendingDisplayLifetime
        {
            get
            {
                foreach (var display in _displays.Values)
                    if (display.Presenter != null && display.HasDuration && !display.Hidden)
                        return true;
                return false;
            }
        }
        /// <summary>True when the visible Main line has finished printing and waits for player input.</summary>
        public bool AwaitingAdvance
        {
            get
            {
                if (_seq == null || !isActiveAndEnabled || _seq.Status != ExecutionStatus.SuspendedAtBeat) return false;
                var token = _seq.CurrentPresentationToken;
                var current = _seq.GetPresentation(token);
                if (current == null || current.Choice != null ||
                    !_displays.TryGetValue(current.LaneId, out var display) ||
                    display.Line.Token != token || !display.Finished || display.Hidden) return false;
                return _seq.ReadyForInput;
            }
        }
        /// <summary>Read-only session observation; use player commands for mutation.</summary>
        public KtorySequencer? CurrentSequencer => _seq;
        private const int PolicyBatchLimit = 64;
        private KtorySequencer? _seq;
        private readonly Dictionary<string, double?> _samples = new Dictionary<string, double?>(StringComparer.Ordinal);
        private bool _busy, _completed, _stopRequested;
        private int _manualFrame, _lastInputFrame = int.MinValue;
        private int _clockStartFrame = -1;
        private double _clockStartTime;
        private readonly HashSet<string> _warnings = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        private readonly Dictionary<string, Display> _displays = new Dictionary<string, Display>();
        private readonly List<PresentationToken> _release = new List<PresentationToken>();
        private readonly List<Display> _oldDisplays = new List<Display>();
        private readonly List<Display> _newDisplays = new List<Display>();
        private readonly HashSet<KtoryLinePresenter> _visualPresenters = new HashSet<KtoryLinePresenter>();
        private sealed class Display
        {
            public KtoryLine Line = null!;
            public KtoryLinePresenter? Presenter;
            public bool HasDuration, Hidden;
            public bool Finished;
        }
#if UNITY_EDITOR
        private KtoryDebugRegistration? _registration;
#endif
        private static string? Locale(string? value) => string.IsNullOrWhiteSpace(value) ? null : value;
        private void Start() { if (playOnStart && !HasSession) Play(); }
        private void Update()
        {
            if (manualTick) return;
            float delta = Time.unscaledDeltaTime;
            if (_clockStartFrame >= 0)
            {
                // Unity's frame delta can include loading that preceded Play or LoadSnapshot.
                if (_clockStartFrame == Time.frameCount) delta = 0;
                else
                {
                    delta = Math.Min(delta, (float)(Time.realtimeSinceStartupAsDouble - _clockStartTime));
                    _clockStartFrame = -1;
                }
            }
            Tick(delta);
        }
        private void OnDisable() => Stop();

        /// <summary>Start the configured script at its configured entry.</summary>
        public void Play() => BeginPlayback(script, project, entryLabel);
        /// <summary>Replace the current session with a new script and entry.</summary>
        public void Play(TextAsset source, string label = "") => BeginPlayback(source, null, label);

        public void Play(KtoryProjectAsset source, string label = "")
        {
            if (!isActiveAndEnabled || _busy) return;
            if (source == null) throw new ArgumentNullException(nameof(source));
            BeginPlayback(script, source, label);
        }

        private void BeginPlayback(TextAsset source, KtoryProjectAsset? projectSource, string label)
        {
            if (!isActiveAndEnabled) return;
            Run(() =>
            {
                ResetSession();
                script = source;
                project = projectSource!;
                entryLabel = label;
                var sequencer = CreateSequencer();
                AttachSequencer(sequencer);
                if (StageFrame != null) sequencer.EnableStage(ReduceStageMotion, null);
                Consume(sequencer.Start(project != null ? null : Locale(entryLabel), Locale(primaryLanguage), Locale(secondaryLanguage)));
                if (!_stopRequested && clockSources.Length > 0 && sequencer.Status != ExecutionStatus.Completed)
                    Consume(sequencer.UpdateClocks(0, ReadClockPositions(), sequencer.CurrentSessionId));
                SynchronizePolicy();
                StartAutomaticClock();
            });
        }

        /// <summary>Returns the Core state for the host to store alongside its game state.</summary>
        public string SaveSnapshot()
        {
            if (_busy || !HasSession)
                throw new KtoryControlFlowException("Saving requires an idle player with an active session.");
            return _seq!.ExportSnapshot();
        }

        /// <summary>Persistent Stage targets only. Store with SaveSnapshot when StageFrame is enabled.</summary>
        public string SaveStageState()
        {
            if (_busy || !HasSession || StageFrame == null)
                throw new KtoryControlFlowException("Saving Stage requires an idle player with an active stage.");
            return _seq!.StageSnapshot();
        }

        /// <summary>Restores against the configured script and returns whether its fingerprint changed.</summary>
        public bool LoadSnapshot(string snapshot) => LoadSnapshot(snapshot, null);

        /// <summary>Restore optional persistent Stage state alongside the story, without dispatching entry actions.</summary>
        public bool LoadSnapshot(string snapshot, string? stageState)
        {
            if (_busy || !isActiveAndEnabled)
                throw new KtoryControlFlowException("Loading requires an idle, enabled player.");
            var sequencer = CreateSequencer();
            SnapshotRestoreResult result;
            try
            {
                if (StageFrame != null) sequencer.EnableStage(ReduceStageMotion, stageState);
                sequencer.SetLanguageOutput(Locale(primaryLanguage), Locale(secondaryLanguage));
                var migration = KtoryReleases.Find(sequencer, snapshot, project != null ? (UnityEngine.Object)project : script);
                result = sequencer.RestoreReleaseSnapshot(snapshot, migration);
            }
            catch { sequencer.Dispose(); throw; }
            Run(() =>
            {
                ResetSession(clearEffects: false);
                _lastInputFrame = int.MinValue;
                AttachSequencer(sequencer);
                Consume(result.Turn);
                SynchronizePolicy();
                StartAutomaticClock();
            }, settleNewDisplays: false);
            return result.ScriptChanged;
        }

        private KtorySequencer CreateSequencer()
        {
            if (project != null)
            {
                var projectSequencer = KtorySequencer.FromProject(project.Request(Locale(entryLabel)));
                projectSequencer.ConditionMode = conditionMode;
                return projectSequencer;
            }
            if (script == null) throw new ArgumentNullException(nameof(script));
            return new KtorySequencer(script.text) { ConditionMode = conditionMode };
        }

        private void StartAutomaticClock()
        {
            _clockStartFrame = Time.frameCount;
            _clockStartTime = Time.realtimeSinceStartupAsDouble;
        }

        private void AttachSequencer(KtorySequencer sequencer)
        {
            _seq = sequencer;
#if UNITY_EDITOR
            if (Application.isPlaying) _registration = KtoryDebugRegistry.Register(this);
#endif
        }

        /// <summary>Invalidate tokens and clear all display/effect state.</summary>
        public void Stop()
        {
            if (_busy) { _stopRequested = true; return; }
            if (!HasSession) return;
            Run(() => _stopRequested = true);
        }

        /// <summary>Raw player click, limited to one input per frame and the current Main token.</summary>
        public void Advance()
        {
            if (HasSession) Advance(_seq!.CurrentPresentationToken);
        }

        private bool TakeInput()
        {
            int frame = manualTick ? _manualFrame : Time.frameCount;
            if (_lastInputFrame == frame) return false;
            _lastInputFrame = frame;
            return true;
        }

        private void Advance(PresentationToken token)
        {
            if (!HasSession || _seq!.GetPresentation(token) == null || _busy || !isActiveAndEnabled || !TakeInput()) return;
            Run(() =>
            {
                var result = _seq!.Policy("advance", token);
                if (StageFrame != null && (token != _seq.CurrentPresentationToken ||
                    result.Deliveries.Any(d => d.Kind == PresentationDeliveryKind.FastForwardRequested)))
                    StageSkip?.Invoke();
                ConsumePolicyBatch(result);
            });
        }

        private void Submit(string id, PresentationToken token)
        {
            if (!HasSession || _busy || !isActiveAndEnabled) return;
            var menu = _seq!.GetPresentation(token)?.Choice;
            if (menu == null) return;
            foreach (var option in menu.Options)
                if (option.Id == id && option.CanSelect)
                {
                    if (TakeInput()) Run(() =>
                    {
                        StageSkip?.Invoke();
                        Consume(_seq.SubmitChoice(id, token));
                        SynchronizePolicy();
                    });
                    return;
                }
        }

        /// <summary>Update primary/secondary output without replaying effects or restarting hold timers.</summary>
        public void SetLanguages(string primary, string secondary)
        {
            Run(() =>
            {
                primaryLanguage = primary ?? ""; secondaryLanguage = secondary ?? "";
                if (!HasSession) return;
                Consume(_seq!.SetLanguageOutput(Locale(primaryLanguage), Locale(secondaryLanguage), _seq.CurrentPresentationToken));
                ConsumePolicy(_seq!.Policy("refresh"));
            }, settleNewDisplays: false);
        }

        /// <summary>Overrides both output locales for a section in the current session.</summary>
        public void SetSectionLanguages(string section, string primary, string? secondary)
        {
            Run(() =>
            {
                if (!HasSession) return;
                Consume(_seq!.SetSectionLanguageOutput(section, primary, Locale(secondary), _seq.CurrentPresentationToken));
                ConsumePolicy(_seq!.Policy("refresh"));
            }, settleNewDisplays: false);
        }

        /// <summary>Restores the section's script settings and global preferences.</summary>
        public void ClearSectionLanguages(string section)
        {
            Run(() =>
            {
                if (!HasSession) return;
                Consume(_seq!.ClearSectionLanguageOutput(section, _seq.CurrentPresentationToken));
                ConsumePolicy(_seq!.Policy("refresh"));
            }, settleNewDisplays: false);
        }

        /// <summary>Advance physical time once. New outputs never receive the preceding frame's delta.</summary>
        public void Tick(float deltaTime)
        {
            if (!HasSession || !isActiveAndEnabled) return;
            Run(null, tickDelta: deltaTime);
        }

        private void TickSession(float deltaTime)
        {
            if (float.IsNaN(deltaTime) || float.IsInfinity(deltaTime) || deltaTime < 0)
                throw new ArgumentOutOfRangeException(nameof(deltaTime));
            _manualFrame++;
            _oldDisplays.Clear();
            _oldDisplays.AddRange(_displays.Values);
            var oldMain = _seq!.CurrentPresentationToken;
            TickVisuals(deltaTime);
            // The end panel observes expired displays in this frame, and game clocks
            // are sampled after handlers have advanced their own state.
            bool split = HasPendingDisplayLifetime && tagHandlers.Length > 0;
            if (split) ConsumePolicy(_seq.Tick(deltaTime, null, TickPhase.Displays));
            foreach (var handler in tagHandlers) if (handler != null) handler.Tick(deltaTime);
            var result = _seq.Tick(deltaTime, ReadClockPositions(), split ? TickPhase.Session : TickPhase.All);
            bool resumeTiming = _seq.ResumeTiming;
            ConsumePolicyBatch(result);
            if (resumeTiming && !_stopRequested)
            {
                SynchronizePolicy();
                if (!_stopRequested && _seq.GetPresentation(oldMain) != null)
                    ConsumePolicyBatch(_seq.Policy("timing", oldMain, ("delta", (double)deltaTime)));
            }
            foreach (var display in _oldDisplays)
                if (IsCurrent(display) && !display.Finished && !display.Hidden &&
                    (display.Presenter == null || display.Presenter.Tick(deltaTime))) Finish(display);
        }

        private void TickVisuals(float deltaTime)
        {
            _visualPresenters.Clear();
            if (mainLinePresenter != null) _visualPresenters.Add(mainLinePresenter);
            foreach (var route in trackPresenters)
                if (route.presenter != null) _visualPresenters.Add(route.presenter);
            foreach (var presenter in _visualPresenters) presenter.TickVisuals(deltaTime);
            _visualPresenters.Clear();
        }

        private bool IsCurrent(Display display) =>
            _displays.TryGetValue(display.Line.TrackId, out var current) && ReferenceEquals(current, display);

        private void Finish(Display display)
        {
            if (display.Finished || !IsCurrent(display)) return;
            display.Finished = true;
            if (display.HasDuration) ConsumePolicy(_seq!.Policy("displayFinished", display.Line.Token));
            if (!_stopRequested && display.Line.IsMain && _seq!.GetPresentation(display.Line.Token) != null)
                ConsumePolicyBatch(_seq!.Policy("printed", display.Line.Token));
        }

        private void Reveal(PresentationToken token)
        {
            foreach (var display in new List<Display>(_displays.Values))
                if (display.Line.Token == token)
                {
                    display.Presenter?.RevealImmediately();
                    display.Finished = true;
                    if (display.HasDuration) ConsumePolicy(_seq!.Policy("displayFinished", token));
                    break; // Core click handler completes its own printing phase.
                }
        }

        /// <summary>Resumes a pending decision when evaluation is handled asynchronously by the game.</summary>
        public void ProvideEvaluations(string sessionId, IReadOnlyDictionary<long, bool> answers)
        {
            if (!HasSession || !isActiveAndEnabled) return;
            Run(() =>
            {
                Consume(_seq!.ProvideEvaluations(sessionId, answers));
                SynchronizePolicy();
            });
        }

        private Dictionary<string, double?> ReadClockPositions()
        {
            _samples.Clear();
            foreach (var clock in clockSources)
            {
                if (clock == null) continue;
                try
                {
                    var value = clock.ReadPosition();
                    if (value.HasValue && (double.IsNaN(value.Value) || double.IsInfinity(value.Value)))
                        throw new InvalidOperationException("The position must be finite.");
                    _samples[clock.SourceName] = value;
                }
                catch (Exception error)
                {
                    _samples[clock.SourceName] = null;
                    Warn("clock-read:" + clock.SourceName, $"Clock source '{clock.SourceName}': {error.Message}");
                }
            }
            return _samples;
        }

        private void Hide(PresentationToken token)
        {
            foreach (var display in _displays.Values)
                if (display.Line.Token == token && !display.Hidden)
                {
                    display.Hidden = true;
                    display.Presenter?.Hide();
                    _release.Add(token);
                    return;
                }
        }

        private void SynchronizePolicy()
        {
            if (!_stopRequested) ConsumePolicyBatch(_seq!.Policy("sync"));
        }

        private void ConsumePolicyBatch(PresentationResult result)
        {
            for (int i = 0; ; i++)
            {
                ConsumePolicy(result);
                if (_stopRequested || !_seq!.Deferred || i + 1 >= PolicyBatchLimit) return;
                result = _seq.Policy("sync");
            }
        }

        private void ConsumePolicy(PresentationResult result)
        {
            foreach (var delivery in result.Deliveries)
            {
                if (_stopRequested) return;
                if (delivery.Kind == PresentationDeliveryKind.FastForwardRequested && delivery.Token is PresentationToken token)
                    Reveal(token);
                if (delivery.Kind == PresentationDeliveryKind.HideRequested && delivery.Token is PresentationToken hidden)
                    Hide(hidden);
                if (delivery.Turn is TurnResult turn)
                {
                    Consume(turn);
                    // An evaluation answer can establish the next beat after the policy operation returned.
                    // Queue any new directive for this batch and leave its effects to the next turn.
                    if (!_stopRequested && turn.EvaluationRequests.Count > 0 && _seq!.Status != ExecutionStatus.WaitingForEvaluation)
                        _seq!.Policy("prepare");
                }
            }
        }

        private void Consume(TurnResult turn)
        {
            while (true)
            {
                Deliver(turn);
                var evaluator = EvaluateCondition;
                if (_stopRequested || evaluator == null || turn.EvaluationRequests.Count == 0) return;

                var sessionId = _seq!.CurrentSessionId;
                var answers = new Dictionary<long, bool>();
                foreach (var request in turn.EvaluationRequests)
                {
                    answers.Add(request.RequestId, evaluator(request));
                    if (_stopRequested) return;
                }
                turn = _seq.ProvideEvaluations(sessionId, answers);
            }
        }

        private void Deliver(TurnResult turn)
        {
#if UNITY_EDITOR
            _registration?.Record(turn);
#endif
            foreach (var delivery in turn.Deliveries)
            {
                if (_stopRequested) break;
                if (delivery.StageFrame != null) StageFrame?.Invoke(delivery.StageFrame);
                switch (delivery.Kind)
                {
                    case TurnDeliveryKind.Output: Render(turn.Outputs[delivery.Index]); break;
                    case TurnDeliveryKind.LaneTags: Dispatch(turn.LaneTagDispatches[delivery.Index]); break;
                    case TurnDeliveryKind.ClockReset: ResetClockSource(turn.ClockResetRequests[delivery.Index]); break;
                }
            }
        }

        private void ResetClockSource(ClockResetRequest request)
        {
            foreach (var clock in clockSources)
            {
                if (clock == null || clock.SourceName != request.SourceName) continue;
                try { clock.ResetPosition(); }
                catch (Exception error) { Warn("clock-reset:" + request.SourceName, $"Clock reset '{request.SourceName}': {error.Message}"); }
            }
        }

        private void Dispatch(LaneTagDispatch dispatch)
        {
            var ctx = new KtoryTagContext(dispatch, this);
            foreach (var tag in dispatch.Tags)
            {
                bool claimed = false;
                foreach (var handler in tagHandlers)
                    if (handler != null)
                        foreach (var name in handler.TagNames)
                            if (string.Equals(name, tag.Name, StringComparison.OrdinalIgnoreCase))
                            { handler.Handle(tag, ctx); claimed = true; break; }
                if (!claimed && !IsPolicyTag(tag.Name)) Warn("tag:" + tag.Name, $"Unhandled tag .{tag.Name} at line {dispatch.LineNumber}.");
            }
        }

        private static bool IsPolicyTag(string name) => BuiltinTags.Contains(name);

        internal void Warn(string key, string message)
        {
#if UNITY_EDITOR
            if (_warnings.Add(key)) Debug.LogWarning(message, this);
#endif
        }

        private KtoryLinePresenter? Route(KtoryLine line)
        {
            if (line.IsMain) return mainLinePresenter;
            KtoryLinePresenter? fallback = null;
            foreach (var route in trackPresenters)
            {
                if (string.IsNullOrEmpty(route.trackName)) fallback = route.presenter;
                else if (route.trackName == line.TrackName) return route.presenter;
            }
            if (fallback == null) Warn("track:" + line.TrackName, $"No presenter for auxiliary track '{line.TrackName}' (line {line.Payload.LineNumber}).");
            return fallback;
        }

        private void Retire(string trackId)
        {
            if (!_displays.TryGetValue(trackId, out var old)) return;
            _displays.Remove(trackId);
            old.Presenter?.Retire();
            _release.Add(old.Line.Token);
        }

        private void Render(StoryOutput output)
        {
            if (output.Kind == StoryOutputKind.TrackEnded || output.Kind == StoryOutputKind.SessionEnded) return;
            bool entered = output.Kind == StoryOutputKind.Content;
            bool fresh = entered || output.Kind == StoryOutputKind.SnapshotRestored;
            if (fresh)
            {
                Retire(output.TrackId);
                if (output.IsMain) choicePresenter?.Clear();
            }
            if (output.Choice != null && (fresh || output.LanguageChange != LanguageRefreshChange.Unchanged))
            {
                var token = output.Token;
                choicePresenter?.Show(output.Choice, id => Submit(id, token));
            }
            if (output.Payload == null) return;
            var line = new KtoryLine(output);
            if (entered)
                foreach (var handler in tagHandlers) if (handler != null) handler.OnBeat(line);
            if (output.Payload.StepType != StepType.Text || !output.Payload.HasDisplayText) return;
            if (!fresh)
            {
                if (_displays.TryGetValue(output.TrackId, out var existing) && existing.Line.Token == output.Token)
                {
                    existing.Line = line;
                    if (line.LanguageChange != LanguageRefreshChange.Unchanged) existing.Presenter?.Refresh(line);
                    if (line.LanguageChange == LanguageRefreshChange.PrimaryChanged && !existing.Finished)
                    {
                        // Complete only the display lifetime here. The timing policy refreshes
                        // after Core returns, without draining automatic advances.
                        existing.Finished = true;
                        if (existing.HasDuration) ConsumePolicy(_seq!.Policy("displayFinished", line.Token));
                    }
                }
                return;
            }
            var presenter = Route(line);
            // A shared fallback surface shows the most recent delivered auxiliary statement.
            if (presenter != null)
                foreach (var other in new List<Display>(_displays.Values))
                    if (other.Presenter == presenter) Retire(other.Line.TrackId);
            var display = new Display { Line = line, Presenter = presenter,
                HasDuration = output.Payload.Tags.Any(tag => string.Equals(tag.Name, BuiltinTags.Duration, StringComparison.OrdinalIgnoreCase)) };
            _displays.Add(line.TrackId, display);
            presenter?.Show(line);
            _newDisplays.Add(display);
        }

        // A just-delivered instant line has already finished printing. Tick it with zero,
        // never the preceding frame's delta; do not recursively settle an unlimited AUTO chain.
        private void SettleNewDisplays()
        {
            var ready = _newDisplays.ToArray();
            _newDisplays.Clear();
            foreach (var display in ready)
                if (IsCurrent(display) && !display.Finished &&
                    (display.Presenter == null || display.Presenter.Tick(0))) Finish(display);
        }

        private void Run(Action? action, bool settleNewDisplays = true, float? tickDelta = null)
        {
            if (_busy) return;
            _busy = true;
            bool ended = false;
            bool stopped = false;
            Exception? failure = null;
            try
            {
                if (tickDelta.HasValue) TickSession(tickDelta.Value);
                else action!();
                if (!_stopRequested && settleNewDisplays) SettleNewDisplays();
                if (_stopRequested) { ResetSession(); stopped = true; }
                foreach (var token in _release) _seq?.ReleaseOutput(token);
                _release.Clear();
                if (HasSession && !_completed && _seq!.Status == ExecutionStatus.Completed)
                { _completed = true; ended = true; }
            }
            catch (Exception error)
            {
                failure = error;
#if UNITY_EDITOR
                if (_registration != null)
                {
                    var partial = PresentationResult.FromException(error);
                    if (partial != null)
                        foreach (var delivery in partial.Deliveries)
                            if (delivery.Turn is TurnResult turn) _registration.Record(turn);
                    var failedTurn = TurnResult.FromException(error);
                    if (failedTurn != null) _registration.Record(failedTurn);
                    else KtoryDebugRegistry.ReportError(_registration, error);
                }
#endif
                try { ResetSession(); }
                catch (Exception cleanup) { Debug.LogException(cleanup, this); }
                Debug.LogException(error, this);
            }
            finally { _busy = false; _stopRequested = false; }
            if (failure != null) Emit(Error, failure);
            else if (stopped) Emit(Stopped);
            else if (ended) Emit(Completed);
        }

        private void Emit(Action? callback)
        {
            if (callback == null) return;
            foreach (Action listener in callback.GetInvocationList())
                try { listener(); }
                catch (Exception error) { Debug.LogException(error, this); }
        }

        private void Emit(Action<Exception>? callback, Exception value)
        {
            if (callback == null) return;
            foreach (Action<Exception> listener in callback.GetInvocationList())
                try { listener(value); }
                catch (Exception error) { Debug.LogException(error, this); }
        }

        private void ResetSession(bool clearEffects = true)
        {
            var previous = _seq;
            _seq = null;
            try { previous?.Detach(); }
            finally
            {
#if UNITY_EDITOR
                _registration?.Dispose(); _registration = null;
#endif
                _completed = false;
                _displays.Clear(); _oldDisplays.Clear(); _newDisplays.Clear(); _release.Clear();
                mainLinePresenter?.Clear(); choicePresenter?.Clear();
                foreach (var route in trackPresenters) route.presenter?.Clear();
                if (clearEffects)
                    foreach (var handler in tagHandlers) if (handler != null) handler.Clear();
            }
        }

#if UNITY_EDITOR
        /// <inheritdoc/>
        UnityEngine.Object IKtoryDebugTarget.Owner => this;
        /// <inheritdoc/>
        string IKtoryDebugTarget.DisplayName => name;
        /// <inheritdoc/>
        TextAsset IKtoryDebugTarget.SourceAsset => script;
        /// <inheritdoc/>
        KtorySequencer IKtoryDebugTarget.Sequencer => _seq!;
        /// <inheritdoc/>
        PresentationController? IKtoryDebugTarget.Presentation => _seq?.Timing("root");
        /// <inheritdoc/>
        bool IKtoryDebugTarget.FollowsDefaultLanguage => Locale(primaryLanguage) == null;
        /// <inheritdoc/>
        string? IKtoryDebugTarget.InputBlockReason => isActiveAndEnabled ? null : "Player disabled";
        /// <inheritdoc/>
        void IKtoryDebugTarget.RequestAdvance(long id)
        { if (HasSession) Advance(new PresentationToken(_seq!.CurrentSessionId, id)); }
        /// <inheritdoc/>
        void IKtoryDebugTarget.SubmitChoice(string id, long presentationId)
        { if (HasSession) Submit(id, new PresentationToken(_seq!.CurrentSessionId, presentationId)); }
        /// <inheritdoc/>
        void IKtoryDebugTarget.SetLanguage(string? locale) => SetLanguages(locale ?? "", secondaryLanguage);
        /// <inheritdoc/>
        void IKtoryDebugTarget.Restart() => Play();
        /// <inheritdoc/>
        void IKtorySecondaryLanguageDebugTarget.SetSecondaryLanguage(string? locale) => SetLanguages(primaryLanguage, locale ?? "");
        /// <inheritdoc/>
        PresentationController? IKtoryLaneDebugTarget.GetPresentationController(string laneId) => _seq?.Timing(laneId);
        /// <inheritdoc/>
        void IKtoryLaneDebugTarget.RequestAdvance(PresentationToken token) => Advance(token);
        /// <inheritdoc/>
        void IKtoryLaneDebugTarget.SubmitChoice(string id, PresentationToken token) => Submit(id, token);
#endif
    }
}

