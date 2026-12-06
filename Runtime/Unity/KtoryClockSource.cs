using UnityEngine;

namespace Ktory.Unity
{
    /// <summary>Opaque numeric clock source; null means temporarily unavailable.</summary>
    public abstract class KtoryClockSource : MonoBehaviour
    {
        public abstract string SourceName { get; }
        public abstract double? ReadPosition();
        /// <summary>Handle a script request to reset this external source, if supported.</summary>
        public virtual void ResetPosition() { }
    }
}
