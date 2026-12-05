using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Ktory.Core.Ast;
using Ktory.Core.Common;
using static Ktory.Core.Runtime.SnapshotJson;

namespace Ktory.Core.Runtime
{
    /// <summary>The outcome of restoring a session with the currently loaded script.</summary>
    public sealed class SnapshotRestoreResult
    {
        public bool ScriptChanged { get; }
        internal SnapshotRestoreResult(bool scriptChanged) => ScriptChanged = scriptChanged;
    }

    public partial class KtorySequencer
    {
        private const int SnapshotVersion = 1;

        /// <summary>Exports a versioned session snapshot at a settled output boundary.</summary>
        public string ExportSnapshot()
        {
            EnsureNotExecuting();
            if (string.IsNullOrEmpty(CurrentSessionId) || _readyLanes.Count != 0 ||
                !CanSnapshot(_rootLane, _retainedOutputs.Count))
                throw new KtoryControlFlowException("A session snapshot requires an emitted beat or a pending choice.");

            var script = new SessionSnapshotScript(File);
            var visited = script.Items.Where(item => VisitedItemIds.Contains(item.Id)).ToList();
            var knownIds = new HashSet<string>(visited.Select(item => item.Id), VisitedItemIds.Comparer);
            return Write(Object(("version", SnapshotVersion), ("scriptFingerprint", script.GetFingerprint()),
                ("presentationCounter", _presentationCounter), ("trackCounter", _laneCounter),
                ("clockCounter", _clockCounter), ("outputSequence", _outputSequence), ("elapsedSeconds", _elapsedSeconds),
                ("lanes", _lanes.Select(lane => SaveLane(script, lane))),
                ("namedTracks", _namedTracks.Select(track => Object(("name", track.Key), ("lane", track.Value?.Id)))),
                ("clocks", AllClocks().OrderBy(clock => clock.Id).Select(clock => SaveClock(script, clock))),
                ("sourcePositions", _clockSourcePositions.OrderBy(pair => pair.Key, StringComparer.Ordinal)
                    .Select(pair => Object(("source", pair.Key), ("position", pair.Value)))),
                ("visited", visited.Select(script.Reference)),
                ("otherVisitedIds", VisitedItemIds.Where(id => !knownIds.Contains(id)).OrderBy(id => id, StringComparer.Ordinal)),
                ("releasedMain", _releasedMainOutput.SessionId == CurrentSessionId ? _releasedMainOutput.PresentationId : 0),
                ("retained", _retainedOutputs.Values.Select(retained => Object(
                    ("lane", retained.Lane.Id), ("name", retained.Lane.Name), ("step", script.Reference(retained.Step)),
                    ("payload", SavePayload(retained.Payload)))))));
        }

        /// <summary>Restores execution and re-delivers current outputs without running the script.</summary>
        /// <exception cref="KtorySnapshotException">The snapshot format or a saved location is incompatible.</exception>
        public SnapshotRestoreResult RestoreSnapshot(string snapshot)
        {
            EnsureNotExecuting();
            var data = Read(snapshot);
            long version = data.Field("version").Long();
            if (version != SnapshotVersion)
                throw data.Field("version").Error($"unsupported version {version}; this runtime supports version {SnapshotVersion}");

            var fingerprint = data.Field("scriptFingerprint");
            var hash = fingerprint.String();
            if (hash.Length != 64 || hash.Any(c => !Uri.IsHexDigit(c)))
                throw fingerprint.Error("expected a SHA-256 fingerprint");

            var script = new SessionSnapshotScript(File);
            bool scriptChanged = !string.Equals(hash, script.GetFingerprint(), StringComparison.OrdinalIgnoreCase);
            // Resolve every reference before changing the current session or notifying observers.
            var restored = LoadSnapshotState(script, data);
            InstallSnapshot(restored);
            return new SnapshotRestoreResult(scriptChanged);
        }

        private static bool CanSnapshot(LaneExecutionState main, int retainedCount) => main.Status switch
        {
            ExecutionStatus.SuspendedAtBeat => main.Payload != null,
            ExecutionStatus.AwaitingChoice => main.Choice != null,
            ExecutionStatus.WaitingForClock => retainedCount > 0 && main.PendingClockStep != null,
            ExecutionStatus.WaitingForTrack => retainedCount > 0 && main.PendingTrackStep != null,
            _ => false
        };

        private object SaveLane(SessionSnapshotScript script, LaneExecutionState lane) => Object(
            ("id", lane.Id), ("name", lane.Name), ("status", lane.Status.ToString()),
            ("cursor", script.Cursor(lane.Steps, lane.StepIndex)), ("step", script.Reference(lane.Step)),
            ("presentation", lane.PresentationId), ("auto", SaveAuto(lane.AutoPolicy?.ToData(), lane.AutoPolicy?.ScopeBlock)),
            ("payload", SavePayload(lane.Payload)),
            ("choice", lane.Choice?.Options.Select((option, index) => Object(
                ("item", script.Reference(((ContainerStep)lane.Step!).Items[index])),
                ("consumed", option.IsConsumed), ("selectable", option.CanSelect)))),
            ("calls", lane.CallStack.Reverse().Select(frame => SaveFrame(script, frame))),
            ("loops", lane.ActiveLoops.Reverse().Select(entry => Object(
                ("target", script.Reference(entry.Loop.TargetNode)), ("iteration", entry.Loop.IterationCount),
                ("limit", entry.Loop.MaxIterations), ("resume", SaveFrame(script, entry.ResumeFrame)),
                ("callDepth", entry.CallStackDepth)))),
            ("defaultClock", lane.DefaultClock?.Id), ("pendingClock", lane.PendingClock?.Id),
            ("pendingClockStep", script.Reference(lane.PendingClockStep)), ("pendingTrack", lane.PendingTrack?.Id),
            ("pendingTrackStep", script.Reference(lane.PendingTrackStep)), ("nextTag", lane.PendingTagIndex));

        private static object SaveFrame(SessionSnapshotScript script, CallFrame frame) => Object(
            ("cursor", script.Cursor(frame.Steps, frame.StepIndex)), ("type", frame.FrameType.ToString()),
            ("loopDepth", frame.LoopStackDepth), ("container", script.Reference(frame.SourceContainer)),
            ("returnToContainer", frame.ReturnToContainer), ("auto", SaveAuto(frame.SavedAutoPolicy?.ToData(), frame.SavedAutoPolicy?.ScopeBlock)));

        private static object? SaveAuto(AutoPolicyData? auto, KtoryBlock? scope = null) => auto == null ? null : Object(
            ("enabled", auto.Enabled), ("estimated", auto.UseEstimatedReadingTime), ("seconds", auto.DefaultWaitSeconds),
            ("scope", scope?.Label));

        private static object? SavePayload(TextPayload? payload) => payload == null ? null : Object(
            ("presentation", payload.PresentationId), ("stepId", payload.StepId), ("auto", SaveAuto(payload.AutoPolicy)));

        private static object SaveClock(SessionSnapshotScript script, ClockState clock) => Object(
            ("id", clock.Id), ("name", clock.Name), ("source", clock.SourceName), ("owner", clock.OwnerLaneId),
            ("position", clock.Position), ("declaredAt", clock.DeclaredAt), ("declaration", script.Reference(clock.Declaration)),
            ("tag", clock.DeclarationTagIndex), ("override", clock.OverrideBinding != null || clock.FactoryBindingPending),
            ("creationFailed", clock.CreationFailed), ("overridePosition", clock.OverridePosition));

        private sealed class SnapshotState
        {
            internal long PresentationCounter, TrackCounter, ClockCounter, OutputSequence, ReleasedMain;
            internal double Elapsed;
            internal readonly Dictionary<string, LaneExecutionState> Lanes = new Dictionary<string, LaneExecutionState>(StringComparer.Ordinal);
            internal readonly Dictionary<string, LaneExecutionState?> NamedTracks = new Dictionary<string, LaneExecutionState?>(StringComparer.Ordinal);
            internal readonly Dictionary<long, ClockState> Clocks = new Dictionary<long, ClockState>();
            internal readonly Dictionary<string, double> SourcePositions = new Dictionary<string, double>(StringComparer.Ordinal);
            internal readonly HashSet<string> Visited = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            internal readonly Dictionary<string, RetainedOutput> Retained = new Dictionary<string, RetainedOutput>(StringComparer.Ordinal);
            internal readonly HashSet<long> PresentationIds = new HashSet<long>();
        }

        private SnapshotState LoadSnapshotState(SessionSnapshotScript script, SnapshotJson data)
        {
            var state = new SnapshotState
            {
                PresentationCounter = data.Field("presentationCounter").Long(1),
                TrackCounter = data.Field("trackCounter").Long(),
                ClockCounter = data.Field("clockCounter").Long(),
                OutputSequence = data.Field("outputSequence").Long(1),
                Elapsed = NonNegative(data.Field("elapsedSeconds"))
            };
            var clockNames = new HashSet<string>(StringComparer.Ordinal);
            foreach (var value in data.Field("clocks").Elements())
            {
                var clock = LoadClock(script, value, state);
                if (!state.Clocks.TryAdd(clock.Id, clock) || (clock.Name != null && !clockNames.Add(clock.Name)))
                    throw value.Error("duplicate clock ID or name");
            }

            var lanes = data.Field("lanes").Elements();
            foreach (var value in lanes)
            {
                var lane = LoadLane(script, value, state);
                if (lane.IsMain != (state.Lanes.Count == 0) || !state.Lanes.TryAdd(lane.Id, lane))
                    throw value.Error("expected Main first and unique playhead IDs");
            }
            if (!state.Lanes.TryGetValue("root", out var main)) throw data.Error("missing the Main playhead");

            var waitingTrack = lanes[0].Field("pendingTrack");
            if (main.Status == ExecutionStatus.WaitingForTrack)
                LoadTrackWait(script, lanes[0], main, FindLane(waitingTrack, state));
            else if (!waitingTrack.IsNull)
                throw waitingTrack.Error("Main is not waiting for a track");

            foreach (var value in data.Field("namedTracks").Elements())
            {
                var name = value.Field("name").String();
                var laneRef = value.Field("lane");
                var lane = laneRef.IsNull ? null : FindLane(laneRef, state);
                if (name.Length == 0 || (lane != null && lane.Name != name) || !state.NamedTracks.TryAdd(name, lane))
                    throw value.Error($"invalid or duplicate named track '{name}'");
            }
            foreach (var lane in state.Lanes.Values)
                if (!lane.IsMain && lane.Name.Length != 0 &&
                    (!state.NamedTracks.TryGetValue(lane.Name, out var named) || named != lane))
                    throw data.Error($"missing named-track record for '{lane.Name}'");
            foreach (var clock in state.Clocks.Values)
                if (clock.Name == null && (!state.Lanes.TryGetValue(clock.OwnerLaneId, out var owner) || owner.DefaultClock != clock))
                    throw data.Error($"anonymous clock {clock.Id} has no owning playhead");

            foreach (var value in data.Field("sourcePositions").Elements())
            {
                var source = value.Field("source").String();
                if (source.Length == 0 || !state.SourcePositions.TryAdd(source, value.Field("position").Double()))
                    throw value.Error("empty or duplicate clock source name");
            }
            foreach (var value in data.Field("visited").Elements())
                state.Visited.Add(script.Require<ContainerItem>(value).Id);
            foreach (var value in data.Field("otherVisitedIds").Elements()) state.Visited.Add(value.String());

            state.ReleasedMain = data.Field("releasedMain").Long(0, state.PresentationCounter);
            foreach (var value in data.Field("retained").Elements())
            {
                var retained = LoadRetained(script, value, state);
                if (!state.Retained.TryAdd(retained.Lane.Id, retained))
                    throw value.Error("duplicate retained playhead");
            }
            if (!CanSnapshot(main, state.Retained.Count))
                throw data.Error("no emitted beat or pending choice at the saved boundary");
            int deliveries = state.Retained.Count + (HasSeparateMainOutput(state, main) ? 1 : 0);
            if (deliveries > state.OutputSequence) throw data.Error("output sequence is smaller than the retained output count");
            return state;
        }

        private LaneExecutionState LoadLane(SessionSnapshotScript script, SnapshotJson value, SnapshotState state)
        {
            var (block, steps, index) = script.ResolveCursor(value.Field("cursor"));
            var id = LoadLaneId(value.Field("id"), state.TrackCounter);
            var lane = new LaneExecutionState(block, steps)
            {
                StepIndex = index, Step = script.Require<StepNode>(value.Field("step")),
                Id = id, IsMain = id == "root", Name = value.Field("name").String(),
                PresentationId = value.Field("presentation").Long(0, state.PresentationCounter),
                DefaultClock = FindClockReference(value.Field("defaultClock"), state),
                PendingClock = FindClockReference(value.Field("pendingClock"), state),
                PendingClockStep = script.Resolve<StepNode>(value.Field("pendingClockStep")),
                AutoPolicy = LoadAuto(value.Field("auto"))
            };
            if (index == 0 || lane.Step != steps[index - 1])
                throw value.Field("step").Error($"the current step does not precede the cursor in section '{block.Label}'");
            lane.Status = value.Field("status").String() switch
            {
                nameof(ExecutionStatus.SuspendedAtBeat) when lane.IsMain => ExecutionStatus.SuspendedAtBeat,
                nameof(ExecutionStatus.AwaitingChoice) when lane.IsMain => ExecutionStatus.AwaitingChoice,
                nameof(ExecutionStatus.WaitingForTrack) when lane.IsMain => ExecutionStatus.WaitingForTrack,
                nameof(ExecutionStatus.WaitingForClock) => ExecutionStatus.WaitingForClock,
                _ => throw value.Error($"unsupported status for playhead '{id}'")
            };
            if ((lane.IsMain && lane.Name != "root") ||
                (lane.DefaultClock is ClockState local && local.Name == null && local.OwnerLaneId != id))
                throw value.Error("invalid playhead name or default clock owner");

            var payload = value.Field("payload");
            var choice = value.Field("choice");
            var pendingTrackStep = value.Field("pendingTrackStep");
            int nextTag = value.Field("nextTag").Int();
            if (lane.Status != ExecutionStatus.WaitingForTrack &&
                (!pendingTrackStep.IsNull || nextTag != 0 || !value.Field("pendingTrack").IsNull))
                throw value.Error("unexpected pending track position");
            if (lane.Status != ExecutionStatus.WaitingForClock && (lane.PendingClock != null || lane.PendingClockStep != null))
                throw value.Error("unexpected clock gate");
            if (lane.Status == ExecutionStatus.WaitingForTrack ? lane.PresentationId != 0 :
                !state.PresentationIds.Add(lane.PresentationId) || lane.PresentationId == 0)
                throw value.Error("invalid or duplicate presentation ID");

            if (lane.Status == ExecutionStatus.SuspendedAtBeat)
            {
                lane.Payload = LoadPayload(payload, lane.Step, state.PresentationCounter);
                if (lane.Payload.PresentationId != lane.PresentationId)
                    throw payload.Error("presentation ID does not match the playhead");
            }
            else if (!payload.IsNull) throw payload.Error("unexpected beat payload");
            if (lane.Status == ExecutionStatus.AwaitingChoice)
                lane.Choice = LoadChoice(script, choice, lane);
            else if (!choice.IsNull) throw choice.Error("unexpected pending choice");

            if (lane.Status == ExecutionStatus.WaitingForClock)
            {
                if (lane.PendingClock == null || lane.PendingClockStep != lane.Step)
                    throw value.Error($"missing clock gate for playhead '{id}'");
                lane.ClockAnchor = ClockAnchor.FromTags(lane.Step.Tags, lane.Step.LineNumber);
                if (lane.ClockAnchor == null || (lane.ClockAnchor.ClockName == null
                        ? lane.PendingClock != lane.DefaultClock : lane.ClockAnchor.ClockName != lane.PendingClock.Name))
                    throw value.Field("pendingClockStep").Error($"the clock gate at line {lane.Step.LineNumber} does not match the saved clock");
            }

            foreach (var frame in value.Field("calls").Elements()) lane.CallStack.Push(LoadFrame(script, frame));
            foreach (var loop in value.Field("loops").Elements())
            {
                var target = script.Require<StepNode>(loop.Field("target"));
                if (!target.IsLoop) throw loop.Field("target").Error($"the node at line {target.LineNumber} is no longer a loop");
                int limit = loop.Field("limit").Int(-1);
                int iteration = loop.Field("iteration").Int(1);
                if (limit == 0 || (limit != -1 && iteration > limit)) throw loop.Error("invalid loop limit or iteration");
                var resume = LoadFrame(script, loop.Field("resume"));
                if (resume.StepIndex == 0 || target != resume.Steps[resume.StepIndex - 1])
                    throw loop.Field("target").Error($"the loop at line {target.LineNumber} does not precede its resume cursor");
                lane.ActiveLoops.Push((new LoopContext(target, limit) { IterationCount = iteration },
                    resume, loop.Field("callDepth").Int(0, lane.CallStack.Count)));
            }
            return lane;
        }

        private void LoadTrackWait(SessionSnapshotScript script, SnapshotJson value, LaneExecutionState main, LaneExecutionState track)
        {
            var reference = value.Field("pendingTrackStep");
            var step = script.Require<StepNode>(reference);
            var nextTag = value.Field("nextTag");
            int index = nextTag.Int(1) - 1;
            if (index >= step.Tags.Count)
                throw nextTag.Error($"no await tag at line {step.LineNumber}, tag index {index}");
            var awaitTag = TrackOperation.FromTag(step.Tags[index], step.LineNumber);
            var created = index > 0 && awaitTag?.Kind == TrackOperationKind.AwaitCreated
                ? TrackOperation.FromTag(step.Tags[index - 1], step.LineNumber) : null;
            bool matches = (awaitTag?.Kind == TrackOperationKind.Await && awaitTag.Name == track.Name) ||
                (created?.Kind == TrackOperationKind.Create && (created.Name ?? "") == track.Name);
            if (track.IsMain || step != main.Step || !matches)
                throw reference.Error($"the await tag at line {step.LineNumber}, tag index {index}, does not match '{track.Id}'");
            main.PendingTrack = track;
            main.PendingTrackStep = step;
            main.PendingTagIndex = index + 1;
        }

        private CallFrame LoadFrame(SessionSnapshotScript script, SnapshotJson value)
        {
            var (block, steps, index) = script.ResolveCursor(value.Field("cursor"));
            var type = value.Field("type").String() switch
            {
                nameof(CallFrameType.SectionCall) => CallFrameType.SectionCall,
                nameof(CallFrameType.InlineBranch) => CallFrameType.InlineBranch,
                _ => throw value.Error("unknown call frame type")
            };
            var container = script.Resolve<ContainerStep>(value.Field("container"));
            var returnToContainer = value.Field("returnToContainer").Bool();
            if ((returnToContainer || type == CallFrameType.InlineBranch) && container == null)
                throw value.Error("missing source container for call frame");
            if (container != null && (index == 0 || container != steps[index - 1]))
                throw value.Error($"the source container at line {container.LineNumber} does not precede the return cursor");
            return new CallFrame(block, index, steps, type, value.Field("loopDepth").Int())
            {
                SourceContainer = container, ReturnToContainer = returnToContainer, SavedAutoPolicy = LoadAuto(value.Field("auto"))
            };
        }

        private AutoPolicy? LoadAuto(SnapshotJson value)
        {
            if (value.IsNull) return null;
            var scope = value.Field("scope").OptionalString();
            KtoryBlock? block = null;
            if (scope != null && !File.TryGetBlock(scope, out block))
                throw value.Error($"AUTO scope section '{scope}' was not found");
            return new AutoPolicy(block, value.Field("estimated").Bool(), value.Field("seconds").Double())
            { Enabled = value.Field("enabled").Bool() };
        }

        private TextPayload LoadPayload(SnapshotJson value, StepNode step, long counter)
        {
            if (!(step is TextStep) && (!(step is DirectiveStep directive) ||
                string.Equals(directive.Name, "AUTO", StringComparison.OrdinalIgnoreCase) ||
                string.Equals(directive.Name, "AUTO_END", StringComparison.OrdinalIgnoreCase) ||
                IsImmediateControlDirective(directive)))
                throw value.Error($"the node at line {step.LineNumber} does not emit a beat");
            var payload = CreateBeatPayload(step, value.Field("presentation").Long(1, counter),
                LoadAuto(value.Field("auto")), reportFallback: false);
            payload.StepId = value.Field("stepId").String();
            return payload;
        }

        private ChoicePayload LoadChoice(SessionSnapshotScript script, SnapshotJson choice, LaneExecutionState lane)
        {
            if (!(lane.Step is ContainerStep container)) throw choice.Error("expected a choice container");
            var entries = choice.Elements();
            if (entries.Length > container.Items.Count)
                throw choice.Error($"the choice at line {container.LineNumber} is missing option {container.Items.Count}");
            var options = new List<ChoiceOption>();
            for (int i = 0; i < entries.Length; i++)
            {
                var value = entries[i];
                var item = script.Require<ContainerItem>(value.Field("item"));
                if (item != container.Items[i]) throw value.Error("option does not belong to this choice position");
                options.Add(CreateChoiceOption(item, value.Field("consumed").Bool(), value.Field("selectable").Bool(), reportFallback: false));
            }
            var result = CreateChoicePayload(container, options);
            if (result.SelectableCount == 0) throw choice.Error("the pending choice has no selectable options");
            result.PresentationId = lane.PresentationId;
            return result;
        }

        private RetainedOutput LoadRetained(SessionSnapshotScript script, SnapshotJson value, SnapshotState state)
        {
            var id = LoadLaneId(value.Field("lane"), state.TrackCounter);
            var name = value.Field("name").String();
            var step = script.Require<TextStep>(value.Field("step"));
            var payloadValue = value.Field("payload");
            var payload = LoadPayload(payloadValue, step, state.PresentationCounter);
            if (!state.Lanes.TryGetValue(id, out var lane))
            {
                if (name.Length != 0 && (!state.NamedTracks.TryGetValue(name, out var active) || active != null))
                    throw value.Error($"retired playhead '{id}' has no terminal record for '{name}'");
                lane = new LaneExecutionState(step.Section ?? File.RootBlock)
                { Id = id, Name = name, Step = step, Status = ExecutionStatus.Completed };
            }
            if (lane.Name != name) throw value.Error($"playhead name does not match '{id}'");
            if (lane.Payload?.PresentationId == payload.PresentationId)
            {
                if (lane.Step != step || lane.Payload.StepId != payload.StepId || state.ReleasedMain == payload.PresentationId)
                    throw value.Error("retained Main beat does not match its active payload");
                payload = lane.Payload;
            }
            else if (!state.PresentationIds.Add(payload.PresentationId)) throw value.Error("duplicate retained presentation ID");
            return new RetainedOutput { Lane = lane, Step = step, Payload = payload };
        }

        private static ClockState LoadClock(SessionSnapshotScript script, SnapshotJson value, SnapshotState state)
        {
            var reference = value.Field("declaration");
            var step = script.Require<StepNode>(reference);
            var tag = value.Field("tag");
            int index = tag.Int();
            if (index >= step.Tags.Count)
                throw tag.Error($"no clock declaration at line {step.LineNumber}, tag index {index}");
            var name = value.Field("name").OptionalString();
            var source = value.Field("source").OptionalString();
            var operation = ClockOperation.FromTag(step.Tags[index], step.LineNumber);
            if (operation?.Kind != ClockOperationKind.Declare || operation.Name != name || operation.SourceName != source)
                throw reference.Error($"the clock declaration at line {step.LineNumber}, tag index {index}, does not match the saved clock");
            var clock = new ClockState
            {
                Id = value.Field("id").Long(1, state.ClockCounter), Name = name, SourceName = source,
                OwnerLaneId = LoadLaneId(value.Field("owner"), state.TrackCounter),
                Position = NonNegative(value.Field("position")), DeclaredAt = NonNegative(value.Field("declaredAt")),
                Declaration = step, DeclarationTagIndex = index, Line = step.LineNumber,
                FactoryBindingPending = value.Field("override").Bool(), CreationFailed = value.Field("creationFailed").Bool(),
                OverridePosition = value.Field("overridePosition").OptionalDouble()
            };
            if (clock.DeclaredAt > state.Elapsed ||
                (clock.SourceName != null && (clock.FactoryBindingPending || clock.CreationFailed)) ||
                (clock.CreationFailed && clock.FactoryBindingPending) ||
                (clock.OverridePosition.HasValue && !clock.FactoryBindingPending))
                throw value.Error("invalid clock state");
            return clock;
        }

        private static double NonNegative(SnapshotJson value)
        {
            double number = value.Double();
            return number >= 0 ? number : throw value.Error("expected a non-negative number");
        }

        private static string LoadLaneId(SnapshotJson value, long counter)
        {
            var id = value.String();
            if (id == "root" || (id.StartsWith("track-", StringComparison.Ordinal) &&
                long.TryParse(id.Substring(6), NumberStyles.None, CultureInfo.InvariantCulture, out long index) &&
                index > 0 && index <= counter))
                return id;
            throw value.Error($"unknown playhead ID '{id}'");
        }

        private static LaneExecutionState FindLane(SnapshotJson value, SnapshotState state)
        {
            var id = value.String();
            return state.Lanes.TryGetValue(id, out var lane) ? lane : throw value.Error($"playhead '{id}' is not active");
        }

        private static ClockState? FindClockReference(SnapshotJson value, SnapshotState state)
        {
            if (value.IsNull) return null;
            long id = value.Long(1, state.ClockCounter);
            return state.Clocks.TryGetValue(id, out var clock) ? clock : throw value.Error($"clock {id} was not found");
        }

        private static bool HasSeparateMainOutput(SnapshotState state, LaneExecutionState main) =>
            main.Choice != null || (main.Payload != null && !state.Retained.ContainsKey(main.Id));

        private void InstallSnapshot(SnapshotState state)
        {
            ResetExecutionLanes();
            BeginSession();
            _rootLane = state.Lanes["root"];
            _lane = _rootLane;
            _lanes.Clear();
            _lanes.AddRange(state.Lanes.Values);
            foreach (var track in state.NamedTracks) _namedTracks.Add(track.Key, track.Value);
            foreach (var clock in state.Clocks.Values)
            {
                if (clock.Name == null) _anonymousClocks.Add(clock);
                else _clocks.Add(clock.Name, clock);
            }
            foreach (var position in state.SourcePositions) _clockSourcePositions.Add(position.Key, position.Value);
            VisitedItemIds.Clear();
            VisitedItemIds.UnionWith(state.Visited);
            foreach (var retained in state.Retained) _retainedOutputs.Add(retained.Key, retained.Value);
            _presentationCounter = state.PresentationCounter;
            _laneCounter = state.TrackCounter;
            _clockCounter = state.ClockCounter;
            _elapsedSeconds = state.Elapsed;
            if (state.ReleasedMain > 0) _releasedMainOutput = new PresentationToken(CurrentSessionId, state.ReleasedMain);

            var deliveries = _retainedOutputs.Values.Select(retained => (retained.Lane, Payload: (TextPayload?)retained.Payload, Choice: (ChoicePayload?)null)).ToList();
            if (HasSeparateMainOutput(state, _rootLane)) deliveries.Add((_rootLane, _rootLane.Payload, _rootLane.Choice));
            // The new session can use the tail of the saved sequence for re-delivery without
            // consuming additional sequence numbers or changing an immediate re-export.
            _outputSequence = state.OutputSequence - deliveries.Count;
            _operationDepth++;
            try
            {
                foreach (var delivery in deliveries.OrderBy(delivery => delivery.Payload?.PresentationId ?? delivery.Choice!.PresentationId))
                    PublishOutput(StoryOutputKind.SnapshotRestored, delivery.Lane, delivery.Payload, delivery.Choice);
            }
            finally { _operationDepth--; }
        }
    }
}
