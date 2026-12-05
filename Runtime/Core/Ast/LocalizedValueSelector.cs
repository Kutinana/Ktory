using System.Collections.Generic;

namespace Ktory.Core.Ast
{
    internal static class LocalizedValueSelector
    {
        internal static string Select(
            Dictionary<string, string> variants,
            string? requestedLocale,
            string? defaultLocale,
            out string? actualLocale,
            out bool usedAvailableFallback)
            => Select(variants, requestedLocale, defaultLocale, out actualLocale, out usedAvailableFallback, out _);

        internal static string Select(
            Dictionary<string, string> variants,
            string? requestedLocale,
            string? defaultLocale,
            out string? actualLocale,
            out bool usedAvailableFallback,
            out bool usedUnlocalizedLiteral)
            => Select(variants, requestedLocale, defaultLocale, out actualLocale, out usedAvailableFallback, out usedUnlocalizedLiteral, out _);

        internal static string Select(
            Dictionary<string, string> variants,
            string? requestedLocale,
            string? defaultLocale,
            out string? actualLocale,
            out bool usedAvailableFallback,
            out bool usedUnlocalizedLiteral,
            out string? selectedKey,
            string? inheritedLocale = null)
        {
            usedAvailableFallback = false;
            usedUnlocalizedLiteral = false;
            selectedKey = null;

            // 1. Requested locale exact match
            if (!string.IsNullOrEmpty(requestedLocale) &&
                variants.TryGetValue(requestedLocale, out var requested) &&
                !string.IsNullOrEmpty(requested))
            {
                actualLocale = requestedLocale;
                selectedKey = requestedLocale;
                return requested;
            }

            // 2. Default locale exact match
            if (!string.IsNullOrEmpty(defaultLocale) &&
                variants.TryGetValue(defaultLocale, out var fallback) &&
                !string.IsNullOrEmpty(fallback))
            {
                actualLocale = defaultLocale;
                selectedKey = defaultLocale;
                return fallback;
            }

            // File-level speaker names can also fall back to the file's locale.
            if (!string.IsNullOrEmpty(inheritedLocale) &&
                variants.TryGetValue(inheritedLocale, out var inherited) &&
                !string.IsNullOrEmpty(inherited))
            {
                actualLocale = inheritedLocale;
                selectedKey = inheritedLocale;
                return inherited;
            }

            // 3. Unadorned / literal variant (stored under empty string key "")
            if (variants.TryGetValue("", out var unadorned) && !string.IsNullOrEmpty(unadorned))
            {
                selectedKey = string.Empty;
                if (!string.IsNullOrEmpty(defaultLocale))
                {
                    actualLocale = defaultLocale;
                    return unadorned;
                }
                else
                {
                    actualLocale = null;
                    usedUnlocalizedLiteral = !string.IsNullOrEmpty(requestedLocale);
                    return unadorned;
                }
            }

            // 4. Double-missing fallback: first available non-empty variant (excluding unadorned "")
            foreach (var variant in variants)
            {
                if (!string.IsNullOrEmpty(variant.Key) && !string.IsNullOrEmpty(variant.Value))
                {
                    actualLocale = variant.Key;
                    selectedKey = variant.Key;
                    usedAvailableFallback = true;
                    return variant.Value;
                }
            }

            // 5. Preserve the existing empty-content result; no translated value was selected.
            actualLocale = defaultLocale;
            return string.Empty;
        }
    }
}
