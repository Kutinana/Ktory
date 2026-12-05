using System.Collections.Generic;
using Ktory.Core.Ast;
using Ktory.Core.Runtime;
using UnityEngine;

namespace Ktory.Unity
{
    /// <summary>Origin of an ordered tag delivery. OnBeat provides the associated line when it is delivered.</summary>
    public sealed class KtoryTagContext
    {
        public string TrackId { get; }
        public bool IsMain { get; }
        public int LineNumber { get; }
        public TextPayload? CurrentPayload { get; }
        public KtoryPlayer Player { get; }
        internal KtoryTagContext(LaneTagDispatch dispatch, KtoryPlayer player)
        {
            TrackId = dispatch.LaneId; IsMain = dispatch.IsMain; LineNumber = dispatch.LineNumber;
            Player = player;
            CurrentPayload = dispatch.CurrentPayload;
        }

        /// <summary>Reports a tag warning for this line through the player's diagnostic log.</summary>
        public void Warn(TagData tag, string message)
        {
            string warning = $".{tag.Name} at line {LineNumber}: {message}";
            Player.Warn(warning, warning);
        }
    }

    /// <summary>Handles claimed tags once at dispatch. Do not reenter player commands from these hooks.</summary>
    public abstract class KtoryTagHandler : MonoBehaviour
    {
        public abstract IEnumerable<string> TagNames { get; }
        public abstract void Handle(TagData tag, KtoryTagContext ctx);
        /// <summary>New delivered beat, including empty text and directives; never called on refresh.</summary>
        public virtual void OnBeat(KtoryLine line) { }
        /// <summary>Session stop/replacement cleanup.</summary>
        public virtual void Clear() { }
        /// <summary>Host effect update, using the same delta as playback.</summary>
        public virtual void Tick(float dt) { }
    }
}
