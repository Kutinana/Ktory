using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text.RegularExpressions;
using Ktory.Core.Ast;
using UnityEngine;

namespace Ktory.Unity.MinimalUI
{
    public class BgmTagHandler : KtoryTagHandler
    {
        public AudioSource source;
        public KtoryAudioSet audioSet;
        private float from, to, elapsed, duration;
        private bool fade, stopAfterFade, paused;
        public override IEnumerable<string> TagNames => new[] { "playbgm", "bgm", "play_bgm", "setbgmvolume", "bgmvolume", "set_bgm_volume", "fadebgm", "fade_bgm", "pausebgm", "pause_bgm", "stopbgm", "stop_bgm" };

        private static object Named(TagData tag, params string[] aliases)
        {
            foreach (string alias in aliases)
                if (tag.NamedArgs.TryGetValue(alias, out var value) && value != null) return value;
            return null;
        }
        private static object Positional(TagData tag, int index) =>
            index < tag.PositionalArgs.Count ? tag.PositionalArgs[index] : null;

        private static float? Number(object value)
        {
            if (value == null) return null;
            string s = Convert.ToString(value, CultureInfo.InvariantCulture);
            var match = Regex.Match(s, @"(?:volume|vol|target|duration|time|fade)\s*[:=]\s*([0-9.]+)", RegexOptions.IgnoreCase);
            if (match.Success) s = match.Groups[1].Value;
            return float.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out float number)
                && !float.IsNaN(number) && !float.IsInfinity(number) ? (float?)number : null;
        }

        private static float NumericArg(TagData tag, int position, float fallback, params string[] aliases) =>
            Number(Named(tag, aliases)) ?? Number(Positional(tag, position)) ?? fallback;

        private static string TrackArg(TagData tag)
        {
            foreach (var alias in new[] { "track", "file", "src", "name" })
            {
                string value = tag.GetNamed<string>(alias);
                if (!string.IsNullOrEmpty(value)) return value;
            }
            return tag.GetPositional<string>(0);
        }

        public override void Handle(TagData tag, KtoryTagContext ctx)
        {
            switch (tag.Name.ToLowerInvariant())
            {
                case "playbgm": case "bgm": case "play_bgm":
                    var track = TrackArg(tag);
                    if (!string.IsNullOrEmpty(track)) PlayBgm(track, NumericArg(tag, 1, 0.5f, "volume", "vol"), tag.GetNamed<bool>("loop", false));
                    break;
                case "setbgmvolume": case "bgmvolume": case "set_bgm_volume": case "fadebgm": case "fade_bgm":
                    FadeTo(NumericArg(tag, 0, 1, "volume", "target", "vol"), NumericArg(tag, 1, 0, "duration", "time", "fade", "seconds"), false);
                    break;
                case "pausebgm": case "pause_bgm":
                    source.Pause(); paused = true; break;
                case "stopbgm": case "stop_bgm":
                    FadeTo(0, NumericArg(tag, 0, 0, "duration", "fade", "seconds"), true); break;
            }
        }

        public virtual void PlayBgm(string id, float volume, bool loop)
        {
            var clip = audioSet == null ? null : audioSet.Find(id);
            if (clip == null) { Debug.LogWarning($"Missing BGM '{id}'.", this); return; }
            fade = false; source.loop = loop; source.volume = Mathf.Clamp01(volume);
            if (source.clip == clip)
            {
                if (paused) source.UnPause();
                else if (!source.isPlaying) source.Play();
            }
            else { source.Stop(); source.clip = clip; source.Play(); }
            paused = false;
        }
        private void FadeTo(float volume, float seconds, bool stop)
        {
            from = source.volume; to = Mathf.Clamp01(volume); elapsed = 0; duration = Mathf.Max(0, seconds);
            stopAfterFade = stop; fade = true; Tick(0);
        }
        public override void Tick(float dt)
        {
            if (!fade) return;
            elapsed += dt;
            source.volume = Mathf.Lerp(from, to, duration == 0 ? 1 : Mathf.Clamp01(elapsed / duration));
            if (elapsed < duration) return;
            fade = false;
            if (stopAfterFade) Clear();
        }
        public override void Clear()
        {
            fade = false; paused = false;
            if (source != null) { source.Stop(); source.clip = null; }
        }
    }
}
