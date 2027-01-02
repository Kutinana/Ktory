using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using Ktory.Core.Ast;

namespace Ktory.Core.Parser
{
    public enum KtoryTagParameterType
    {
        Any,
        String,
        Number,
        Boolean,
        Parameterized
    }

    public sealed class KtoryTagParameter
    {
        public string Name { get; }
        public KtoryTagParameterType Type { get; }
        public bool Required { get; }
        public bool Positional { get; }
        public string? Summary { get; }

        public KtoryTagParameter(string name, KtoryTagParameterType type = KtoryTagParameterType.Any,
            bool required = false, bool positional = false, string? summary = null)
        {
            if (string.IsNullOrWhiteSpace(name)) throw new ArgumentException("Provide a parameter name.", nameof(name));
            if (!Enum.IsDefined(typeof(KtoryTagParameterType), type)) throw new ArgumentOutOfRangeException(nameof(type));

            Name = name;
            Type = type;
            Required = required;
            Positional = positional;
            Summary = summary;
        }
    }

    public sealed class KtoryTagDeclaration
    {
        public string Name { get; }
        public IReadOnlyDictionary<string, KtoryTagParameter> Parameters { get; }
        public IReadOnlyList<KtoryTagParameter> PositionalParameters { get; }
        public bool OpenArgs { get; }
        public string? Summary { get; }

        public KtoryTagDeclaration(string name, IEnumerable<KtoryTagParameter>? parameters = null,
            bool openArgs = false, string? summary = null)
        {
            if (string.IsNullOrWhiteSpace(name)) throw new ArgumentException("Provide a tag name.", nameof(name));
            if (BuiltinTags.Contains(name)) throw new ArgumentException(KtoryTagDeclarations.ReservedNameMessage(name), nameof(name));

            Name = name;
            OpenArgs = openArgs;
            Summary = summary;

            var byName = new Dictionary<string, KtoryTagParameter>(StringComparer.OrdinalIgnoreCase);
            var positional = new List<KtoryTagParameter>();
            if (parameters != null)
            {
                foreach (var parameter in parameters)
                {
                    if (parameter == null) throw new ArgumentException("Provide a parameter declaration.", nameof(parameters));
                    if (parameter.Positional && byName.Count != positional.Count)
                        throw new ArgumentException(KtoryTagDeclarations.PositionalOrderMessage(parameter.Name), nameof(parameters));
                    if (!byName.TryAdd(parameter.Name, parameter))
                        throw new ArgumentException(KtoryTagDeclarations.DuplicateParameterMessage(parameter.Name), nameof(parameters));
                    if (parameter.Positional) positional.Add(parameter);
                }
            }

            Parameters = new ReadOnlyDictionary<string, KtoryTagParameter>(byName);
            PositionalParameters = positional.AsReadOnly();
        }
    }

    /// <summary>Project-defined tags for script analysis.</summary>
    public sealed class KtoryTagDeclarations
    {
        public const string FileName = "ktory.tags.json";
        public IReadOnlyDictionary<string, KtoryTagDeclaration> Tags { get; }

        public KtoryTagDeclarations(IEnumerable<KtoryTagDeclaration> tags)
        {
            if (tags == null) throw new ArgumentNullException(nameof(tags));
            var byName = new Dictionary<string, KtoryTagDeclaration>(StringComparer.OrdinalIgnoreCase);
            foreach (var tag in tags)
            {
                if (tag == null) throw new ArgumentException("Provide a tag declaration.", nameof(tags));
                if (!byName.TryAdd(tag.Name, tag)) throw new ArgumentException(DuplicateTagMessage(tag.Name), nameof(tags));
            }

            Tags = new ReadOnlyDictionary<string, KtoryTagDeclaration>(byName);
        }

        public static KtoryTagDeclarationParseResult Parse(string json) => TagDeclarationParser.Parse(json);

        /// <summary>Merges the valid declaration files and reports diagnostics against their source paths.</summary>
        public static KtoryTagDeclarationMergeResult Merge(IReadOnlyDictionary<string, string> files)
        {
            var diagnostics = new List<KtoryTagDeclarationFileDiagnostic>();
            var paths = files.Keys.OrderBy(path => path, StringComparer.Ordinal).ToArray();
            if (paths.Length > 1)
            {
                var listedPaths = string.Join(", ", paths.Select(path => $"'{path}'"));
                diagnostics.Add(new KtoryTagDeclarationFileDiagnostic(paths[0], new KtoryDiagnostic(
                    KtoryDiagnosticSeverity.Warning, "KTR_D003",
                    $"Multiple project tag declaration files were found: {listedPaths}. Consider merging them into one {FileName}.", 1, 1)));
            }

            var tags = new Dictionary<string, (KtoryTagDeclaration Definition, string Path)>(StringComparer.OrdinalIgnoreCase);
            var conflicts = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            bool hasValidFile = false;
            foreach (var path in paths)
            {
                var parsed = Parse(files[path]);
                foreach (var error in parsed.Errors)
                    diagnostics.Add(new KtoryTagDeclarationFileDiagnostic(path, error));
                if (parsed.Declarations == null) continue;

                hasValidFile = true;
                foreach (var tag in parsed.Declarations.Tags.Values)
                {
                    if (tags.TryAdd(tag.Name, (tag, path))) continue;
                    var first = tags[tag.Name];
                    if (DefinitionsMatch(first.Definition, tag) || !conflicts.Add(tag.Name)) continue;

                    diagnostics.Add(new KtoryTagDeclarationFileDiagnostic(path, new KtoryDiagnostic(
                        KtoryDiagnosticSeverity.Warning, "KTR_D004",
                        $"Conflicting definitions for tag '.{tag.Name}' in '{first.Path}' and '{path}'. Argument checks for this tag are skipped.", 1, 1)));
                }
            }

            var merged = hasValidFile
                ? new KtoryTagDeclarations(tags.Values.Select(entry => conflicts.Contains(entry.Definition.Name)
                    ? new KtoryTagDeclaration(entry.Definition.Name, openArgs: true)
                    : entry.Definition))
                : null;
            return new KtoryTagDeclarationMergeResult(merged, diagnostics.AsReadOnly());
        }

        private static bool DefinitionsMatch(KtoryTagDeclaration first, KtoryTagDeclaration second)
        {
            return first.OpenArgs == second.OpenArgs
                && first.Summary == second.Summary
                && first.PositionalParameters.Select(parameter => parameter.Name).SequenceEqual(
                    second.PositionalParameters.Select(parameter => parameter.Name), StringComparer.OrdinalIgnoreCase)
                && first.Parameters.Count == second.Parameters.Count
                && first.Parameters.Values.All(parameter =>
                    second.Parameters.TryGetValue(parameter.Name, out var other)
                    && parameter.Type == other.Type
                    && parameter.Required == other.Required
                    && parameter.Positional == other.Positional
                    && parameter.Summary == other.Summary);
        }

        internal static string ReservedNameMessage(string name) =>
            $"'{name}' is a reserved Ktory tag. Choose a different name.";
        internal static string DuplicateTagMessage(string name) =>
            $"Tag '{name}' is declared more than once. Keep one declaration or rename the tag.";
        internal static string DuplicateParameterMessage(string name) =>
            $"Parameter '{name}' is declared more than once. Keep one declaration or rename the parameter.";
        internal static string PositionalOrderMessage(string name) =>
            $"Move positional parameter '{name}' before all named-only parameters.";
    }

    public sealed class KtoryTagDeclarationParseResult
    {
        public KtoryTagDeclarations? Declarations { get; }
        public IReadOnlyList<KtoryDiagnostic> Errors { get; }

        internal KtoryTagDeclarationParseResult(KtoryTagDeclarations? declarations, List<KtoryDiagnostic> errors)
        {
            Declarations = declarations;
            Errors = errors.AsReadOnly();
        }
    }

    public sealed class KtoryTagDeclarationFileDiagnostic
    {
        public string Path { get; }
        public KtoryDiagnostic Diagnostic { get; }

        internal KtoryTagDeclarationFileDiagnostic(string path, KtoryDiagnostic diagnostic)
        {
            Path = path;
            Diagnostic = diagnostic;
        }
    }

    public sealed class KtoryTagDeclarationMergeResult
    {
        public KtoryTagDeclarations? Declarations { get; }
        public IReadOnlyList<KtoryTagDeclarationFileDiagnostic> Diagnostics { get; }

        internal KtoryTagDeclarationMergeResult(KtoryTagDeclarations? declarations,
            IReadOnlyList<KtoryTagDeclarationFileDiagnostic> diagnostics)
        {
            Declarations = declarations;
            Diagnostics = diagnostics;
        }
    }
}
