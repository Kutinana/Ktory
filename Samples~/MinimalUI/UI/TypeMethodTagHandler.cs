using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using UnityEngine;

namespace Ktory.Unity.MinimalUI
{
    // Presentation-only tag: validation happens once at dispatch; the renderer reads
    // the delivered payload to select its method without executing another tag action.
    public sealed class TypeMethodTagHandler : KtoryTagHandler
    {
        public override IEnumerable<string> TagNames => new[] { "typeMethod" };
        public override void Handle(TagData tag, KtoryTagContext ctx)
        {
            var method = tag.GetPositional<string>(0, tag.GetNamed<string>("method", ""));
            if (!Enum.TryParse(method, true, out TmpLinePresenter.Method selected) ||
                !Enum.IsDefined(typeof(TmpLinePresenter.Method), selected))
                Debug.LogWarning($"Unknown typeMethod '{method}' at line {ctx.LineNumber}.", this);
        }
    }
}
