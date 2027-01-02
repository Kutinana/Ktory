using System;
using System.Collections.Generic;
using System.Linq;
using Ktory.Core.Ast;

namespace Ktory.Core.Parser
{
    internal static class TagDeclarationLinter
    {
        internal static void Check(KtoryFile file, KtoryTagDeclarations declarations, List<KtoryDiagnostic> diagnostics)
        {
            // Speaker defaults and the copies bound to dialogue have the same source range.
            var seen = new HashSet<(int Line, int Column)>();

            void CheckTags(List<TagData> tags)
            {
                foreach (var tag in tags)
                {
                    if (BuiltinTags.Contains(tag.Name) || !seen.Add((tag.SourceRange.Line, tag.SourceRange.Column))) continue;

                    if (!declarations.Tags.TryGetValue(tag.Name, out var declaration))
                    {
                        var suggestion = SuggestName(tag.Name, declarations.Tags.Keys);
                        var message = $"Tag '.{tag.Name}' is not declared.";
                        if (suggestion != null) message += $" Did you mean '.{suggestion}'?";
                        Warn(diagnostics, tag, "KTR_W007", message);
                    }
                    else if (!declaration.OpenArgs)
                    {
                        CheckArguments(tag, declaration, diagnostics);
                    }
                }
            }

            void CheckSteps(IEnumerable<StepNode> steps)
            {
                foreach (var step in steps)
                {
                    CheckTags(step.Tags);
                    if (step is ContainerStep container)
                    {
                        CheckSteps(container.Conditions);
                        foreach (var item in container.Items)
                        {
                            CheckTags(item.Tags);
                            CheckSteps(item.InlineSteps);
                        }
                    }
                    else if (step is ConditionalStep conditional)
                    {
                        foreach (var branch in conditional.Branches)
                        {
                            CheckTags(branch.Tags);
                            CheckSteps(branch.Steps);
                        }
                    }
                }
            }

            foreach (var speaker in file.Speakers) CheckTags(speaker.DefaultTags);
            foreach (var block in file.Blocks.Values) CheckSteps(block.Steps);
        }

        private static void CheckArguments(TagData tag, KtoryTagDeclaration declaration, List<KtoryDiagnostic> diagnostics)
        {
            var supplied = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var duplicates = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            void ReportDuplicate(string name)
            {
                if (duplicates.Add(name)) Warn(diagnostics, tag, "KTR_W012", $".{tag.Name} repeats argument '{name}'.");
            }

            void CheckValue(KtoryTagParameter parameter, object value)
            {
                if (!supplied.Add(parameter.Name)) ReportDuplicate(parameter.Name);
                bool matches = parameter.Type switch
                {
                    KtoryTagParameterType.String => value is string,
                    KtoryTagParameterType.Number => value is long or double,
                    KtoryTagParameterType.Boolean => value is bool,
                    KtoryTagParameterType.Parameterized => value is ParameterizedValue,
                    _ => true
                };
                if (!matches)
                {
                    var type = parameter.Type.ToString().ToLowerInvariant();
                    Warn(diagnostics, tag, "KTR_W011", $".{tag.Name} requires '{parameter.Name}' to be of type '{type}'.");
                }
            }

            int positionalLimit = declaration.PositionalParameters.Count;
            if (tag.PositionalArgs.Count > positionalLimit)
            {
                var message = positionalLimit switch
                {
                    0 => "does not accept positional arguments",
                    1 => "accepts at most one positional argument",
                    _ => $"accepts at most {positionalLimit} positional arguments"
                };
                Warn(diagnostics, tag, "KTR_W009", $".{tag.Name} {message}.");
            }

            for (int i = 0; i < Math.Min(tag.PositionalArgs.Count, positionalLimit); i++)
                CheckValue(declaration.PositionalParameters[i], tag.PositionalArgs[i]);

            foreach (var name in tag.DuplicateNamedArgs) ReportDuplicate(name);

            foreach (var argument in tag.NamedArgs)
            {
                if (declaration.Parameters.TryGetValue(argument.Key, out var parameter))
                    CheckValue(parameter, argument.Value);
                else
                    Warn(diagnostics, tag, "KTR_W008", $".{tag.Name} does not accept argument '{argument.Key}'.");
            }

            foreach (var parameter in declaration.Parameters.Values)
                if (parameter.Required && !supplied.Contains(parameter.Name))
                    Warn(diagnostics, tag, "KTR_W010", $".{tag.Name} requires '{parameter.Name}'.");
        }

        private static void Warn(List<KtoryDiagnostic> diagnostics, TagData tag, string code, string message)
        {
            var range = tag.SourceRange;
            diagnostics.Add(new KtoryDiagnostic(KtoryDiagnosticSeverity.Warning, code, message,
                range.Line, range.Column, range.EndLine, range.EndColumn));
        }

        private static string? SuggestName(string name, IEnumerable<string> candidates)
        {
            int bestDistance = name.Length <= 4 ? 1 : 2;
            string? best = null;
            foreach (var candidate in candidates)
            {
                if (Math.Abs(name.Length - candidate.Length) > bestDistance) continue;
                int distance = EditDistance(name, candidate, bestDistance);
                if (distance < bestDistance || (distance == bestDistance &&
                    (best == null || StringComparer.OrdinalIgnoreCase.Compare(candidate, best) < 0)))
                {
                    best = candidate;
                    bestDistance = distance;
                }
            }
            return best;
        }

        private static int EditDistance(string left, string right, int limit)
        {
            var row = Enumerable.Range(0, right.Length + 1).ToArray();
            for (int i = 0; i < left.Length; i++)
            {
                int diagonal = row[0];
                int minimum = row[0] = i + 1;
                for (int j = 0; j < right.Length; j++)
                {
                    int substitution = diagonal + (char.ToUpperInvariant(left[i]) == char.ToUpperInvariant(right[j]) ? 0 : 1);
                    diagonal = row[j + 1];
                    row[j + 1] = Math.Min(substitution, 1 + Math.Min(row[j], diagonal));
                    minimum = Math.Min(minimum, row[j + 1]);
                }
                if (minimum > limit) return limit + 1;
            }
            return row[right.Length];
        }
    }
}
