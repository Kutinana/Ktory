using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Ktory.Core.Ast;
using Ktory.Core.Parser;
using static Ktory.Core.Runtime.SnapshotJson;

namespace Ktory.Core.Runtime
{
    // Standalone hosts may construct or edit the public AST before creating a sequencer.
    // Send their effective nodes and option IDs, including edits that have no source text.
    internal static class NativeScript
    {
        internal static object Encode(KtoryFile file)
        {
            KtoryValidator.Validate(file);
            file.BindSectionLanguages();
            file.BindLexicalAutoScopes();
            var blocks = new[] { file.RootBlock }.Concat(file.Blocks.Values.Where(b => b != file.RootBlock));
            return Object(("fingerprint", file.SourceFingerprint), ("defaultLang", file.DefaultLang),
                ("explicitDefault", file.HasExplicitDefaultLang), ("localized", file.HasLocalization),
                ("tagCheckDisabled", file.TagCheckDisabled), ("metadata", Map(file.Metadata)),
                ("speakers", file.Speakers.Select(s => Object(("id", s.Id), ("line", s.LineNumber),
                    ("names", Map(s.DisplayNames)), ("segments", Segments(s.DisplayNameSegments)),
                    ("aliases", s.Aliases), ("tags", Tags(s.DefaultTags))))),
                ("blocks", blocks.Select(b => Object(("label", b.Label), ("isRoot", b.IsRoot),
                    ("start", b.StartLineNumber), ("end", b.EndLineNumber),
                    ("default", b.DeclaredLanguages.DefaultLanguage), ("primary", b.DeclaredLanguages.PrimaryLanguage),
                    ("secondary", b.DeclaredLanguages.SecondaryLanguage), ("steps", b.Steps.Select(Step))))));
        }

        private static object Map<T>(Dictionary<string, T> values) => values.ToDictionary(v => v.Key, v => (object?)v.Value);
        private static object Segments(Dictionary<string, IReadOnlyList<TextSegment>> segments) =>
            segments.ToDictionary(v => v.Key, v => (object?)v.Value.Select(Segment));
        private static object Segment(TextSegment segment) => segment.Kind switch
        {
            TextSegmentKind.Text => Object(("kind", "text"), ("content", segment.Content), ("isLiteral", segment.IsLiteral)),
            TextSegmentKind.Tag when segment.Tag != null => InlineTag(segment.Tag),
            TextSegmentKind.EndTag => Object(("kind", "endTag"), ("name", segment.Name)),
            _ => throw new Ktory.Core.Common.KtoryException("Invalid inline text segment.")
        };
        private static object InlineTag(TagData tag)
        {
            var fields = WriteTag(tag, "positionalArgs", "namedArgs");
            fields.Add("kind", "tag");
            return fields;
        }

        private static object WriteArgument(object argument) => argument is ParameterizedValue value
            ? Object(("name", value.Name),
                ("positionalArgs", value.PositionalArgs.Select(WriteScalar)),
                ("namedArgs", value.NamedArgs.ToDictionary(pair => pair.Key, pair => (object?)WriteScalar(pair.Value))))
            : WriteScalar(argument);

        private static object WriteScalar(object argument) => argument is double number
            && (double.IsNaN(number) || double.IsInfinity(number))
            ? Object(("number", number.ToString(CultureInfo.InvariantCulture))) : argument;

        private static Dictionary<string, object?> WriteTag(TagData tag, string positional, string named)
        {
            var range = tag.SourceRange;
            return Object(("name", tag.Name), (positional, tag.PositionalArgs.Select(WriteArgument)),
                (named, tag.NamedArgs.ToDictionary(pair => pair.Key, pair => (object?)WriteArgument(pair.Value))),
                ("duplicateNamedArgs", tag.DuplicateNamedArgs),
                ("sourceRange", Object(("line", range.Line), ("column", range.Column),
                    ("endLine", range.EndLine), ("endColumn", range.EndColumn))));
        }

        private static object Tags(List<TagData> tags) => tags.Select(tag => WriteTag(tag, "pos", "named"));
        private static object Step(StepNode node)
        {
            var fields = Object(("line", node.LineNumber), ("column", node.SourceColumn), ("tags", Tags(node.Tags)));
            switch (node)
            {
                case TextStep text:
                    fields.Add("kind", "text"); fields.Add("speaker", text.Speaker);
                    fields.Add("speakerSegments", text.SpeakerSegments?.Select(Segment));
                    fields.Add("variants", Map(text.TextVariants)); fields.Add("segments", Segments(text.TextVariantSegments));
                    break;
                case ControlFlowStep flow:
                    fields.Add("kind", "flow"); fields.Add("flow", flow.FlowType.ToString());
                    fields.Add("target", flow.TargetLabel);
                    break;
                case DirectiveStep directive:
                    fields.Add("kind", "directive"); fields.Add("name", directive.Name);
                    break;
                case ContainerStep container:
                    fields.Add("kind", "container"); fields.Add("name", container.Name);
                    fields.Add("conditions", container.Conditions.Select(Step));
                    fields.Add("items", container.Items.Select(item => Object(("id", item.Id), ("marker", item.Marker.ToString()),
                        ("line", item.LineNumber), ("tags", Tags(item.Tags)),
                        ("variants", Map(item.LabelVariants)), ("segments", Segments(item.LabelVariantSegments)),
                        ("steps", item.InlineSteps.Select(Step)), ("target", item.TargetJump == null ? null : Step(item.TargetJump)))));
                    break;
                case ConditionalStep conditional:
                    fields.Add("kind", "conditional");
                    fields.Add("branches", conditional.Branches.Select(branch => Object(
                        ("expression", branch.Expression), ("lineNumber", branch.LineNumber),
                        ("columnNumber", branch.ColumnNumber), ("tags", Tags(branch.Tags)),
                        ("steps", branch.Steps.Select(Step)),
                        ("choiceRange", branch.ChoiceRange is { } range ? new[] { range.Start, range.End } : null))));
                    break;
                default: throw new Ktory.Core.Common.KtoryException("Unsupported script node " + node.GetType().Name);
            }
            return fields;
        }

        internal static KtoryFile Decode(SnapshotJson root)
        {
            var file = new KtoryFile
            {
                SourceFingerprint = root.Opt("fingerprint"),
                DefaultLang = root.Opt("defaultLang"),
                HasExplicitDefaultLang = root.Flag("explicitDefault"),
                HasLocalization = root.Flag("localized"),
                TagCheckDisabled = root.Flag("tagCheckDisabled")
            };
            ReadStrings(root, "metadata", file.Metadata);
            foreach (var item in root.Field("speakers").Elements())
            {
                var speaker = new SpeakerDefinition { Id = item.Opt("id"), LineNumber = item.Num("line") };
                speaker.DefaultTags.AddRange(item.List("tags", ReadTag));
                speaker.Aliases.UnionWith(item.List("aliases", alias => alias.String()));
                ReadStrings(item, "names", speaker.DisplayNames);
                ReadSegments(item, speaker.DisplayNameSegments);
                file.AddSpeaker(speaker);
            }
            file.Blocks.Clear();
            foreach (var item in root.Field("blocks").Elements())
            {
                var block = new KtoryBlock(item.Str("label"), item.Flag("isRoot"))
                {
                    StartLineNumber = item.Num("start"),
                    EndLineNumber = item.Num("end")
                };
                block.DeclaredLanguages.DefaultLanguage = item.Opt("default");
                block.DeclaredLanguages.PrimaryLanguage = item.Opt("primary");
                block.DeclaredLanguages.SecondaryLanguage = item.Opt("secondary");
                block.Steps.AddRange(item.List("steps", ReadStep));
                file.AddBlock(block);
            }
            file.BindSectionLanguages();
            KtoryValidator.Validate(file);
            file.BindLexicalAutoScopes();
            return file;
        }

        private static void ReadStrings(SnapshotJson json, string key, Dictionary<string, string> destination)
        {
            foreach (var field in json.Field(key).Fields()) destination.Add(field.Key, field.Value.String());
        }

        private static TextSegment ReadSegment(SnapshotJson segment) => NativeProjection.ReadSegment(segment, ast: true);

        private static void ReadSegments(SnapshotJson json, Dictionary<string, IReadOnlyList<TextSegment>> destination)
        {
            foreach (var field in json.Field("segments").Fields())
                destination.Add(field.Key, Array.ConvertAll(field.Value.Elements(), ReadSegment));
        }

        private static TagData ReadTag(SnapshotJson tag) => NativeProjection.ReadTag(tag, "pos", "named", ast: true);

        private static StepNode ReadStep(SnapshotJson json)
        {
            StepNode step;
            switch (json.Str("kind"))
            {
                case "text":
                    var text = new TextStep { Speaker = json.Opt("speaker") };
                    var speakerSegments = json.List("speakerSegments", ReadSegment);
                    if (speakerSegments.Length > 0) text.SpeakerSegments = speakerSegments;
                    ReadStrings(json, "variants", text.TextVariants);
                    ReadSegments(json, text.TextVariantSegments);
                    step = text;
                    break;
                case "directive":
                    step = new DirectiveStep { Name = json.Str("name") };
                    break;
                case "flow":
                    step = new ControlFlowStep
                    {
                        FlowType = (ControlFlowType)Enum.Parse(typeof(ControlFlowType), json.Str("flow")),
                        TargetLabel = json.Opt("target")
                    };
                    break;
                case "container":
                    var container = new ContainerStep { Name = json.Str("name") };
                    container.Items.AddRange(json.List("items", ReadItem));
                    container.Conditions.AddRange(json.List("conditions", group => (ConditionalStep)ReadStep(group)));
                    step = container;
                    break;
                case "conditional":
                    var conditional = new ConditionalStep();
                    conditional.Branches.AddRange(json.List("branches", ReadBranch));
                    step = conditional;
                    break;
                default:
                    throw json.Error("unknown script node");
            }
            step.LineNumber = json.Num("line");
            step.SourceColumn = json.Num("column");
            step.Tags.AddRange(json.List("tags", ReadTag));
            return step;
        }

        private static ConditionalBranch ReadBranch(SnapshotJson json)
        {
            var branch = new ConditionalBranch
            {
                Expression = json.Opt("expression"),
                LineNumber = json.Num("lineNumber"),
                ColumnNumber = json.Num("columnNumber")
            };
            if (!json.Field("choiceRange").IsNull)
            {
                var range = json.List("choiceRange", value => value.Int());
                branch.ChoiceRange = (range[0], range[1]);
            }
            branch.Tags.AddRange(json.List("tags", ReadTag));
            branch.Steps.AddRange(json.List("steps", ReadStep));
            return branch;
        }

        private static ContainerItem ReadItem(SnapshotJson json)
        {
            var item = new ContainerItem
            {
                Id = json.Str("id"),
                Marker = json.Str("marker")[0],
                LineNumber = json.Num("line")
            };
            var target = json.Field("target");
            if (!target.IsNull) item.TargetJump = (ControlFlowStep)ReadStep(target);
            ReadStrings(json, "variants", item.LabelVariants);
            ReadSegments(json, item.LabelVariantSegments);
            item.InlineSteps.AddRange(json.List("steps", ReadStep));
            item.Tags.AddRange(json.List("tags", ReadTag));
            return item;
        }
    }
}
