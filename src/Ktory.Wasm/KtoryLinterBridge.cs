using System.Runtime.InteropServices.JavaScript;
using System.Text.Json;
using System.Text.Json.Serialization;
using Ktory.Core.Parser;

using System.Runtime.Versioning;

namespace Ktory.Wasm;

[SupportedOSPlatform("browser")]
public partial class KtoryLinterBridge
{
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    [JSExport]
    public static string Lint(string script)
    {
        var diagnostics = KtoryLinter.Analyze(script);
        return JsonSerializer.Serialize(diagnostics, JsonOptions);
    }

    [JSExport]
    public static string LintWithDeclarations(string script, string declarationJson)
    {
        var parsed = KtoryTagDeclarations.Parse(declarationJson);
        var result = new DeclarationLintResult(KtoryLinter.Analyze(script, parsed.Declarations), parsed.Errors);
        return JsonSerializer.Serialize(result, LinterJsonContext.Default.DeclarationLintResult);
    }
}

internal sealed record DeclarationLintResult(List<KtoryDiagnostic> ScriptDiagnostics, IReadOnlyList<KtoryDiagnostic> DeclarationErrors);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase)]
[JsonSerializable(typeof(DeclarationLintResult))]
internal partial class LinterJsonContext : JsonSerializerContext { }
