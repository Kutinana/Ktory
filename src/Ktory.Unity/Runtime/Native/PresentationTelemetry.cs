namespace Ktory.Core.Runtime
{
    public partial class PresentationController
    {
        internal static PresentationController FromNative(KtorySequencer seq, string lane, SnapshotJson j)
        {
            var p = new PresentationController(seq, lane)
            {
                _presentationToken = NativeProjection.Token(j.Field("token")),
                Phase = (PresentationPhase)j.Num("phase"),
                ElapsedInPhase = j.Field("elapsed").Double(),
                CanFastForward = j.Flag("fast"),
                FastForwardLockDuration = j.Field("lock").Double(),
                HoldDuration = j.Field("hold").Double(),
                AutoAdvanceOnHoldEnd = j.Flag("auto"),
                _minimumHoldDuration = j.Field("minimum").Double(),
                _autoAdvanceDuration = j.Field("autoDuration").Double(),
                _usesEstimatedWait = j.Flag("estimatedWait"),
                _usesEstimatedAuto = j.Flag("estimatedAuto"),
                AutoAdvanceSource = j.Str("autoSource")
            };
            p._elapsedForAutoAdvance = p._autoAdvanceDuration - j.Field("autoRemaining").Double();
            return p;
        }
    }
}
