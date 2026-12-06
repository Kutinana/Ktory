using System;
using System.Collections.Generic;
using UnityEngine;

namespace Ktory.Unity.MinimalUI
{
    [CreateAssetMenu(menuName = "Ktory/Audio Set")]
    public sealed class KtoryAudioSet : ScriptableObject
    {
        [Serializable] public class Entry { public string id; public AudioClip clip; }
        public List<Entry> entries = new List<Entry>();
        public AudioClip Find(string id)
        {
            foreach (var entry in entries)
                if (string.Equals(entry.id, id, StringComparison.OrdinalIgnoreCase)) return entry.clip;
            return null;
        }
    }
}
