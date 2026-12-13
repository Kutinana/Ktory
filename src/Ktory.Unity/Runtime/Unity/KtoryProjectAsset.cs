using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using Ktory.Core.Runtime;
using UnityEngine;

[assembly: InternalsVisibleTo("Ktory.Unity.Editor")]

namespace Ktory.Unity
{
    /// <summary>Imported project sources, with paths relative to their Ktory project directory.</summary>
    public sealed class KtoryProjectAsset : ScriptableObject
    {
        [Serializable]
        private struct Source
        {
            public string Path;
            public string Text;
        }

        [SerializeField] private Source[] files = Array.Empty<Source>();
        [SerializeField] private Source[] titles = Array.Empty<Source>();
        [SerializeField] private string entryPath = "";

        internal void SetSources(IEnumerable<KeyValuePair<string, string>> sources, string entry)
        {
            entryPath = entry;
            var entries = new List<Source>();
            foreach (var source in sources)
                entries.Add(new Source { Path = source.Key, Text = source.Value });
            files = entries.ToArray();
        }

        internal void SetTitles(IEnumerable<KeyValuePair<string, string>> values)
        {
            var entries = new List<Source>();
            foreach (var entry in values)
                entries.Add(new Source { Path = entry.Key, Text = entry.Value });
            titles = entries.ToArray();
        }

        public string? GetTitle(string locale)
        {
            foreach (var entry in titles)
                if (StringComparer.OrdinalIgnoreCase.Equals(entry.Path, locale)) return entry.Text;
            var language = locale.Split('-')[0];
            foreach (var entry in titles)
                if (StringComparer.OrdinalIgnoreCase.Equals(entry.Path, language)) return entry.Text;
            return null;
        }

        internal string Request(string? entryBlock, string? entryOverride = null, bool navigation = true)
        {
            var sources = new Dictionary<string, object?>(files.Length, StringComparer.Ordinal);
            foreach (var file in files) sources.Add(file.Path, file.Text);
            var request = SnapshotJson.Object(("files", sources),
                ("entryPath", entryOverride ?? (entryPath.Length == 0 ? null : entryPath)), ("entryBlock", entryBlock));
            if (!navigation) request.Add("navigation", false);
            return SnapshotJson.Write(request);
        }
    }
}
