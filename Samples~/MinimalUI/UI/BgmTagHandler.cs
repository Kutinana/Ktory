using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using UnityEngine;

namespace Ktory.Unity.MinimalUI
{
    public class BgmTagHandler : KtoryTagHandler
    {
        private const float DefaultVolume = 0.8f;
        public AudioSource source;
        public KtoryAudioSet audioSet;
        private float from, to;
        private double elapsed, duration;
        private bool fade, stopAfterFade;
        internal double? PausedPosition { get; private set; }

        public override IEnumerable<string> TagNames => new[] { "playBgm", "setBgmVolume", "pauseBgm", "stopBgm" };

        public override void Handle(TagData tag, KtoryTagContext ctx)
        {
            switch (tag.Name.ToLowerInvariant())
            {
                case "playbgm":
                    if (SampleTagArguments.TryRead(tag, ctx, out var play, 1, "track", "volume", "loop"))
                    {
                        var volume = SampleTagArguments.Number(play, "volume", DefaultVolume);
                        var loop = play.TryGetValue("loop", out var value) ? value : false;
                        if (!play.TryGetValue("track", out var track) || !(track is string id) || string.IsNullOrWhiteSpace(id))
                            ctx.Warn(tag, "Expected a non-empty 'track'.");
                        else if (!SampleTagArguments.IsFinite(volume))
                            ctx.Warn(tag, "Expected a finite number for 'volume'.");
                        else if (!(loop is bool repeat))
                            ctx.Warn(tag, "Expected a boolean for 'loop'.");
                        else
                            PlayBgm(id.Trim(), ClampVolume(volume), repeat);
                    }
                    break;
                case "setbgmvolume":
                    if (SampleTagArguments.TryRead(tag, ctx, out var set, 1, "volume", "seconds"))
                    {
                        var volume = SampleTagArguments.Number(set, "volume", double.NaN);
                        var seconds = SampleTagArguments.Number(set, "seconds", 0);
                        if (!SampleTagArguments.IsFinite(volume))
                            ctx.Warn(tag, "Expected a finite number for 'volume'.");
                        else if (!SampleTagArguments.IsFinite(seconds))
                            ctx.Warn(tag, "Expected a finite number for 'seconds'.");
                        else
                            FadeTo(ClampVolume(volume), seconds, false);
                    }
                    break;
                case "pausebgm":
                    if (SampleTagArguments.TryRead(tag, ctx, out _, 0))
                    {
                        fade = false;
                        if (source.isPlaying)
                            PausedPosition = source.time;
                        if (source.clip != null) source.Pause();
                    }
                    break;
                case "stopbgm":
                    if (SampleTagArguments.TryRead(tag, ctx, out var stop, 1, "seconds"))
                    {
                        var seconds = SampleTagArguments.Number(stop, "seconds", 0);
                        if (!SampleTagArguments.IsFinite(seconds))
                            ctx.Warn(tag, "Expected a finite number for 'seconds'.");
                        else
                            StopBgm(seconds);
                    }
                    break;
            }
        }

        private static float ClampVolume(double volume) => (float)Math.Max(0, Math.Min(1, volume));

        public virtual void PlayBgm(string id, float volume, bool loop)
        {
            var clip = audioSet == null ? null : audioSet.Find(id);
            if (clip == null) { Debug.LogWarning($"Missing BGM '{id}'.", this); return; }
            fade = false; source.loop = loop; source.volume = Mathf.Clamp01(volume);
            if (source.clip == clip)
            {
                if (PausedPosition.HasValue) source.UnPause();
                else if (!source.isPlaying) source.Play();
            }
            else { source.Stop(); source.clip = clip; source.Play(); }
            PausedPosition = null;
        }

        internal void ResetPlaybackPosition()
        {
            if (source == null || source.clip == null || source.clip.loadState != AudioDataLoadState.Loaded) return;
            source.time = 0;
            if (PausedPosition.HasValue) PausedPosition = 0;
        }

        public void StopBgm(double seconds = 0) => FadeTo(0, seconds, true);

        private void FadeTo(float volume, double seconds, bool stop)
        {
            if (source == null || source.clip == null) return;
            from = source.volume; to = volume; elapsed = 0; duration = Math.Max(0, seconds);
            stopAfterFade = stop; fade = true; Tick(0);
        }
        public override void Tick(float dt)
        {
            if (!fade) return;
            elapsed += dt;
            source.volume = Mathf.Lerp(from, to, duration == 0 ? 1 : (float)(elapsed / duration));
            if (elapsed < duration) return;
            fade = false;
            if (stopAfterFade) Clear();
        }
        public override void Clear()
        {
            fade = false; PausedPosition = null;
            if (source != null) { source.Stop(); source.clip = null; }
        }
    }
}
