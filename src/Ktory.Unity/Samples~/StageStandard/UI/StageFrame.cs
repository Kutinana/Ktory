using System;
using UnityEngine;

namespace Ktory.Unity.Stage
{
    // JSON delivered by the optional native reducer. Only State belongs in a save.
    [Serializable]
    public sealed class StageFrame
    {
        public string kind;
        public StageState state;
        public string[] changed;
        public StageCue[] shots;
        public StageAnimation[] animations;
        public StageWarning[] warnings;
        public float[] exitSeconds;
        public float hold;
        public bool Has(string tag) => Array.IndexOf(changed, tag) >= 0;
        internal StageAnimation AnimationFor(string target) =>
            animations == null ? null : Array.Find(animations, a => a.target == target);
    }

    [Serializable] public sealed class StageWarning { public int line; public string message, customAnimation; }

    [Serializable]
    public sealed class StageState
    {
        public StageCue bg, cg, pan, camera, tint, mask, bgm, ambience;
        public Cast portraits;
        public string activeSpeaker;
        public bool hidden;
        public float uiSeconds, uiOpacity, uiScale;

        [Serializable]
        public sealed class Cast
        {
            public StageCue left, center, right;
            public StageCue At(int index) => index == 0 ? left : index == 1 ? center : right;
        }
    }

    [Serializable]
    public sealed class StageCue
    {
        public string name, id, speaker, transition, from, direction, side, expression, motion, color;
        public float seconds, scale, x, y, strength, opacity, volume;
        public int line, expressionLine;
        public bool stopped, flip, coverUI, paused, loop;
        public bool Empty => string.IsNullOrEmpty(id);
        public bool Resident => !string.IsNullOrEmpty(speaker);
        public Color Paint(float alpha)
        {
            ColorUtility.TryParseHtmlString(color ?? "#000000", out Color c);
            c.a = alpha;
            return c;
        }
    }
}
