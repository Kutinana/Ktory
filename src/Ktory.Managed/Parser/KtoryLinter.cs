using System.Collections.Generic;
using System.Linq;
using Ktory.Core.Ast;
using Ktory.Core.Runtime;

namespace Ktory.Core.Parser
{
    /// <summary>Checks a script with the same linter used by the native runtime and editor bridges.</summary>
    public static class KtoryLinter
    {
        public static List<KtoryDiagnostic> Analyze(string? source) => Analyze(source, null);

        public static List<KtoryDiagnostic> Analyze(string? source, KtoryTagDeclarations? declarations)
        {
            if (string.IsNullOrWhiteSpace(source)) return new List<KtoryDiagnostic>();

            var report = NativeApi.LintProject(source, "null");
            var diagnostics = new List<KtoryDiagnostic>(report.List("scriptDiagnostics", ReadDiagnostic));
            if (declarations != null && diagnostics.All(d => d.Severity != KtoryDiagnosticSeverity.Error))
                diagnostics.AddRange(AnalyzeTags(KtoryParser.Parse(source), declarations));
            return diagnostics;
        }

        /// <summary>Checks project tags on a script that has already been parsed and validated.</summary>
        public static List<KtoryDiagnostic> AnalyzeTags(KtoryFile file, KtoryTagDeclarations? declarations)
        {
            var diagnostics = new List<KtoryDiagnostic>();
            if (declarations != null && !file.TagCheckDisabled)
                TagDeclarationLinter.Check(file, declarations, diagnostics);
            return diagnostics;
        }

        private static KtoryDiagnostic ReadDiagnostic(SnapshotJson value)
        {
            var diagnostic = new KtoryDiagnostic((KtoryDiagnosticSeverity)value.Num("severity"),
                value.Str("code"), value.Str("message"), value.Num("line"), value.Num("column"),
                value.Num("endLine"), value.Num("endColumn"));
            if (value.FindField("fix") is SnapshotJson fix)
                diagnostic.Fix = new KtorySourceEdit(fix.Num("line"), fix.Num("column"),
                    fix.Num("endLine"), fix.Num("endColumn"), fix.Str("replacement"));
            return diagnostic;
        }
    }
}
