using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using Ktory.Core.Ast;
using Ktory.Core.Common;
using static Ktory.Core.Runtime.SnapshotJson;

namespace Ktory.Core.Runtime
{
    // Paths index steps and branch items within a section. Source lines and runtime IDs
    // are not addresses. A path is also checked against its original node kind on load.
    internal sealed class SessionSnapshotScript
    {
        private readonly KtoryFile _file;
        private readonly Dictionary<object, (string Section, string Path)> _addresses =
            new Dictionary<object, (string, string)>();
        private readonly Dictionary<string, Dictionary<string, object>> _locations =
            new Dictionary<string, Dictionary<string, object>>(StringComparer.OrdinalIgnoreCase);

        internal SessionSnapshotScript(KtoryFile file)
        {
            _file = file;
            foreach (var block in file.Blocks)
            {
                _locations.Add(block.Key, new Dictionary<string, object>(StringComparer.Ordinal));
                Index(block.Key, "", block.Value.Steps);
            }
        }

        private void Index(string section, string path, List<StepNode> steps)
        {
            Add(steps, section, path);
            for (int i = 0; i < steps.Count; i++)
            {
                var stepPath = Child(path, i);
                Add(steps[i], section, stepPath);
                if (!(steps[i] is ContainerStep container)) continue;
                for (int j = 0; j < container.Items.Count; j++)
                {
                    var itemPath = Child(stepPath, j);
                    Add(container.Items[j], section, itemPath);
                    Index(section, itemPath + "/steps", container.Items[j].InlineSteps);
                }
            }
        }

        private static string Child(string path, int index) => path + "/" + index.ToString(CultureInfo.InvariantCulture);

        private void Add(object value, string section, string path)
        {
            _addresses.TryAdd(value, (section, path));
            _locations[section].Add(path, value);
        }

        private static string Kind(object value) => value switch
        {
            ContainerItem item => "option " + item.Marker,
            ControlFlowStep flow => "flow " + flow.FlowType,
            List<StepNode> _ => "step list",
            _ => value.GetType().Name
        };

        internal object? Reference(object? value)
        {
            if (value == null) return null;
            if (!_addresses.TryGetValue(value, out var address))
                throw new KtoryControlFlowException("A session position no longer belongs to the current script.");
            return Object(("section", address.Section), ("path", address.Path), ("kind", Kind(value)));
        }

        internal T? Resolve<T>(SnapshotJson reference) where T : class
        {
            if (reference.IsNull) return null;
            var section = reference.Field("section").String();
            var path = reference.Field("path").String();
            var kind = reference.Field("kind").String();
            if (!_locations.TryGetValue(section, out var locations) || !locations.TryGetValue(path, out var entry))
                throw reference.Error($"section '{section}', path '{path}' ({kind}) was not found");
            if (!(entry is T result) || kind != Kind(entry))
                throw reference.Error($"section '{section}', path '{path}' expected {kind}, found {Kind(entry)}");
            return result;
        }

        internal T Require<T>(SnapshotJson reference) where T : class =>
            Resolve<T>(reference) ?? throw reference.Error("missing script location");

        internal object Cursor(List<StepNode> steps, int index) => Object(
            ("steps", Reference(steps)), ("index", index),
            ("previous", index > 0 ? Kind(steps[index - 1]) : null),
            ("next", index < steps.Count ? Kind(steps[index]) : null));

        internal (KtoryBlock Block, List<StepNode> Steps, int Index) ResolveCursor(SnapshotJson cursor)
        {
            var list = cursor.Field("steps");
            var steps = Require<List<StepNode>>(list);
            var section = list.Field("section").String();
            var path = list.Field("path").String();
            var index = cursor.Field("index").Int();
            var previous = cursor.Field("previous").OptionalString();
            var next = cursor.Field("next").OptionalString();
            if (index > steps.Count || previous != (index > 0 ? Kind(steps[index - 1]) : null) ||
                (next != null && (index == steps.Count || next != Kind(steps[index]))))
                throw cursor.Error($"section '{section}', path '{path}', cursor {index} no longer matches " +
                    $"(expected {previous ?? "start"} before and {next ?? "end"} after the cursor)");
            return (_file.Blocks[section], steps, index);
        }

        internal IEnumerable<ContainerItem> Items => _addresses.Keys.OfType<ContainerItem>();

        // The source hash includes edits outside the AST. Also hash the effective AST since
        // callers can construct or modify a KtoryFile directly.
        internal string GetFingerprint() => Fingerprint(Write(new object?[]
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

        internal static string Fingerprint(string text)
        {
            using var sha = SHA256.Create();
            return BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(text))).Replace("-", "").ToLowerInvariant();
        }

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
