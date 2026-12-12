namespace Ktory.Unity.Stage
{
    public sealed class StageClock : KtoryClockSource
    {
        internal StageAudio Audio;
        public override string SourceName => "music.position";
        public override double? ReadPosition() => Audio.Position;
        public override void ResetPosition()
        {
            if (Audio.Music != null) Audio.Music.time = 0;
        }
    }
}
