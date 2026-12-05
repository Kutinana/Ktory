using System;
using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Unity.MinimalUI
{
    internal static class SampleTagArguments
    {
        internal static bool TryRead(TagData tag, KtoryTagContext context,
            out Dictionary<string, object> values, int positionalCount, params string[] parameters)
        {
            values = new Dictionary<string, object>(StringComparer.OrdinalIgnoreCase);
            if (tag.PositionalArgs.Count > positionalCount)
            {
                context.Warn(tag, "Too many positional arguments.");
                return false;
            }

            for (int i = 0; i < tag.PositionalArgs.Count; i++)
                values.Add(parameters[i], tag.PositionalArgs[i]);

            foreach (var argument in tag.NamedArgs)
            {
                if (!Array.Exists(parameters, name => string.Equals(name, argument.Key, StringComparison.OrdinalIgnoreCase)))
                {
                    context.Warn(tag, $"Unknown argument '{argument.Key}'.");
                    return false;
                }
                if (!values.TryAdd(argument.Key, argument.Value))
                {
                    context.Warn(tag, $"Repeated argument '{argument.Key}'.");
                    return false;
                }
            }
            return true;
        }

        internal static double Number(Dictionary<string, object> values, string name, double fallback)
        {
            if (!values.TryGetValue(name, out var value)) return fallback;
            return value switch
            {
                long integer => integer,
                int integer => integer,
                double number => number,
                float number => number,
                _ => double.NaN
            };
        }

        internal static bool IsFinite(double number) => !double.IsNaN(number) && !double.IsInfinity(number);
    }
}
