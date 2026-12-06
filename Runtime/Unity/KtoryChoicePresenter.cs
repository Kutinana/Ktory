using System;
using Ktory.Core.Runtime;
using UnityEngine;

namespace Ktory.Unity
{
    /// <summary>Render options (including each option's primary/secondary Text) and retain only this menu's callback.</summary>
    public abstract class KtoryChoicePresenter : MonoBehaviour
    {
        public abstract void Show(ChoicePayload choice, Action<string> submit);
        public abstract void Clear();
    }
}
