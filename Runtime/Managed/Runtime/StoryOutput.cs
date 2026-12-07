using System;
using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    public enum StoryOutputKind { Content, LanguageRefresh, TrackEnded, SessionEnded, SnapshotRestored }
    public enum LanguageRefreshChange { Unchanged, SecondaryOnly, PrimaryChanged }

    /// <summary>An ordered delivery, independent of whether its playhead still exists after this operation.</summary>
    public sealed partial class StoryOutput
    {
        public StoryOutputKind Kind { get; internal set; }
        public long Sequence { get; internal set; }
        public string SessionId { get; internal set; } = null!;
        public string TrackId { get; internal set; } = null!;
        public string? TrackName { get; internal set; }
        public bool IsMain { get; internal set; }
        public PresentationToken Token { get; internal set; }
        public TextPayload? Payload { get; internal set; }
        public ChoicePayload? Choice { get; internal set; }
        /// <summary>Which rendered positions changed in a LanguageRefresh delivery.</summary>
        public LanguageRefreshChange LanguageChange { get; internal set; }

        internal StoryOutput() { }


        private static LocalizedTextOutput Copy(LocalizedTextOutput value) => new LocalizedTextOutput
        {
            Primary = Copy(value.Primary), Secondary = value.Secondary == null ? null : Copy(value.Secondary)
        };
        private static ResolvedLocalizedValue Copy(ResolvedLocalizedValue value) => new ResolvedLocalizedValue
        {
            Content = value.Content, RequestedLanguage = value.RequestedLanguage,
            ActualLanguage = value.ActualLanguage, Segments = value.Segments
        };
        internal static TextPayload Snapshot(TextPayload value) => new TextPayload
        {
            StepId = value.StepId, PresentationId = value.PresentationId, StepType = value.StepType,
            LineNumber = value.LineNumber, Text = Copy(value.Text),
            SpeakerName = value.SpeakerName == null ? null : Copy(value.SpeakerName), SpeakerId = value.SpeakerId,
            Tags = value.Tags, AutoPolicy = value.AutoPolicy
        };
        private static ChoicePayload Snapshot(ChoicePayload value)
        {
            var options = new List<ChoiceOption>();
            foreach (var item in value.Options) options.Add(new ChoiceOption
            {
                Id = item.Id, LineNumber = item.LineNumber, Text = Copy(item.Text), Marker = item.Marker,
                IsConsumed = item.IsConsumed, CanSelect = item.CanSelect, Tags = item.Tags
            });
            return new ChoicePayload { LineNumber = value.LineNumber, PresentationId = value.PresentationId,
                ContainerName = value.ContainerName, IsLoop = value.IsLoop, Tags = value.Tags, Options = options.AsReadOnly() };
        }
    }
}
