using UnityEngine;

namespace Ktory.Unity.MinimalUI
{
    public sealed class AudioSourceClockSource : KtoryClockSource
    {
        public string sourceName = "music.position";
        public BgmTagHandler bgm;
        public override string SourceName => sourceName;

        public override void ResetPosition()
        {
            if (bgm != null) bgm.ResetPlaybackPosition();
        }

        public override double? ReadPosition()
        {
            var source = bgm == null ? null : bgm.source;
            if (source == null || source.clip == null || source.clip.loadState != AudioDataLoadState.Loaded)
                return null;
            return source.isPlaying ? source.time : bgm.PausedPosition;
        }
    }
}
