using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.UI;

namespace Ktory.Unity.MinimalUI
{
    [RequireComponent(typeof(Image))]
    public sealed class AdvanceClickArea : MonoBehaviour, IPointerClickHandler
    {
        public KtoryPlayer player;

        public void OnPointerClick(PointerEventData eventData)
        {
            if (eventData.button == PointerEventData.InputButton.Left && player != null) player.Advance();
        }
    }
}
