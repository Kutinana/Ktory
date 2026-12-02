using UnityEngine;

namespace Ktory.Unity.MinimalUI
{
    public sealed class AudioSourceClockSource : KtoryClockSource
    {
        public string sourceName = "music.position";
        public AudioSource source;
        public override string SourceName => sourceName;
        public override double? ReadPosition() => source != null && source.clip != null && source.isPlaying
            && source.clip.loadState == AudioDataLoadState.Loaded ? (double?)source.time : null;
    }
}
