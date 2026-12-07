namespace Ktory.Core.Runtime
{
    /// <summary>The outcome of restoring a session with the currently loaded script.</summary>
    public sealed class SnapshotRestoreResult
    {
        public bool ScriptChanged { get; }
        public TurnResult Turn { get; }
        internal SnapshotRestoreResult(bool scriptChanged, TurnResult turn)
        {
            ScriptChanged = scriptChanged;
            Turn = turn;
        }
    }
}
