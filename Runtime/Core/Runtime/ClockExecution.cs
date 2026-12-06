using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using Ktory.Core.Common;

namespace Ktory.Core.Runtime
{
    public sealed class ClockResetRequest
    {
        public string SessionId { get; }
        public string SourceName { get; }
        public long ClockId { get; }
        public int LineNumber { get; }

        internal ClockResetRequest(string sessionId, string sourceName, long clockId, int line)
        {
            SessionId = sessionId;
            SourceName = sourceName;
            ClockId = clockId;
            LineNumber = line;
        }
    }

    internal sealed class ClockState
    {
        internal long Id;
        internal string? Name;
        internal string? SourceName;
        internal string OwnerLaneId = string.Empty;
        internal double Position;
        internal double DeclaredAt;
        internal int Line;
        internal StepNode Declaration = null!;
        internal int DeclarationTagIndex;
        internal bool IsExternal => SourceName != null;
    }

    public sealed class ClockSnapshot
    {
        public long ClockId { get; }
        public string? Name { get; }
        public string? SourceName { get; }
        public string OwnerLaneId { get; }
        public bool IsExternal { get; }
        public double? Position { get; }
        public double DeclaredAtElapsedSeconds { get; }
        public int LineNumber { get; }
        internal ClockSnapshot(ClockState clock, double? position)
        {
            ClockId = clock.Id; Name = clock.Name; SourceName = clock.SourceName;
            OwnerLaneId = clock.OwnerLaneId; IsExternal = clock.IsExternal;
            Position = position; DeclaredAtElapsedSeconds = clock.DeclaredAt; LineNumber = clock.Line;
        }
    }

    public sealed class LaneClockGate
    {
        public string LaneId { get; }
        public string LaneName { get; }
        public PresentationToken Token { get; }
        public string? ClockName { get; }
        public long ClockId { get; }
        public string? SourceName { get; }
        public double? ClockPosition { get; }
        public double Position { get; }
        public int LineNumber { get; }
        internal LaneClockGate(string sessionId, LaneExecutionState lane, ClockState clock, double? position)
        {
            LaneId = lane.Id; LaneName = lane.Name;
            Token = new PresentationToken(sessionId, lane.PresentationId);
            ClockName = clock.Name; ClockId = clock.Id; SourceName = clock.SourceName; ClockPosition = position;
            Position = lane.ClockAnchor!.Position; LineNumber = lane.PendingClockStep!.LineNumber;
        }
    }

    public partial class KtorySequencer
    {
        private readonly Dictionary<string, ClockState> _clocks = new Dictionary<string, ClockState>(StringComparer.Ordinal);
        private readonly List<ClockState> _anonymousClocks = new List<ClockState>();
        private readonly Dictionary<string, double> _clockSourcePositions = new Dictionary<string, double>(StringComparer.Ordinal);
        private double _elapsedSeconds;
        private long _clockCounter;
        public double ElapsedSeconds => _elapsedSeconds;

        /// <summary>Observes the latest published value of each clock.</summary>
        public IReadOnlyList<ClockSnapshot> GetClocks()
        {
            var clocks = AllClocks();
            clocks.Sort((left, right) => left.Id.CompareTo(right.Id));
            var result = new List<ClockSnapshot>();
            foreach (var clock in clocks) result.Add(new ClockSnapshot(clock, ReadClockPosition(clock)));
            return result.AsReadOnly();
        }

        public IReadOnlyList<LaneClockGate> GetPendingClockGates()
        {
            var result = new List<LaneClockGate>();
            foreach (var lane in _lanes)
                if (lane.Status == ExecutionStatus.WaitingForClock && lane.ClockAnchor != null && lane.PendingClock != null)
                    result.Add(new LaneClockGate(CurrentSessionId, lane, lane.PendingClock, ReadClockPosition(lane.PendingClock)));
            return result.AsReadOnly();
        }

        public TurnResult UpdateClocks(double deltaTime, string expectedSessionId)
            => CollectTurn(() =>
            {
                if (AcceptClockInput(expectedSessionId, nameof(UpdateClocks))) AdvanceClockBatch(deltaTime, null);
            });

        public TurnResult UpdateClocks(double deltaTime, IReadOnlyDictionary<string, double> sourcePositions, string expectedSessionId)
            => CollectTurn(() =>
            {
                if (!AcceptClockInput(expectedSessionId, nameof(UpdateClocks))) return;
                if (sourcePositions == null) throw new ArgumentNullException(nameof(sourcePositions));
                var positions = new Dictionary<string, double?>(StringComparer.Ordinal);
                foreach (var source in sourcePositions) positions.Add(source.Key, source.Value);
                AdvanceClockBatch(deltaTime, positions);
            });

        /// <summary>Publishes source samples atomically. Null values clear a source, and omitted keys retain their previous value.</summary>
        public TurnResult UpdateClocks(double deltaTime, IReadOnlyDictionary<string, double?> sourcePositions, string expectedSessionId)
            => CollectTurn(() =>
            {
                if (!AcceptClockInput(expectedSessionId, nameof(UpdateClocks))) return;
                if (sourcePositions == null) throw new ArgumentNullException(nameof(sourcePositions));
                AdvanceClockBatch(deltaTime, new Dictionary<string, double?>(sourcePositions, StringComparer.Ordinal));
            });

        private void AdvanceClockBatch(double deltaTime, Dictionary<string, double?>? positions)
        {
            var clocks = AllClocks();
            ValidateClockBatch(deltaTime, positions, clocks);
            ExecuteLaneOperation(_rootLane, () =>
            {
                _elapsedSeconds += deltaTime;
                foreach (var clock in clocks)
                    if (!clock.IsExternal) clock.Position += deltaTime;
                if (positions != null)
                    foreach (var position in positions) PublishSourceSample(position.Key, position.Value);
            });
        }

        public TurnResult PollClocks(string expectedSessionId) => UpdateClocks(0, expectedSessionId);

        public TurnResult PublishClockPosition(string sourceName, double position, string expectedSessionId)
            => CollectTurn(() =>
            {
                if (!AcceptClockInput(expectedSessionId, nameof(PublishClockPosition))) return;
                if (string.IsNullOrEmpty(sourceName)) throw new ArgumentException("A source name is required.", nameof(sourceName));
                if (!IsFinite(position)) throw new ArgumentOutOfRangeException(nameof(position));
                ExecuteLaneOperation(_rootLane, () => PublishSourceSample(sourceName, position));
            });

        private bool AcceptClockInput(string sessionId, string operation)
        {
            if (!string.IsNullOrEmpty(sessionId) && sessionId == CurrentSessionId && Status != ExecutionStatus.Error && Status != ExecutionStatus.Completed) return true;
            TraceIgnoredInput(operation, new PresentationToken(sessionId, 0));
            return false;
        }

        private static bool IsFinite(double value) => !double.IsNaN(value) && !double.IsInfinity(value);
        private List<ClockState> AllClocks()
        {
            var result = new List<ClockState>(_clocks.Values);
            result.AddRange(_anonymousClocks);
            return result;
        }

        private void ValidateClockBatch(double deltaTime, IReadOnlyDictionary<string, double?>? sourcePositions, List<ClockState> clocks)
        {
            if (deltaTime < 0 || !IsFinite(_elapsedSeconds + deltaTime)) throw new ArgumentOutOfRangeException(nameof(deltaTime));
            foreach (var clock in clocks)
                if (!clock.IsExternal && !IsFinite(clock.Position + deltaTime))
                    throw new ArgumentOutOfRangeException(nameof(deltaTime));
            if (sourcePositions != null)
                foreach (var value in sourcePositions)
                    if (string.IsNullOrEmpty(value.Key) || (value.Value.HasValue && !IsFinite(value.Value.Value)))
                        throw new ArgumentException("Source samples require non-empty names and finite values or null.", nameof(sourcePositions));
        }

        private void PublishSourceSample(string name, double? value)
        {
            if (value.HasValue) _clockSourcePositions[name] = value.Value;
            else _clockSourcePositions.Remove(name);
        }

        private double? ReadClockPosition(ClockState clock)
        {
            if (clock.SourceName == null) return clock.Position;
            return _clockSourcePositions.TryGetValue(clock.SourceName, out var value) ? value : (double?)null;
        }

        private ClockState FindClock(string? name, int line)
        {
            if (name == null)
            {
                if (_lane.DefaultClock != null) return _lane.DefaultClock;
                throw ClockError("This playhead has no default clock. Create an anonymous .clock() or select .defaultClock(name=...) first.", line);
            }
            if (_clocks.TryGetValue(name, out var clock)) return clock;
            throw ClockError($"Clock '{name}' has not been created. Execute .clock(name=\"{name}\") before referencing it.", line);
        }

        private KtoryException ClockError(string message, int line)
        {
            Status = ExecutionStatus.Error;
            return new KtoryException(message, line, 1);
        }

        private void ApplyClockOperation(ClockOperation operation, StepNode step, int tagIndex)
        {
            int line = step.LineNumber;
            if (operation.Kind == ClockOperationKind.SelectDefault)
            {
                SelectDefaultClock(FindClock(operation.Name, line));
                return;
            }
            if (operation.Kind == ClockOperationKind.Reset)
            {
                ResetClock(FindClock(operation.Name, line), line);
                return;
            }
            if (operation.Name != null && _clocks.ContainsKey(operation.Name)) return;
            var clock = new ClockState
            {
                Id = ++_clockCounter, Name = operation.Name, SourceName = operation.SourceName,
                OwnerLaneId = _lane.Id, DeclaredAt = _elapsedSeconds, Line = line,
                Declaration = step, DeclarationTagIndex = tagIndex
            };
            if (clock.Name == null)
            {
                _anonymousClocks.Add(clock);
                SelectDefaultClock(clock);
            }
            else _clocks.Add(clock.Name, clock);
        }

        private void SelectDefaultClock(ClockState clock)
        {
            var previous = _lane.DefaultClock;
            if (previous != null && previous.Name == null && !ReferenceEquals(previous, clock))
            {
                _anonymousClocks.Remove(previous);
            }
            _lane.DefaultClock = clock;
        }

        private void ResetClock(ClockState clock, int line)
        {
            if (clock.SourceName == null) { clock.Position = 0; return; }
            _clockSourcePositions.Remove(clock.SourceName);
            _turn!.Add(new ClockResetRequest(CurrentSessionId, clock.SourceName, clock.Id, line));
        }

        private void ReleaseLaneClocks(LaneExecutionState lane)
        {
            if (lane.DefaultClock?.Name == null && lane.DefaultClock != null)
            {
                _anonymousClocks.Remove(lane.DefaultClock);
            }
            lane.DefaultClock = null; lane.PendingClock = null;
            lane.ClockAnchor = null; lane.PendingClockStep = null;
        }

        private void CleanupSessionClocks()
        {
            _clocks.Clear(); _anonymousClocks.Clear();
            _clockSourcePositions.Clear();
        }

        private int DispatchBeatTags(StepNode step, int startIndex = 0)
        {
            var tags = step.Tags;
            int line = step.LineNumber;
            var hostTags = new List<TagData>();
            LaneExecutionState? createdTrack = null;
            for (int index = startIndex; index < tags.Count; index++)
            {
                var tag = tags[index];
                var clock = ClockOperation.FromTag(tag, line);
                var track = TrackOperation.FromTag(tag, line);
                if (clock == null && track == null) { hostTags.Add(tag); continue; }
                if (hostTags.Count > 0) { DispatchTags(hostTags.ToArray(), line); hostTags.Clear(); }
                Trace(ExecutionTraceKind.Tag, tag.ToString(), line);
                if (clock != null) ApplyClockOperation(clock, step, index);
                else createdTrack = ApplyTrackOperation(track!, line, createdTrack);
                if (_lane.Status == ExecutionStatus.WaitingForTrack) return index + 1;
            }
            if (hostTags.Count > 0) DispatchTags(hostTags.ToArray(), line);
            return tags.Count;
        }

        private static bool IsClockOperationTag(TagData tag) =>
            string.Equals(tag.Name, BuiltinTags.Clock, StringComparison.OrdinalIgnoreCase) ||
            string.Equals(tag.Name, BuiltinTags.DefaultClock, StringComparison.OrdinalIgnoreCase) ||
            string.Equals(tag.Name, BuiltinTags.ResetClock, StringComparison.OrdinalIgnoreCase);

        private bool TryWaitForClock(StepNode step)
        {
            var anchor = ClockAnchor.FromTags(step.Tags, step.LineNumber);
            if (anchor == null) return false;
            var clock = FindClock(anchor.ClockName, step.LineNumber);
            var position = ReadClockPosition(clock);
            if (position.HasValue && position.Value >= anchor.Position) return false;
            _lane.ClockAnchor = anchor; _lane.PendingClockStep = step; _lane.PendingClock = clock;
            CurrentPresentationId = ++_presentationCounter;
            Status = ExecutionStatus.WaitingForClock;
            return true;
        }

        private bool ReleaseClockGates()
        {
            bool released = false;
            foreach (var lane in _lanes.ToArray())
            {
                if (lane.Status != ExecutionStatus.WaitingForClock || lane.ClockAnchor == null || lane.PendingClockStep == null || lane.PendingClock == null) continue;
                _lane = lane;
                var position = ReadClockPosition(lane.PendingClock);
                if (!position.HasValue || position.Value < lane.ClockAnchor.Position) continue;
                var step = lane.PendingClockStep;
                lane.PendingClockStep = null; lane.ClockAnchor = null; lane.PendingClock = null;
                released = true;
                if (!ProcessBeatStep(step)) _readyLanes.Enqueue(lane);
            }
            return released;
        }
    }
}
