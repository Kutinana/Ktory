using System.Collections.Generic;
using UnityEngine;

namespace Ktory.Unity.Stage
{
    internal sealed class StageAudio
    {
        private readonly Transform parent;
        private readonly StageResolver assets;
        internal AudioSource Music => music.source;
        private readonly Channel music = new Channel(), ambience = new Channel();
        private readonly AudioSource se, voice;
        private readonly List<Fade> fades = new List<Fade>();

        private sealed class Channel
        {
            public string id;
            public bool paused;
            public AudioSource source;
        }

        private sealed class Fade
        {
            public AudioSource source;
            public float start, goal, elapsed, seconds;
            public bool retire;
        }

        internal StageAudio(Transform parent, StageResolver assets)
        {
            this.parent = parent;
            this.assets = assets;
            se = Source("Effects");
            voice = Source("Voice");
        }

        private AudioSource Source(string name)
        {
            var child = new GameObject(name);
            child.transform.SetParent(parent, false);
            var source = child.AddComponent<AudioSource>();
            source.playOnAwake = false;
            return source;
        }

        private static void Retire(AudioSource source)
        {
            source.Stop();
            Object.Destroy(source.gameObject);
        }

        private void Volume(AudioSource source, float volume, float seconds, bool retire = false)
        {
            fades.RemoveAll(f => f.source == source);
            if (seconds <= 0)
            {
                source.volume = volume;
                if (retire) Retire(source);
                return;
            }
            fades.Add(new Fade { source = source, start = source.volume, goal = volume, seconds = seconds, retire = retire });
        }

        internal void Tick(float delta)
        {
            for (int i = fades.Count - 1; i >= 0; --i)
            {
                var fade = fades[i];
                fade.elapsed += delta;
                fade.source.volume = Mathf.Lerp(fade.start, fade.goal, fade.elapsed / fade.seconds);
                if (fade.elapsed < fade.seconds) continue;
                if (fade.retire) Retire(fade.source);
                fades.RemoveAt(i);
            }
        }

        private void Set(Channel channel, string kind, StageCue item, bool play, bool instant)
        {
            float seconds = instant ? 0 : item.seconds;
            if (channel.source != null && channel.id != item.id)
            {
                Volume(channel.source, 0, channel.paused ? 0 : seconds, true);
                channel.source = null;
                channel.paused = false;
            }
            if (item.Empty) return;
            if (channel.source == null)
            {
                var clip = assets.Load<AudioClip>(kind, item);
                if (!clip) return;
                channel.id = item.id;
                channel.source = Source(kind);
                channel.source.clip = clip;
                if (kind == "bgm") seconds = 0;
                channel.source.volume = seconds > 0 ? 0 : item.volume;
                channel.source.Play();
            }
            else if (play && kind == "bgm" && !instant) seconds = 0.15f;
            var source = channel.source;
            source.loop = item.loop;
            if (item.paused && !channel.paused) source.Pause();
            else if (!item.paused && channel.paused) source.UnPause();
            else if (play && !item.paused && !source.isPlaying) source.Play();
            channel.paused = item.paused;
            Volume(source, item.volume, item.paused ? 0 : seconds);
        }

        internal void Apply(StageFrame frame, bool instant)
        {
            if (instant || frame.Has("playbgm") || frame.Has("pausebgm") || frame.Has("stopbgm") || frame.Has("setbgmvolume"))
                Set(music, "bgm", frame.state.bgm, frame.Has("playbgm"), instant);
            if (instant || frame.Has("playambience") || frame.Has("stopambience"))
                Set(ambience, "ambience", frame.state.ambience, frame.Has("playambience"), instant);
            if (frame.kind == "line") voice.Stop();
            foreach (var shot in frame.shots)
            {
                if (shot.name == "voice")
                {
                    voice.Stop();
                    voice.clip = assets.Load<AudioClip>("voice", shot);
                    voice.volume = shot.volume;
                    if (voice.clip != null) voice.Play();
                }
                if (shot.name == "playse")
                {
                    var clip = assets.Load<AudioClip>("se", shot);
                    if (clip != null) se.PlayOneShot(clip, shot.volume);
                }
            }
        }

        internal double? Position => Music != null && (music.paused || Music.isPlaying) ? Music.time : (double?)null;
        internal float AmbiencePosition => ambience.source != null ? ambience.source.time : 0;
        internal void Seek(float bgm, float ambient)
        {
            if (Music != null) Music.time = bgm;
            if (ambience.source != null) ambience.source.time = ambient;
        }

        internal void Clear()
        {
            foreach (var f in fades) if (f.retire && f.source != null) Retire(f.source);
            fades.Clear();
            foreach (var channel in new[] { music, ambience })
            {
                if (channel.source != null) Retire(channel.source);
                channel.source = null;
                channel.paused = false;
            }
            if (se != null) se.Stop();
            if (voice != null) voice.Stop();
        }
    }
}
