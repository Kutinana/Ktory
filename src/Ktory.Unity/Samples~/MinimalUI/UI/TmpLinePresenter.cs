using System;
using System.Collections.Generic;
using TMPro;
using UnityEngine;

namespace Ktory.Unity.MinimalUI
{
    public sealed class TmpLinePresenter : KtoryLinePresenter
    {
        public enum Method { Typewriter, Fade, Instant }
        public TMP_Text speaker;
        public TMP_Text body;
        public TMP_Text secondary;
        public CanvasGroup group;
        public Method method = Method.Typewriter;
        [Min(1)] public float charsPerSecond = 35;
        [Min(0)] public float fadeDuration = 0.3f;
        private Method activeMethod;
        private float elapsed, speed, duration;
        private int characterCount;
        private bool finished;

        public override void Show(KtoryLine line)
        {
            activeMethod = method; speed = charsPerSecond; duration = fadeDuration;
            foreach (var tag in line.Payload.Tags)
            {
                if (!string.Equals(tag.Name, "typeMethod", StringComparison.OrdinalIgnoreCase)) continue;
                if (Enum.TryParse(tag.GetPositional<string>(0, ""), true, out Method chosen) && Enum.IsDefined(typeof(Method), chosen)) activeMethod = chosen;
                speed = tag.GetNamed<float>("charsPerSecond", speed);
                duration = tag.GetNamed<float>("duration", duration);
            }
            elapsed = 0; finished = false;
            Apply(line);
            body.maxVisibleCharacters = int.MaxValue;
            body.ForceMeshUpdate(true);
            characterCount = body.textInfo.characterCount;
            Paint();
        }

        private void Apply(KtoryLine line)
        {
            group.alpha = 1;
            if (speaker != null)
            {
                speaker.text = TmpText.Format(line.Payload.SpeakerName?.Primary);
                speaker.gameObject.SetActive(!string.IsNullOrEmpty(speaker.text));
            }
            body.text = TmpText.Format(line.Payload.Text.Primary);
            if (secondary != null)
            {
                secondary.text = TmpText.Format(line.Secondary);
                secondary.gameObject.SetActive(line.Secondary != null);
            }
        }

        private void Paint()
        {
            group.alpha = activeMethod == Method.Fade && duration > 0 ? Mathf.Clamp01(elapsed / duration) : 1;
            body.maxVisibleCharacters = activeMethod == Method.Typewriter
                ? Mathf.FloorToInt(elapsed * Mathf.Max(1, speed)) : int.MaxValue;
        }

        public override bool Tick(float dt)
        {
            if (finished) return false;
            elapsed += dt; Paint();
            if (activeMethod == Method.Typewriter && body.maxVisibleCharacters < characterCount) return false;
            if (activeMethod == Method.Fade && elapsed < duration) return false;
            RevealImmediately();
            return true;
        }

        public override void RevealImmediately()
        {
            finished = true;
            group.alpha = 1; body.maxVisibleCharacters = int.MaxValue;
        }
        public override void Refresh(KtoryLine line) { Apply(line); RevealImmediately(); }
        public override void Hide() { group.alpha = 0; }
        public override void Clear()
        {
            finished = true;
            if (body != null) body.text = "";
            if (speaker != null) speaker.text = "";
            if (secondary != null) secondary.text = "";
            if (group != null) Hide();
        }
    }
}
