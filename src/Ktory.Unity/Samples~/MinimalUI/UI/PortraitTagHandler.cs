using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using UnityEngine;
using UnityEngine.UI;

namespace Ktory.Unity.MinimalUI
{
    public sealed class PortraitTagHandler : KtoryTagHandler
    {
        public enum Slot { Left, Right }
        public Slot defaultSlot;
        public KtoryPortraitSet portraits;
        public Image left;
        public Image right;
        private int pendingLine = -1;
        private string leftId, rightId;
        public override IEnumerable<string> TagNames => new[] { "portrait", "char", "portrait_left", "portrait_right", "portraitleft", "portraitright" };

        public override void Handle(TagData tag, KtoryTagContext ctx)
        {
            if (!ctx.IsMain) return;
            if (pendingLine != ctx.LineNumber) { leftId = rightId = null; pendingLine = ctx.LineNumber; }
            string id = tag.GetNamed<string>("id", tag.GetNamed<string>("char", tag.GetNamed<string>("name", tag.GetPositional<string>(0))));
            string slot = tag.GetNamed<string>("side", tag.GetNamed<string>("slot", tag.GetNamed<string>("pos", tag.GetPositional<string>(1))));
            if (string.Equals(id, "left", StringComparison.OrdinalIgnoreCase) || string.Equals(id, "right", StringComparison.OrdinalIgnoreCase))
            { var swap = id; id = slot; slot = swap; }
            if (string.IsNullOrEmpty(slot))
            {
                if (tag.Name.ToLowerInvariant().Contains("left")) slot = "left";
                else if (tag.Name.ToLowerInvariant().Contains("right")) slot = "right";
                else slot = defaultSlot.ToString();
            }
            if (string.Equals(slot, "left", StringComparison.OrdinalIgnoreCase)) leftId = id;
            else if (string.Equals(slot, "right", StringComparison.OrdinalIgnoreCase)) rightId = id;
            else Debug.LogWarning($"Unknown portrait slot '{slot}' at line {ctx.LineNumber}.", this);
        }

        public override void OnBeat(KtoryLine line)
        {
            if (!line.IsMain || line.Payload.StepType != Ktory.Core.Runtime.StepType.Text) return;
            bool matches = pendingLine == line.Payload.LineNumber;
            Apply(left, matches ? leftId : null);
            Apply(right, matches ? rightId : null);
            pendingLine = -1; leftId = rightId = null;
        }
        private void Apply(Image image, string id)
        {
            if (image == null) return;
            var sprite = string.IsNullOrEmpty(id) || Array.Exists(new[] { "none", "hide", "clear", "off" }, x => string.Equals(x, id, StringComparison.OrdinalIgnoreCase))
                ? null : portraits == null ? null : portraits.Find(id);
            image.sprite = sprite;
            image.enabled = sprite != null;
            if (sprite == null && !string.IsNullOrEmpty(id) && !Array.Exists(new[] { "none", "hide", "clear", "off" }, x => string.Equals(x, id, StringComparison.OrdinalIgnoreCase)))
                Debug.LogWarning($"Portrait '{id}' is missing.", this);
        }
        public override void Clear() { pendingLine = -1; leftId = rightId = null; Apply(left, null); Apply(right, null); }
    }
}
