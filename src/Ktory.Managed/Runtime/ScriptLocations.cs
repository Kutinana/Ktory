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
                IndexStep(section, Child(path, i), steps[i]);
        }

        private void IndexStep(string section, string path, StepNode step)
        {
            Add(step, section, path);
            if (step is ContainerStep container)
            {
                for (int j = 0; j < container.Items.Count; j++)
                {
                    var itemPath = Child(path, j);
                    Add(container.Items[j], section, itemPath);
                    Index(section, itemPath + "/steps", container.Items[j].InlineSteps);
                }
                for (int j = 0; j < container.Conditions.Count; j++)
                    IndexStep(section, Child(path + "/conditions", j), container.Conditions[j]);
            }
            else if (step is ConditionalStep conditional)
            {
                for (int j = 0; j < conditional.Branches.Count; j++)
                {
                    var branch = conditional.Branches[j];
                    var branchPath = Child(path + "/branches", j);
                    Add(branch, section, branchPath);
                    Index(section, branchPath + "/steps", branch.Steps);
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
            ConditionalBranch _ => "conditional branch",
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

    }
}
