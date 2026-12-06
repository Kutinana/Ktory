using System.Reflection;
using Ktory.Core.Runtime;
using Ktory.Core.Tests;

internal sealed class WalkSnapshots(ConformanceReplay replay)
{
    // The linked fixture adapter exposes only its normalized observation.
    private const BindingFlags PrivateInstance = BindingFlags.Instance | BindingFlags.NonPublic;
    private static readonly FieldInfo SessionField = typeof(ConformanceReplay).GetField("_session", PrivateInstance)!;
    private static readonly FieldInfo SnapshotsField = typeof(ConformanceReplay).GetField("_snapshots", PrivateInstance)!;
    private static readonly FieldInfo FormatField = typeof(ConformanceReplay).GetField("_format", PrivateInstance)!;
    private static readonly FieldInfo StepIdsField = typeof(ConformanceFormat).GetField("_steps", PrivateInstance)!;

    internal Dictionary<string, string> Saved { get; } = (Dictionary<string, string>)SnapshotsField.GetValue(replay)!;
    private readonly Dictionary<string, string> _stepIds =
        (Dictionary<string, string>)StepIdsField.GetValue(FormatField.GetValue(replay))!;
    private KtorySequencer? _session;
    private long _namespace = -1;
    private long _generation;

    internal void AlignPayloadIds(bool beganSession)
    {
        var session = (KtorySequencer?)SessionField.GetValue(replay);
        if (session == null)
            return;
        if (!ReferenceEquals(_session, session))
        {
            _session = session;
            _namespace++;
            _generation = 0;
        }
        // Start consumes a generation even when entry validation clears its token.
        if (beganSession)
            _generation++;
        if (string.IsNullOrEmpty(session.CurrentSessionId))
            return;

        // Match IDs of newly emitted payloads in the two live sessions before export.
        // Restored IDs already have the walk's format and keep their original identity.
        Align(session.CurrentPayload);
        foreach (var retained in session.GetRetainedPresentations())
            Align(retained.Payload);
    }

    private void Align(TextPayload? payload)
    {
        if (payload == null || !Guid.TryParseExact(payload.StepId, "N", out _))
            return;
        var id = FormattableString.Invariant($"{_namespace:x16}{_generation:x16}:{payload.PresentationId}");
        if (_stepIds.Remove(payload.StepId, out var placeholder))
            _stepIds.Add(id, placeholder);
        payload.StepId = id;
    }
}
