using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Ktory.Core.Ast;
using Ktory.Core.Common;
using static Ktory.Core.Runtime.SnapshotJson;

namespace Ktory.Core.Runtime
{
    // Paths index steps and branch items within a section. Source lines and runtime IDs
    // are not addresses. A path is also checked against its original node kind on load.
    internal sealed partial class SessionSnapshotScript
    {
        // The source hash includes edits outside the AST. Also hash the effective AST since
        // callers can construct or modify a KtoryFile directly.
        internal string GetFingerprint() => SourceHash.Fingerprint(Write(new object?[]
        {
            _file.SourceFingerprint, _file.DefaultLang, _file.HasExplicitDefaultLang, _file.TagCheckDisabled,
            _file.Speakers.Select(speaker => new object?[]
            {
                speaker.Id, speaker.LineNumber, speaker.Aliases.OrderBy(alias => alias, StringComparer.Ordinal),
                Values(speaker.DisplayNames), Tags(speaker.DefaultTags)
            }),
            _file.Blocks.OrderBy(block => block.Key, StringComparer.Ordinal).Select(block => new object?[]
            {
                block.Key, block.Value.Label, block.Value.IsRoot, block.Value.StartLineNumber, block.Value.EndLineNumber,
                block.Value.DeclaredLanguages.DefaultLanguage, block.Value.DeclaredLanguages.PrimaryLanguage,
                block.Value.DeclaredLanguages.SecondaryLanguage, block.Value.Steps.Select(Describe)
            })
        }));

        private static object Describe(StepNode step)
        {
            object? contents = step switch
            {
                TextStep text => new object?[] { text.Speaker, Values(text.TextVariants), Segments(text.TextVariantSegments) },
                DirectiveStep directive => directive.Name,
                ControlFlowStep flow => flow.TargetLabel,
                ContainerStep container => new object?[] { container.Name, container.Items.Select(item => new object?[]
                {
                    item.Marker.ToString(), item.LineNumber, item.GuardCondition, Tags(item.Tags),
                    Values(item.LabelVariants), Segments(item.LabelVariantSegments),
                    item.TargetJump == null ? null : Describe(item.TargetJump), item.InlineSteps.Select(Describe)
                }) },
                _ => null
            };
            return new object?[] { Kind(step), step.LineNumber, step.GuardCondition, Tags(step.Tags), contents };
        }

        private static object Values(Dictionary<string, string> values) =>
            values.Select(value => new[] { value.Key, value.Value });

        private static object Segments(Dictionary<string, IReadOnlyList<TextSegment>> segments) =>
            segments.Select(variant => new object[] { variant.Key,
                variant.Value.Select(segment => new object[] { segment.Content, segment.IsLiteral }) });

        private static object Tags(List<TagData> tags) => tags.Select(tag => new object?[]
        {
            tag.Name, tag.PositionalArgs.Select(Argument), tag.NamedArgs.Select(arg => new object?[] { arg.Key, Argument(arg.Value) })
        });

        private static object? Argument(object? value) => value == null ? null : new[]
        {
            value.GetType().FullName, Convert.ToString(value, CultureInfo.InvariantCulture)
        };
    }
}
