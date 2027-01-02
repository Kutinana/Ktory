using System;
using UnityEngine;

namespace Ktory.Unity.Stage
{
    /// <summary>A transient offset in viewport units, with scale relative to the resting size.</summary>
    public readonly struct StageSample
    {
        public readonly Vector2 Offset;
        public readonly float Scale, Opacity;

        public StageSample(Vector2 offset, float scale = 1, float opacity = 1)
        {
            Offset = offset;
            Scale = scale;
            Opacity = opacity;
        }
    }

    /// <summary>The native reducer supplies validated parameters and stores the endpoint separately.</summary>
    [Serializable]
    public sealed class StageAnimation
    {
        public string target = "", name = "", direction = "", easing = "";
        public bool entering;
        public float seconds, from, to, height;
        [NonSerialized] public Func<float, StageSample>? SampleCustom;

        public StageSample Evaluate(float progress)
        {
            float t = Mathf.Clamp01(progress);
            switch (easing)
            {
                case "easeIn": t *= t; break;
                case "easeOut": t *= 2 - t; break;
                case "easeInOut": t = t < .5f ? 2 * t * t : 1 - 2 * (1 - t) * (1 - t); break;
            }
            if (SampleCustom != null) return SampleCustom(t);
            switch (name)
            {
                case "fade":
                    return new StageSample(Vector2.zero, opacity: Mathf.Lerp(from, to, t));
                case "scale":
                    // An entering actor already has its terminal scale in the saved layout.
                    return new StageSample(Vector2.zero, Mathf.Lerp(from, to, t) / (entering ? to : 1));
                case "slide":
                case "jump":
                    Vector2 axis = direction == "left" ? Vector2.left : direction == "right" ? Vector2.right :
                        direction == "top" ? Vector2.up : Vector2.down;
                    var offset = axis * (.12f * (entering ? 1 - t : t));
                    if (name == "jump") offset.y += height * 4 * t * (1 - t);
                    return new StageSample(offset);
                default:
                    return new StageSample(Vector2.zero);
            }
        }
    }
}
