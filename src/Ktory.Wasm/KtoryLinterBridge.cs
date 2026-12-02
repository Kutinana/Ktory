using System.Runtime.InteropServices.JavaScript;
using System.Text.Json;
using System.Text.Json.Serialization;
using Ktory.Core.Parser;

using System.Runtime.Versioning;

namespace Ktory.Wasm;

[SupportedOSPlatform("browser")]
public partial class KtoryLinterBridge
{
    [JSExport]
    public static string Lint(string script)
    {
        var diagnostics = KtoryLinter.Analyze(script);
        return JsonSerializer.Serialize(diagnostics, LinterJsonContext.Default.ListKtoryDiagnostic);
    }

    [JSExport]
    public static string LintWithDeclarations(string script, string declarationJson)
    {
        var parsed = KtoryTagDeclarations.Parse(declarationJson);
        var result = new DeclarationLintResult(KtoryLinter.Analyze(script, parsed.Declarations), parsed.Errors);
        return JsonSerializer.Serialize(result, LinterJsonContext.Default.DeclarationLintResult);
    }

    [JSExport]
    public static string LintWithProjectDeclarations(string script, string declarationFilesJson)
    {
        var files = JsonSerializer.Deserialize(declarationFilesJson, LinterJsonContext.Default.DictionaryStringString);
        var merged = KtoryTagDeclarations.Merge(files ?? new Dictionary<string, string>());
        var result = new ProjectDeclarationLintResult(KtoryLinter.Analyze(script, merged.Declarations), merged.Diagnostics);
        return JsonSerializer.Serialize(result, LinterJsonContext.Default.ProjectDeclarationLintResult);
    }
}

internal sealed record DeclarationLintResult(List<KtoryDiagnostic> ScriptDiagnostics, IReadOnlyList<KtoryDiagnostic> DeclarationErrors);
internal sealed record ProjectDeclarationLintResult(List<KtoryDiagnostic> ScriptDiagnostics,
    IReadOnlyList<KtoryTagDeclarationFileDiagnostic> DeclarationDiagnostics);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase)]
[JsonSerializable(typeof(DeclarationLintResult))]
[JsonSerializable(typeof(ProjectDeclarationLintResult))]
[JsonSerializable(typeof(Dictionary<string, string>))]
[JsonSerializable(typeof(List<KtoryDiagnostic>))]
internal partial class LinterJsonContext : JsonSerializerContext { }
