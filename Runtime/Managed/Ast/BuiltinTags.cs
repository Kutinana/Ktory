using System;
using System.Collections.Generic;

namespace Ktory.Core.Ast
{
    /// <summary>Tags reserved for Core execution and presentation policy.</summary>
    public static class BuiltinTags
    {
        internal const string Wait = "wait";
        internal const string Next = "next";
        internal const string Duration = "duration";
        internal const string Skippable = "skippable";
        internal const string Loop = "loop";
        internal const string At = "at";
        internal const string Clock = "clock";
        internal const string DefaultClock = "defaultClock";
        internal const string ResetClock = "resetClock";
        internal const string Track = "track";
        internal const string StopTrack = "stopTrack";
        internal const string AwaitTrack = "awaitTrack";
        internal const string Await = "await";

        /// <summary>Names in their canonical spelling. Use Contains for case-insensitive lookup.</summary>
        public static IReadOnlyList<string> Names { get; } = Array.AsReadOnly(new[]
        {
            Wait, Next, Duration, Skippable, Loop, At, Clock, DefaultClock, ResetClock,
            Track, StopTrack, AwaitTrack, Await
        });

        private static readonly HashSet<string> Lookup = new HashSet<string>(Names, StringComparer.OrdinalIgnoreCase);

        public static bool Contains(string name) => Lookup.Contains(name);
    }
}
