using System;
using System.Collections.Generic;
using UnityEngine;

namespace Ktory.Unity.MinimalUI
{
    [CreateAssetMenu(menuName = "Ktory/Portrait Set")]
    public sealed class KtoryPortraitSet : ScriptableObject
    {
        [Serializable] public class Entry { public string id; public Sprite sprite; }
        public List<Entry> entries = new List<Entry>();
        public Sprite Find(string id)
        {
            foreach (var entry in entries)
                if (string.Equals(entry.id, id, StringComparison.OrdinalIgnoreCase)) return entry.sprite;
            return null;
        }
        private void OnValidate()
        {
            var ids = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var entry in entries)
                if (string.IsNullOrWhiteSpace(entry.id) || !ids.Add(entry.id) || entry.sprite == null)
                    Debug.LogWarning($"Invalid or duplicate portrait '{entry.id}'.", this);
        }
    }
}
