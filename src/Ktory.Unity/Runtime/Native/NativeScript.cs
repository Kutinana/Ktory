using System.Collections.Generic;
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
                    ("names", Map(s.DisplayNames)), ("aliases", s.Aliases), ("tags", Tags(s.DefaultTags))))),
                ("blocks", blocks.Select(b => Object(("label", b.Label), ("isRoot", b.IsRoot),
                    ("start", b.StartLineNumber), ("end", b.EndLineNumber),
                    ("default", b.DeclaredLanguages.DefaultLanguage), ("primary", b.DeclaredLanguages.PrimaryLanguage),
                    ("secondary", b.DeclaredLanguages.SecondaryLanguage), ("steps", b.Steps.Select(Step))))));
        }

        private static object Map<T>(Dictionary<string, T> values) => values.ToDictionary(v => v.Key, v => (object?)v.Value);
        private static object Segments(Dictionary<string, IReadOnlyList<TextSegment>> segments) =>
            segments.ToDictionary(v => v.Key, v => (object?)v.Value.Select(s => Object(("content", s.Content), ("literal", s.IsLiteral))));
        private static object Tags(List<TagData> tags) => tags.Select(t => Object(("name", t.Name),
            ("pos", t.PositionalArgs), ("named", Map(t.NamedArgs))));
        private static object Step(StepNode node)
        {
            var fields = Object(("line", node.LineNumber), ("guard", node.GuardCondition),
                ("column", node.GuardColumn), ("expression", node.GuardExpressionSource), ("tags", Tags(node.Tags)));
            switch (node)
            {
                case TextStep text:
                    fields.Add("kind", "text"); fields.Add("speaker", text.Speaker);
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
                    fields.Add("items", container.Items.Select(item => Object(("id", item.Id), ("marker", item.Marker.ToString()),
                        ("line", item.LineNumber), ("guard", item.GuardCondition), ("column", item.GuardColumn),
                        ("expression", item.GuardExpressionSource), ("tags", Tags(item.Tags)),
                        ("variants", Map(item.LabelVariants)), ("segments", Segments(item.LabelVariantSegments)),
                        ("steps", item.InlineSteps.Select(Step)), ("target", item.TargetJump == null ? null : Step(item.TargetJump)))));
                    break;
                default: throw new Ktory.Core.Common.KtoryException("Unsupported script node " + node.GetType().Name);
            }
            return fields;
        }
    }
}
