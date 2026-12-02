using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using Ktory.Core.Runtime;
using UnityEngine;
using UnityEngine.UI;

namespace Ktory.Unity.MinimalUI
{
    public sealed class PortraitTagHandler : KtoryTagHandler
    {
        internal const float ExitDuration = 0.25f;

        public enum Slot { Left, Right }
        public Slot defaultSlot;
        public KtoryPortraitSet portraits;
        public Image left;
        public Image right;
        private int pendingLine = -1;
        private string leftId, rightId;
        private readonly SlotTransition leftTransition = new SlotTransition();
        private readonly SlotTransition rightTransition = new SlotTransition();
        public override IEnumerable<string> TagNames => new[] { "portrait" };

        public override void Handle(TagData tag, KtoryTagContext ctx)
        {
            if (ctx.IsMain && pendingLine != ctx.LineNumber)
            {
                leftId = rightId = null;
                pendingLine = ctx.LineNumber;
            }

            if (!SampleTagArguments.TryRead(tag, ctx, out var args, 2, "id", "side")) return;
            if (!args.TryGetValue("id", out var idValue) || !(idValue is string id) || string.IsNullOrWhiteSpace(id))
            {
                ctx.Warn(tag, "Expected a non-empty 'id'.");
                return;
            }

            var side = args.TryGetValue("side", out var sideValue) ? (sideValue as string)?.Trim() : defaultSlot.ToString();
            bool isLeft = string.Equals(side, "left", StringComparison.OrdinalIgnoreCase);
            if (!isLeft && !string.Equals(side, "right", StringComparison.OrdinalIgnoreCase))
            {
                ctx.Warn(tag, "Expected 'side' to be left or right.");
                return;
            }

            if (!ctx.IsMain) return;
            if (isLeft) leftId = id.Trim();
            else rightId = id.Trim();
        }

        public override void OnBeat(KtoryLine line)
        {
            if (!line.IsMain) return;
            bool matches = pendingLine == line.Payload.LineNumber;
            if (line.Payload.StepType != StepType.Text && !matches) return;

            leftTransition.Show(left, Resolve(matches ? leftId : null));
            rightTransition.Show(right, Resolve(matches ? rightId : null));
            pendingLine = -1; leftId = rightId = null;
        }

        private Sprite Resolve(string id)
        {
            if (id == null || string.Equals(id, "none", StringComparison.OrdinalIgnoreCase)) return null;
            var sprite = portraits == null ? null : portraits.Find(id);
            if (sprite == null) Debug.LogWarning($"Portrait '{id}' is missing.", this);
            return sprite;
        }

        public override void Tick(float dt)
        {
            leftTransition.Tick(dt);
            rightTransition.Tick(dt);
        }

        public override void Clear()
        {
            pendingLine = -1;
            leftId = rightId = null;
            leftTransition.Clear(left);
            rightTransition.Clear(right);
        }

        public void FadeOut()
        {
            leftTransition.Show(left, null);
            rightTransition.Show(right, null);
        }

        private sealed class SlotTransition
        {
            private const float EnterDuration = 0.3f;
            private const float SwapExitDuration = 0.15f;
            private const float SwapEnterDuration = 0.25f;
            private const float Rise = 16f;
            private Image image;
            private Sprite target;
            private Vector2 restPosition, startPosition;
            private float startAlpha, elapsed, duration;
            private bool exiting;

            private void Bind(Image surface)
            {
                if (image == surface) return;
                image = surface;
                if (image != null) restPosition = image.rectTransform.anchoredPosition;
            }

            public void Clear(Image surface)
            {
                Bind(surface);
                target = null;
                duration = 0;
                if (image != null) ResetImage();
            }

            public void Show(Image surface, Sprite sprite)
            {
                if (image != surface) Clear(surface);
                if (image == null || target == sprite) return;
                target = sprite;
                if (image.sprite == null) Enter(EnterDuration);
                else if (image.sprite == target) Begin(EnterDuration, false);
                else Begin(target == null ? ExitDuration : SwapExitDuration, true);
            }

            private void Enter(float seconds)
            {
                image.sprite = target;
                image.enabled = true;
                Paint(0, restPosition - Vector2.up * Rise);
                Begin(seconds, false);
            }

            private void Begin(float seconds, bool fadeOut)
            {
                elapsed = 0;
                duration = seconds;
                exiting = fadeOut;
                startAlpha = image.color.a;
                startPosition = image.rectTransform.anchoredPosition;
            }

            public void Tick(float dt)
            {
                if (image == null || duration <= 0) return;
                if (exiting)
                {
                    float consumed = Mathf.Min(dt, duration - elapsed);
                    elapsed += consumed;
                    Paint(Mathf.Lerp(startAlpha, 0, elapsed / duration), startPosition);
                    if (elapsed < duration) return;
                    if (target == null) { ResetImage(); return; }
                    Enter(SwapEnterDuration);
                    dt -= consumed;
                }

                elapsed = Mathf.Min(elapsed + dt, duration);
                float t = elapsed / duration;
                float remaining = 1 - t;
                float eased = 1 - remaining * remaining * remaining;
                Paint(Mathf.Lerp(startAlpha, 1, eased), Vector2.Lerp(startPosition, restPosition, eased));
                if (elapsed >= duration) duration = 0;
            }

            private void ResetImage()
            {
                image.enabled = false;
                image.sprite = null;
                duration = 0;
                Paint(0, restPosition);
            }

            private void Paint(float alpha, Vector2 position)
            {
                var tint = image.color;
                tint.a = alpha;
                image.color = tint;
                image.rectTransform.anchoredPosition = position;
            }
        }
    }
}
