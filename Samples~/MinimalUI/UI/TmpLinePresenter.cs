using System;
using System.Collections.Generic;
using TMPro;
using Ktory.Core.Runtime;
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
        public LanguageFonts fonts;
        public Method method = Method.Typewriter;
        [Min(1)] public float charsPerSecond = 35;
        [Min(0)] public float fadeDuration = 0.3f;
        public bool visualFades;
        public CanvasGroup outgoingGroup;
        public TMP_Text outgoingBody;
        public TMP_Text outgoingSecondary;
        private Method activeMethod;
        private double elapsed, pausedSeconds;
        private float speed, duration;
        private int characterCount, nextPause;
        private readonly List<(int Offset, double Seconds)> pauses = new List<(int Offset, double Seconds)>();
        private bool finished;
        private bool showLyrics;
        private Dictionary<Material, Material> lyricMaterials;

        internal bool IsFadingOut => visualFades && !showLyrics &&
            (group.alpha > 0 || (outgoingGroup != null && outgoingGroup.alpha > 0));

        public override void Show(KtoryLine line)
        {
            if (visualFades)
            {
                if (group.alpha > 0 && outgoingGroup != null)
                {
                    CopyLyrics(body, outgoingBody);
                    CopyLyrics(secondary, outgoingSecondary);
                    outgoingGroup.alpha = group.alpha;
                }
                Apply(line);
                body.maxVisibleCharacters = int.MaxValue;
                if (secondary != null) secondary.maxVisibleCharacters = int.MaxValue;
                group.alpha = fadeDuration > 0 ? 0 : 1;
                showLyrics = true;
                finished = false;
                return;
            }

            activeMethod = method; speed = charsPerSecond; duration = fadeDuration;
            foreach (var tag in line.Payload.Tags)
            {
                if (!string.Equals(tag.Name, "typeMethod", StringComparison.OrdinalIgnoreCase)) continue;
                var requestedMethod = tag.GetPositional<string>(0, tag.GetNamed<string>("method", ""));
                if (Enum.TryParse(requestedMethod, true, out Method chosen) && Enum.IsDefined(typeof(Method), chosen)) activeMethod = chosen;
                speed = tag.GetNamed<float>("charsPerSecond", speed);
                duration = tag.GetNamed<float>("duration", duration);
            }
            elapsed = 0; finished = false;
            pauses.Clear();
            nextPause = 0;
            pausedSeconds = 0;
            speed = Mathf.Max(1, speed);
            Apply(line, collectPauses: activeMethod == Method.Typewriter);
            body.maxVisibleCharacters = int.MaxValue;
            body.ForceMeshUpdate(true);
            characterCount = body.textInfo.characterCount;
            // TMP reports source offsets for its laid-out characters, including sprites.
            // Use its mapping so native rich text never consumes a typewriter step.
            int visible = 0;
            for (int i = 0; i < pauses.Count; i++)
            {
                var pause = pauses[i];
                while (visible < characterCount && body.textInfo.characterInfo[visible].index < pause.Offset)
                    visible++;
                pauses[i] = (visible, pause.Seconds);
            }
            Paint();
        }

        private void Apply(KtoryLine line, bool collectPauses = false)
        {
            string language = LanguageFonts.LanguageOf(line.Payload.Text.Primary);
            if (speaker != null)
            {
                if (fonts != null) fonts.Apply(speaker, LanguageFonts.LanguageOf(line.Payload.SpeakerName?.Primary) ?? language, semiBold: true);
                speaker.text = TmpText.Format(line.Payload.SpeakerName?.Primary);
                speaker.gameObject.SetActive(!string.IsNullOrEmpty(speaker.text));
            }
            if (fonts != null) fonts.Apply(body, language);
            if (visualFades) Outline(body);
            body.text = TmpText.Format(line.Payload.Text.Primary, collectPauses ? pauses : null);
            ApplySecondary(line);
        }

        private void ApplySecondary(KtoryLine line)
        {
            if (secondary != null)
            {
                if (fonts != null) fonts.Apply(secondary, LanguageFonts.LanguageOf(line.Secondary));
                if (visualFades) Outline(secondary);
                secondary.text = TmpText.Format(line.Secondary);
                secondary.gameObject.SetActive(line.Secondary != null);
            }
        }

        private void Outline(TMP_Text text)
        {
            var source = text.font != null ? text.font.material : null;
            if (source == null || !source.HasProperty("_OutlineWidth")) return;
            lyricMaterials ??= new Dictionary<Material, Material>();
            if (!lyricMaterials.TryGetValue(source, out var material))
            {
                // Each outline material must keep the atlas of its own font.
                material = new Material(source) { hideFlags = HideFlags.DontSave };
                material.SetColor("_OutlineColor", new Color32(9, 12, 19, 210));
                material.SetFloat("_OutlineWidth", 0.15f);
                material.EnableKeyword("OUTLINE_ON");
                lyricMaterials.Add(source, material);
            }
            text.fontSharedMaterial = material;
        }

        private void CopyLyrics(TMP_Text from, TMP_Text to)
        {
            if (from == null || to == null) return;
            if (to.font != from.font && from.font != null) to.font = from.font;
            Outline(to);
            to.text = from.text;
            to.gameObject.SetActive(from.gameObject.activeSelf);
        }

        private void Paint()
        {
            group.alpha = activeMethod == Method.Fade && duration > 0 ? Mathf.Clamp01((float)(elapsed / duration)) : 1;
            if (activeMethod != Method.Typewriter)
            {
                body.maxVisibleCharacters = int.MaxValue;
                return;
            }

            // Using absolute elapsed time preserves leftover time across a pause and
            // allows a single update to cross several explicit waits in source order.
            double typingSeconds = elapsed - pausedSeconds;
            while (nextPause < pauses.Count)
            {
                var pause = pauses[nextPause];
                double startsAt = pause.Offset / (double)speed;
                if (typingSeconds < startsAt) break;
                if (typingSeconds < startsAt + pause.Seconds)
                {
                    body.maxVisibleCharacters = pause.Offset;
                    return;
                }
                typingSeconds -= pause.Seconds;
                pausedSeconds += pause.Seconds;
                nextPause++;
            }
            body.maxVisibleCharacters = (int)Math.Min(characterCount, Math.Floor(typingSeconds * speed));
        }

        public override bool Tick(float dt)
        {
            if (finished) return false;
            if (visualFades)
            {
                finished = true;
                return true;
            }
            elapsed += dt; Paint();
            if (activeMethod == Method.Typewriter && (body.maxVisibleCharacters < characterCount || nextPause < pauses.Count)) return false;
            if (activeMethod == Method.Fade && elapsed < duration) return false;
            RevealImmediately();
            return true;
        }

        public override void RevealImmediately()
        {
            finished = true;
            if (!visualFades) group.alpha = 1;
            body.maxVisibleCharacters = int.MaxValue;
        }

        public override void TickVisuals(float dt)
        {
            if (!visualFades) return;
            float step = fadeDuration > 0 ? dt / fadeDuration : 1;
            group.alpha = Mathf.MoveTowards(group.alpha, showLyrics ? 1 : 0, step);
            if (outgoingGroup != null)
                outgoingGroup.alpha = Mathf.MoveTowards(outgoingGroup.alpha, 0, step);
        }

        public override void Refresh(KtoryLine line)
        {
            if (line.LanguageChange == LanguageRefreshChange.PrimaryChanged)
            {
                Apply(line);
                RevealImmediately();
            }
            else if (line.LanguageChange == LanguageRefreshChange.SecondaryOnly) ApplySecondary(line);
        }
        public override void Hide()
        {
            showLyrics = false;
            if (!visualFades || fadeDuration <= 0) group.alpha = 0;
        }

        public override void Retire()
        {
            if (visualFades) Hide();
            else Clear();
        }

        public override void Clear()
        {
            finished = true;
            showLyrics = false;
            if (body != null) body.text = "";
            if (speaker != null) speaker.text = "";
            if (secondary != null) secondary.text = "";
            if (group != null) group.alpha = 0;
            if (outgoingBody != null) outgoingBody.text = "";
            if (outgoingSecondary != null) outgoingSecondary.text = "";
            if (outgoingGroup != null) outgoingGroup.alpha = 0;
        }

        private void OnDestroy()
        {
            if (lyricMaterials == null) return;
            foreach (var material in lyricMaterials.Values) Destroy(material);
        }
    }
}
