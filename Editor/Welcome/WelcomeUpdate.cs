using System;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using UnityEngine;

namespace Ktory.Unity.Editor
{
    // The rolling package can change without a version bump. Resolve the branch
    // once, then read and link the manifest at that exact package commit.
    internal sealed class WelcomeUpdate
    {
        internal const string Repository = "https://github.com/Kutinana/Ktory";
        private const string Api = "https://api.github.com/repos/Kutinana/Ktory/";
        internal readonly string Hash;
        internal readonly string Version;
        internal string GitUrl => Repository + ".git#" + Hash;

        [Serializable] private sealed class GitRef { public Commit? @object = null; }
        [Serializable] private sealed class Commit { public string sha = ""; }
        [Serializable] private sealed class Manifest { public string name = "", version = ""; }

        internal enum Match { SameCommit, DifferentCommit, SameVersion, DifferentVersion }

        internal Match Compare(string? installedHash, string version)
        {
            if (!string.IsNullOrEmpty(installedHash))
                return string.Equals(installedHash, Hash, StringComparison.OrdinalIgnoreCase)
                    ? Match.SameCommit : Match.DifferentCommit;
            return version == Version ? Match.SameVersion : Match.DifferentVersion;
        }

        internal static async Task<WelcomeUpdate> Check(Func<string, Task<string>> fetch)
        {
            var gitRef = JsonUtility.FromJson<GitRef>(await fetch(Api + "git/ref/heads/upm"));
            var hash = gitRef?.@object?.sha ?? "";
            if (!Regex.IsMatch(hash, @"\A[0-9a-f]{40}\z"))
                throw new FormatException("Invalid upm reference.");
            var manifest = await fetch("https://raw.githubusercontent.com/Kutinana/Ktory/" + hash + "/package.json");
            return new WelcomeUpdate(hash, manifest);
        }

        private WelcomeUpdate(string hash, string json)
        {
            var manifest = JsonUtility.FromJson<Manifest>(json);
            var version = manifest?.version ?? "";
            if (manifest?.name != "com.ktory.unity" || !Regex.IsMatch(version, @"\A[0-9a-zA-Z.+-]{1,64}\z"))
                throw new FormatException("Invalid Ktory package manifest.");
            Hash = hash;
            Version = version;
        }
    }
}
