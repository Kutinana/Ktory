using System;
using System.Collections.Generic;
using System.Linq;
using Ktory.Core.Ast;
using Ktory.Core.Common;
using Ktory.Core.Parser;
using static Ktory.Core.Runtime.NativeProjection;

namespace Ktory.Core.Runtime
{
    // Unity's compatibility facade. The native handle owns all story execution.
    public partial class KtorySequencer : IDisposable
    {
        private uint _handle;
        private bool _disposed;
        private readonly string _source;
        private KtoryFile? _file;
        private SnapshotJson? _debug;
        private SnapshotJson? _executionContext;
        private SessionSnapshotScript? _locations;
        private SnapshotJson ExecutionContext => _executionContext ??= NativeApi.Invoke(_handle, "{\"method\":\"context\"}");
        private LanePresentation[] _active = Array.Empty<LanePresentation>();
        private LanePresentation[] _retained = Array.Empty<LanePresentation>();
        private EvaluationRequest[] _evaluations = Array.Empty<EvaluationRequest>();
        private UnknownConditionMode _mode;
        private int _advanceBudget = 10000, _batchBudget = 10000, _maxLanes = 128;
        public KtoryFile File => _file ??= KtoryParser.Parse(_source);
        public string RequestedLanguage { get; private set; } = "zh";
        public string? DefaultLanguage { get; private set; }
        public string? SecondaryLanguage { get; private set; }
        public ExecutionStatus Status { get; private set; }
        public string CurrentSessionId => CurrentPresentationToken.SessionId ?? "";
        public PresentationToken CurrentPresentationToken { get; private set; }
        public long CurrentPresentationId => CurrentPresentationToken.PresentationId;
        public TextPayload? CurrentPayload { get; private set; }
        public ChoicePayload? CurrentChoice { get; private set; }
        public AutoPolicy? ActiveAutoPolicy => _handle == 0 ? null : LoadAuto(ExecutionContext.Field("auto"));
        public HashSet<string> VisitedItemIds { get; } = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        public int ActiveLoopCount => GetActiveLoopsSnapshot().Count;
        public string CurrentBlockLabel => DebugState.Str("block");
        public string CurrentNodeType => DebugState.Str("node");
        public int CurrentLineNumber => DebugState.Num("line");
        public double ElapsedSeconds => DebugState.Field("elapsed").Double();
        public Stack<CallFrame> CallStack
        {
            get
            {
                var result = new Stack<CallFrame>();
                if (_handle == 0) return result;
                foreach (var frame in ExecutionContext.Field("calls").Elements())
                    result.Push(LoadFrame(_locations ??= new SessionSnapshotScript(File), frame));
                return result;
            }
        }
        public UnknownConditionMode ConditionMode { get => _mode; set { _mode = value; Configure(); } }
        public int MaxInstructionBudgetPerAdvance { get => _advanceBudget; set { _advanceBudget = value; Configure(); } }
        public int MaxInstructionBudgetPerBatch { get => _batchBudget; set { _batchBudget = value; Configure(); } }
        public int MaxActiveLanes { get => _maxLanes; set { _maxLanes = value; Configure(); } }
        internal bool Deferred { get; private set; }
        internal bool ReadyForInput { get; private set; }
        internal bool ResumeTiming { get; private set; }
        internal SnapshotJson DebugState => _debug ??= NativeApi.DebugState(_handle);

        public KtorySequencer(KtoryFile file)
        {
            _file = file ?? throw new ArgumentNullException(nameof(file));
            _source = "";
            var script = NativeScript.Encode(file);
            _handle = NativeApi.Create("");
            try { ReadState(Request("initializeAst", null, ("script", script))); }
            catch { Dispose(); throw; }
        }
        internal KtorySequencer(string source)
        {
            _source = source;
            _handle = NativeApi.Create(source);
            ReadState(DebugState.Field("state"));
        }
        ~KtorySequencer() => Close();
        private void Close()
        {
            if (_handle != 0) { NativeApi.Destroy(_handle); _handle = 0; }
        }
        public void Dispose() { _disposed = true; Close(); GC.SuppressFinalize(this); }
        // Release player ownership at Stop. A host holding the observation facade may
        // still inspect the invalidated session or explicitly start a new one.
        internal void Detach()
        {
            try
            {
                InvalidateSession();
                _debug = NativeApi.DebugState(_handle);
            }
            finally { Close(); }
        }
        private void EnsureHandle()
        {
            if (_disposed) throw new ObjectDisposedException(nameof(KtorySequencer));
            if (_handle != 0) return;
            _handle = NativeApi.Create(_source);
            Configure();
        }
        internal void RefreshDebugState() { if (_handle != 0) _debug = NativeApi.DebugState(_handle); }
        private void Configure() => Request("configure", null, ("conditionMode", (int)_mode),
            ("advanceBudget", _advanceBudget), ("batchBudget", _batchBudget), ("maxLanes", _maxLanes));
        private SnapshotJson Request(string method, PresentationToken? token, params (string Name, object? Value)[] args)
        {
            EnsureHandle();
            var fields = SnapshotJson.Object(args);
            fields.Add("method", method);
            if (token.HasValue)
            {
                fields.Add("sessionId", token.Value.SessionId);
                fields.Add("presentationId", token.Value.PresentationId);
            }
            _executionContext = null;
            _debug = null;
            return NativeApi.Invoke(_handle, SnapshotJson.Write(fields));
        }
        private void ReadState(SnapshotJson state)
        {
            Status = (ExecutionStatus)Enum.Parse(typeof(ExecutionStatus), state.Str("status"));
            CurrentPresentationToken = Token(state.Field("token"));
            DefaultLanguage = state.Opt("defaultLanguage"); RequestedLanguage = state.Str("requestedLanguage");
            SecondaryLanguage = state.Opt("secondaryLanguage");
            CurrentPayload = Payload(state.Field("payload")); CurrentChoice = Choice(state.Field("choice"));
            _active = state.List("active", Lane); _retained = state.List("retained", Lane);
            _evaluations = state.List("evaluations", Evaluation);
            VisitedItemIds.Clear();
            foreach (var id in state.Field("visited").Elements()) VisitedItemIds.Add(id.String());
        }
        private PresentationResult ReadBatch(SnapshotJson json, out bool restored)
        {
            restored = false;
            ReadState(json.Field("state"));
            Deferred = json.Flag("deferred"); ResumeTiming = json.Flag("resumeTiming"); ReadyForInput = json.Flag("ready");
            var result = new PresentationResult();
            foreach (var e in json.Field("events").Elements())
            {
                var v = e.Field("value");
                switch (e.Str("kind"))
                {
                    case "turn": result.AddTurn(Turn(v), CurrentPresentationToken); break;
                    case "hide": result.Add(new PresentationDelivery(PresentationDeliveryKind.HideRequested, Token(v))); break;
                    case "reveal": result.Add(new PresentationDelivery(PresentationDeliveryKind.FastForwardRequested, Token(v))); break;
                    case "restored": restored = v.Bool(); break;
                }
            }
            var error = json.Field("error");
            if (!error.IsNull)
            {
                string message = error.Str("message");
                Exception ex = error.Str("kind") switch
                {
                    "Snapshot" => new KtorySnapshotException(message),
                    "ControlFlow" => new KtoryControlFlowException(message),
                    "InstructionBudget" => new KtoryInstructionBudgetExceededException(message),
                    "Argument" => new ArgumentException(message),
                    _ => new KtoryException(message)
                };
                var failedTurn = error.Field("turn");
                if (!failedTurn.IsNull) ex.Data[typeof(TurnResult)] = Turn(failedTurn);
                result.AttachTo(ex); throw ex;
            }
            return result;
        }
        internal PresentationResult Policy(string method, PresentationToken? token = null, params (string, object?)[] args) =>
            ReadBatch(Request(method, token, args), out _);
        private static TurnResult FirstTurn(PresentationResult p) =>
            p.Deliveries.FirstOrDefault(d => d.Turn != null)?.Turn ?? TurnResult.Empty;
        private TurnResult Command(string method, PresentationToken? token = null, params (string, object?)[] args) =>
            FirstTurn(Policy(method, token, args));
        internal PresentationResult Tick(double delta, IReadOnlyDictionary<string, double?>? samples, TickPhase phase)
        {
            _executionContext = null;
            _debug = null; ResumeTiming = false;
            var json = NativeApi.Tick(_handle, delta, samples == null || samples.Count == 0 ? null : SnapshotJson.Write(ClockSamples(samples)), phase);
            return json == null ? PresentationResult.Empty : ReadBatch(json, out _);
        }
        internal PresentationController? Timing(string lane)
        {
            var item = DebugState.Field("timing").FindField(lane);
            return item == null ? null : PresentationController.FromNative(this, lane, item);
        }
        private static Dictionary<string, object?> ClockSamples(IReadOnlyDictionary<string, double?> samples) =>
            samples.ToDictionary(k => k.Key, k => (object?)k.Value, StringComparer.Ordinal);
        public IReadOnlyList<LanePresentation> GetActivePresentations() => _active;
        public IReadOnlyList<LanePresentation> GetRetainedPresentations() => _retained;
        public LanePresentation? GetLanePresentation(string laneId) => Array.Find(_active, l => l.LaneId == laneId);
        public LanePresentation? GetPresentation(PresentationToken token) => Array.Find(_active, l => l.Token == token);
        internal bool MatchesCurrentPresentation(PresentationToken token) => GetPresentation(token) != null;
        internal TurnResult IgnoreInput(string operation, PresentationToken token)
        {
            var result = new TurnResult();
            result.Add(new ExecutionTrace(ExecutionTraceKind.InputIgnored, CurrentBlockLabel, CurrentLineNumber, $"Ignored stale {operation} {token}."));
            return result;
        }
        public IReadOnlyList<EvaluationRequest> GetPendingEvaluations() => _evaluations;
        public IReadOnlyList<ClockSnapshot> GetClocks() => DebugState.List("clocks", Clock);
        public IReadOnlyList<LaneClockGate> GetPendingClockGates() => DebugState.List("gates", Gate);
        public IReadOnlyList<CallFrameInfo> GetCallStackSnapshot() => DebugState.List("stack", j => new CallFrameInfo
        {
            Block = j.Str("block"),
            Type = (CallFrameType)j.Num("type"),
            ResumeLine = j.Num("line"),
            ReturnsToContainer = j.Flag("returns")
        });
        public IReadOnlyList<LoopInfo> GetActiveLoopsSnapshot() => DebugState.List("loops", j => new LoopInfo
        {
            Block = j.Str("block"),
            LineNumber = j.Num("line"),
            Iteration = j.Num("iteration"),
            Limit = j.Field("limit").Int(-1)
        });
        public TurnResult Start(string? entryLabel = null, string? requestedLocale = null, string? secondaryLocale = null) =>
            Command("start", null, ("entry", entryLabel), ("primary", requestedLocale), ("secondary", secondaryLocale));
        public TurnResult InvalidateSession() => Command("invalidate");
        public TurnResult Step(PresentationToken expected) => Command("step", expected);
        public TurnResult Step(long? expectedPresentationId = null) => Step(new PresentationToken(CurrentSessionId, expectedPresentationId ?? CurrentPresentationId));
        public TurnResult SubmitChoice(string choiceIdentifier, PresentationToken expected) => Command("choice", expected, ("id", choiceIdentifier));
        public TurnResult SubmitChoice(string choiceIdentifier, long? expectedPresentationId = null) =>
            SubmitChoice(choiceIdentifier, new PresentationToken(CurrentSessionId, expectedPresentationId ?? CurrentPresentationId));
        public TurnResult Break() => Break(CurrentPresentationToken);
        public TurnResult Break(PresentationToken expected) => Command("break", expected);
        public TurnResult SetLanguage(string? requestedLocale) => SetLanguageOutput(requestedLocale, SecondaryLanguage);
        public TurnResult SetLanguage(string? requestedLocale, PresentationToken expected) => SetLanguageOutput(requestedLocale, SecondaryLanguage, expected);
        public TurnResult SetSecondaryLanguage(string? requestedLocale) => Command("secondary", null, ("secondary", requestedLocale));
        public TurnResult SetSecondaryLanguage(string? requestedLocale, PresentationToken expected) => Command("secondary", expected, ("secondary", requestedLocale));
        public TurnResult SetLanguageOutput(string? primaryLocale, string? secondaryLocale) => Command("languages", null, ("primary", primaryLocale), ("secondary", secondaryLocale));
        public TurnResult SetLanguageOutput(string? primaryLocale, string? secondaryLocale, PresentationToken expected) =>
            Command("languages", expected, ("primary", primaryLocale), ("secondary", secondaryLocale));
        public TurnResult SetSectionLanguageOutput(string section, string primaryLocale, string? secondaryLocale) =>
            Command("section", null, ("section", section), ("primary", primaryLocale), ("secondary", secondaryLocale));
        public TurnResult SetSectionLanguageOutput(string section, string primaryLocale, string? secondaryLocale, PresentationToken expected) =>
            Command("section", expected, ("section", section), ("primary", primaryLocale), ("secondary", secondaryLocale));
        public TurnResult ClearSectionLanguageOutput(string section) => Command("clearSection", null, ("section", section));
        public TurnResult ClearSectionLanguageOutput(string section, PresentationToken expected) => Command("clearSection", expected, ("section", section));
        public TurnResult SetVariable(string name, bool value) => Command("variable", null, ("name", name), ("value", value));
        public TurnResult ProvideEvaluations(string expectedSessionId, IReadOnlyDictionary<long, bool>? answers) =>
            Command("evaluate", null, ("sessionId", expectedSessionId), ("answers", answers?.ToDictionary(k => k.Key.ToString(System.Globalization.CultureInfo.InvariantCulture), k => (object?)k.Value)));
        public TurnResult ReleaseOutput(PresentationToken token) => Command("release", token);
        public TurnResult UpdateClocks(double deltaTime, string expectedSessionId) => Command("clocks", null, ("delta", deltaTime), ("sessionId", expectedSessionId), ("sources", SnapshotJson.Object()));
        public TurnResult UpdateClocks(double deltaTime, IReadOnlyDictionary<string, double?> sourcePositions, string expectedSessionId) =>
            Command("clocks", null, ("delta", deltaTime), ("sessionId", expectedSessionId), ("sources", ClockSamples(sourcePositions)));
        public TurnResult UpdateClocks(double deltaTime, IReadOnlyDictionary<string, double> sourcePositions, string expectedSessionId) =>
            UpdateClocks(deltaTime, sourcePositions.ToDictionary(k => k.Key, k => (double?)k.Value), expectedSessionId);
        public TurnResult PollClocks(string expectedSessionId) => UpdateClocks(0, expectedSessionId);
        public TurnResult PublishClockPosition(string sourceName, double position, string expectedSessionId) =>
            UpdateClocks(0, new Dictionary<string, double?> { { sourceName, position } }, expectedSessionId);
        public string ExportSnapshot() => Request("snapshot", null).String();
        public SnapshotRestoreResult RestoreSnapshot(string snapshot)
        {
            var batch = ReadBatch(Request("restore", null, ("snapshot", snapshot)), out var changed);
            return new SnapshotRestoreResult(changed, FirstTurn(batch));
        }
    }
}
