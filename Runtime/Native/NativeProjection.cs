using System;
using System.Linq;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    internal static class NativeProjection
    {
        internal static string Str(this SnapshotJson j, string key) => j.Field(key).String();
        internal static string? Opt(this SnapshotJson j, string key) => j.Field(key).OptionalString();
        internal static int Num(this SnapshotJson j, string key) => j.Field(key).Int();
        internal static bool Flag(this SnapshotJson j, string key) => j.Field(key).Bool();
        internal static T[] List<T>(this SnapshotJson j, string key, Func<SnapshotJson, T> read) =>
            Array.ConvertAll(j.Field(key).Elements(), v => read(v));
        internal static PresentationToken Token(SnapshotJson j) =>
            new PresentationToken(j.Opt("sessionId") ?? "", j.Field("presentationId").Long());

        private static TagData Tag(SnapshotJson j) => ReadTag(j, "positionalArgs", "namedArgs");
        internal static object ReadArgument(SnapshotJson j, bool ast)
        {
            if (!j.IsObject || j.FindField("name") == null) return j.Scalar(ast);
            // Nested integers keep the AST's full Int64 range even on runtime deliveries.
            var value = new ParameterizedValue(j.Str("name"), j.List("positionalArgs", item => item.Scalar(ast: true)));
            foreach (var field in j.Field("namedArgs").Fields())
                value.NamedArgs.Add(field.Key, field.Value.Scalar(ast: true));
            return value;
        }

        internal static TagData ReadTag(SnapshotJson j, string positional, string named, bool ast = false)
        {
            var tag = new TagData(j.Str("name"));
            foreach (var v in j.Field(positional).Elements()) tag.PositionalArgs.Add(ReadArgument(v, ast));
            foreach (var field in j.Field(named).Fields()) tag.NamedArgs.Add(field.Key, ReadArgument(field.Value, ast));
            if (ast && j.FindField("sourceRange") is SnapshotJson range)
                tag.SourceRange = (range.Num("line"), range.Num("column"), range.Num("endLine"), range.Num("endColumn"));
            if (ast && j.FindField("duplicateNamedArgs") != null)
                tag.DuplicateNamedArgs.AddRange(j.List("duplicateNamedArgs", value => value.String()));
            return tag;
        }
        private static TextSegment Segment(SnapshotJson j) => ReadSegment(j);
        internal static TextSegment ReadSegment(SnapshotJson j, bool ast = false) => j.FindField("kind")?.String() switch
        {
            null or "text" => new TextSegment { Content = j.Str("content"), IsLiteral = j.Flag("isLiteral") },
            "tag" => new TextSegment { Kind = TextSegmentKind.Tag, Tag = ReadTag(j, "positionalArgs", "namedArgs", ast) },
            "endTag" => new TextSegment { Kind = TextSegmentKind.EndTag, Name = j.Str("name") },
            _ => throw j.Error("unknown text segment kind")
        };
        private static ResolvedLocalizedValue Resolved(SnapshotJson j) => new ResolvedLocalizedValue
        {
            Content = j.Str("content"),
            ActualLanguage = j.Opt("actualLanguage"),
            RequestedLanguage = j.Opt("requestedLanguage"),
            Segments = j.Field("segments").IsNull ? null : j.List("segments", Segment)
        };
        private static LocalizedTextOutput Localized(SnapshotJson j) => new LocalizedTextOutput
        {
            Primary = Resolved(j.Field("primary")),
            Secondary = j.Field("secondary").IsNull ? null : Resolved(j.Field("secondary"))
        };
        private static AutoPolicyData? Auto(SnapshotJson j) => j.IsNull ? null : new AutoPolicyData
        {
            Enabled = j.Flag("enabled"),
            UseEstimatedReadingTime = j.Flag("useEstimatedReadingTime"),
            DefaultWaitSeconds = j.Field("defaultWaitSeconds").Double()
        };
        internal static TextPayload? Payload(SnapshotJson j) => j.IsNull ? null : new TextPayload
        {
            StepId = j.Str("stepId"),
            PresentationId = j.Field("presentationId").Long(),
            StepType = (StepType)j.Num("stepType"),
            LineNumber = j.Num("lineNumber"),
            Text = Localized(j.Field("text")),
            SpeakerId = j.Opt("speakerId"),
            SpeakerName = j.Field("speakerName").IsNull ? null : Localized(j.Field("speakerName")),
            Tags = j.List("tags", Tag),
            AutoPolicy = Auto(j.Field("autoPolicy"))
        };
        internal static ChoicePayload? Choice(SnapshotJson j) => j.IsNull ? null : new ChoicePayload
        {
            PresentationId = j.Field("presentationId").Long(),
            LineNumber = j.Num("lineNumber"),
            ContainerName = j.Str("containerName"),
            IsLoop = j.Flag("isLoop"),
            Tags = j.List("tags", Tag),
            Options = j.List("options", o => new ChoiceOption
            {
                Id = o.Str("id"),
                LineNumber = o.Num("lineNumber"),
                Text = Localized(o.Field("text")),
                Marker = o.Str("marker")[0],
                IsConsumed = o.Flag("isConsumed"),
                CanSelect = o.Flag("canSelect"),
                Tags = o.List("tags", Tag)
            })
        };
        internal static LanePresentation Lane(SnapshotJson j) =>
            Lane(j, Payload(j.Field("payload")), Choice(j.Field("choice")));
        internal static LanePresentation Lane(SnapshotJson j, TextPayload? payload, ChoicePayload? choice) => new LanePresentation
        {
            LaneId = j.Str("laneId"),
            LaneName = j.Str("laneName"),
            IsMain = j.Flag("isMain"),
            Token = Token(j.Field("token")),
            Status = (ExecutionStatus)j.Num("status"),
            Payload = payload,
            Choice = choice,
            RequiresInput = j.Flag("requiresInput"),
            AutoPolicy = Auto(j.Field("autoPolicy"))
        };
        private static StoryOutput Output(SnapshotJson j) => new StoryOutput
        {
            Sequence = j.Field("sequence").Long(),
            Kind = (StoryOutputKind)j.Num("kind"),
            SessionId = j.Str("sessionId"),
            TrackId = j.Str("trackId"),
            TrackName = j.Opt("trackName"),
            IsMain = j.Flag("isMain"),
            Token = Token(j.Field("token")),
            Payload = Payload(j.Field("payload")),
            Choice = Choice(j.Field("choice")),
            LanguageChange = (LanguageRefreshChange)j.Num("languageChange")
        };
        internal static EvaluationRequest Evaluation(SnapshotJson j) => new EvaluationRequest(j.Field("requestId").Long(),
            j.Str("sessionId"), j.Str("expression"), j.Num("lineNumber"), j.Num("columnNumber"));
        internal static TurnResult Turn(SnapshotJson json)
        {
            var result = new TurnResult { EvaluationRequests = json.List("evaluations", Evaluation) };
            foreach (var delivery in json.Field("deliveries").Elements())
            {
                var j = delivery.Field("value");
                switch ((TurnDeliveryKind)delivery.Num("kind"))
                {
                    case TurnDeliveryKind.Output: result.Add(Output(j)); break;
                    case TurnDeliveryKind.LaneTags:
                        result.Add(new LaneTagDispatch
                        {
                            SessionId = j.Str("sessionId"),
                            LaneId = j.Str("laneId"),
                            LaneName = j.Str("laneName"),
                            IsMain = j.Flag("isMain"),
                            LineNumber = j.Num("lineNumber"),
                            Tags = j.List("tags", Tag),
                            CurrentPayload = Payload(j.Field("currentPayload"))
                        }); break;
                    case TurnDeliveryKind.Diagnostic:
                        result.Add(new ExecutionTrace((ExecutionTraceKind)j.Num("kind"),
                        j.Str("block"), j.Num("lineNumber"), j.Str("message"), j.Str("laneId"), j.Str("laneName"))); break;
                    case TurnDeliveryKind.ClockReset:
                        result.Add(new ClockResetRequest(j.Str("sessionId"), j.Str("sourceName"),
                        j.Field("clockId").Long(), j.Num("lineNumber"))); break;
                }
            }
            if (json.FindField("stage") is SnapshotJson frames)
                foreach (var entry in frames.Elements())
                    result.Deliveries[entry.Num("index")].StageFrame = entry.Str("frame");
            return result;
        }
        internal static ClockSnapshot Clock(SnapshotJson j) => new ClockSnapshot
        {
            ClockId = j.Field("clockId").Long(),
            Name = j.Opt("name"),
            SourceName = j.Opt("sourceName"),
            OwnerLaneId = j.Str("ownerLaneId"),
            IsExternal = j.Flag("isExternal"),
            Position = j.Field("position").OptionalDouble(),
            DeclaredAtElapsedSeconds = j.Field("declaredAtElapsedSeconds").Double(),
            LineNumber = j.Num("lineNumber")
        };
        internal static LaneClockGate Gate(SnapshotJson j) => new LaneClockGate
        {
            LaneId = j.Str("laneId"),
            LaneName = j.Str("laneName"),
            Token = Token(j.Field("token")),
            ClockName = j.Opt("clockName"),
            ClockId = j.Field("clockId").Long(),
            SourceName = j.Opt("sourceName"),
            ClockPosition = j.Field("clockPosition").OptionalDouble(),
            Position = j.Field("position").Double(),
            LineNumber = j.Num("lineNumber")
        };
    }
}
