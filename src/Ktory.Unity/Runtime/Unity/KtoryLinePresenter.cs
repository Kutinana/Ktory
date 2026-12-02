using UnityEngine;

namespace Ktory.Unity
{
    /// <summary>One display surface. Render Segments literally where marked, without mutating Core snapshots.</summary>
    public abstract class KtoryLinePresenter : MonoBehaviour
    {
        public abstract void Show(KtoryLine line);
        /// <summary>Returns true once when the current printing job naturally completes.</summary>
        public abstract bool Tick(float dt);
        /// <summary>Optional presentation-only animation, including after Hide or Retire.</summary>
        public virtual void TickVisuals(float dt) { }
        public abstract void RevealImmediately();
        /// <summary>Replace localized text with its full content, without replaying entry effects.</summary>
        public abstract void Refresh(KtoryLine line);
        public abstract void Hide();
        /// <summary>Called when playback releases this line. Override to keep an outgoing visual.</summary>
        public virtual void Retire() => Clear();
        public abstract void Clear();
    }
}
