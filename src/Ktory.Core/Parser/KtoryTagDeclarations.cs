using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using Ktory.Core.Ast;

namespace Ktory.Core.Parser
{
    public enum KtoryTagParameterType
    {
        Any,
        String,
        Number,
        Boolean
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
}
