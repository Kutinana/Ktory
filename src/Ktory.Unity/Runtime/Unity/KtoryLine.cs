using Ktory.Core.Runtime;

namespace Ktory.Unity
{
    /// <summary>Read-only delivery envelope; payloads are Core snapshots and should be treated as read-only.</summary>
    public sealed class KtoryLine
    {
        public PresentationToken Token { get; }
        public string TrackId { get; }
        public string? TrackName { get; }
        public bool IsMain { get; }
        public TextPayload Payload { get; }
        public ResolvedLocalizedValue? Secondary => Payload.Text.Secondary;
        public bool IsNew { get; }
        public bool IsRestored { get; }
        public LanguageRefreshChange LanguageChange { get; }
        internal KtoryLine(StoryOutput output)
        {
            Token = output.Token; TrackId = output.TrackId; TrackName = output.TrackName;
            IsMain = output.IsMain; Payload = output.Payload!;
            IsNew = output.Kind == StoryOutputKind.Content;
            IsRestored = output.Kind == StoryOutputKind.SnapshotRestored;
            LanguageChange = output.LanguageChange;
        }
    }
}
