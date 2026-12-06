using UnityEngine;
using UnityEngine.UI;

namespace Ktory.Unity.MinimalUI
{
    [RequireComponent(typeof(CanvasRenderer))]
    public sealed class AdvanceIndicator : MaskableGraphic
    {
        public KtoryPlayer player;

        protected override void OnEnable()
        {
            base.OnEnable();
            canvasRenderer.SetAlpha(0);
        }

        private void LateUpdate()
        {
            bool visible = player != null && player.AwaitingAdvance;
            canvasRenderer.SetAlpha(visible ? 1 : 0);
            if (visible) SetVerticesDirty();
        }

        protected override void OnPopulateMesh(VertexHelper mesh)
        {
            var rect = GetPixelAdjustedRect();
            float offset = 1.5f * Mathf.Sin(Time.unscaledTime * (2 * Mathf.PI / 1.2f));
            mesh.Clear();
            mesh.AddVert(new Vector3(rect.xMin, rect.yMax + offset), color, Vector2.zero);
            mesh.AddVert(new Vector3(rect.xMax, rect.yMax + offset), color, Vector2.zero);
            mesh.AddVert(new Vector3(rect.center.x, rect.yMin + offset), color, Vector2.zero);
            mesh.AddTriangle(0, 1, 2);
        }
    }
}
