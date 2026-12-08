using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    public partial class KtorySequencer
    {
        private CallFrame LoadFrame(SessionSnapshotScript script, SnapshotJson value)
        {
            var (block, steps, index) = script.ResolveCursor(value.Field("cursor"));
            var type = value.Field("type").String() switch
            {
                nameof(CallFrameType.SectionCall) => CallFrameType.SectionCall,
                nameof(CallFrameType.InlineBranch) => CallFrameType.InlineBranch,
                nameof(CallFrameType.ConditionalBranch) => CallFrameType.ConditionalBranch,
                _ => throw value.Error("unknown call frame type")
            };
            var container = script.Resolve<ContainerStep>(value.Field("container"));
            var returnToContainer = value.Field("returnToContainer").Bool();
            if ((returnToContainer || type == CallFrameType.InlineBranch) && container == null)
                throw value.Error("missing source container for call frame");
            if (container != null && (index == 0 || container != steps[index - 1]))
                throw value.Error($"the source container at line {container.LineNumber} does not precede the return cursor");
            return new CallFrame(block, index, steps, type, value.Field("loopDepth").Int())
            {
                SourceContainer = container, ReturnToContainer = returnToContainer, SavedAutoPolicy = LoadAuto(value.Field("auto"))
            };
        }

        private AutoPolicy? LoadAuto(SnapshotJson value)
        {
            if (value.IsNull) return null;
            var scope = value.Field("scope").OptionalString();
            KtoryBlock? block = null;
            if (scope != null && !File.TryGetBlock(scope, out block))
                throw value.Error($"AUTO scope section '{scope}' was not found");
            return new AutoPolicy(block, value.Field("estimated").Bool(), value.Field("seconds").Double())
            { Enabled = value.Field("enabled").Bool() };
        }

    }
}
