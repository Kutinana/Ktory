using Ktory.Core.Ast;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class TagDeclarationTests
{
    private const string Example = """
        {
          "tags": {
            "portrait": {
              "summary": "\u663e示立绘 \uD83C\uDFA8",
              "params": [
                { "name": "id", "type": "string", "required": true, "positional": true, "summary": "立绘资源名" },
                { "name": "slot", "type": "string", "positional": true },
                { "name": "x", "type": "number" },
                { "name": "visible", "type": "boolean" },
                { "name": "payload" }
              ]
            },
            "shake": { "summary": "镜头震动", "openArgs": true }
          }
        }
        """;

    [Fact]
    public void ParseReadsNamesSummariesParameterOrderAndDefaults()
    {
        var declarations = Parse(Example);
        var portrait = declarations.Tags["PORTRAIT"];
        Assert.Equal("portrait", portrait.Name);
        Assert.Equal("显示立绘 🎨", portrait.Summary);
        Assert.False(portrait.OpenArgs);
        Assert.Equal(new[] { "id", "slot" }, portrait.PositionalParameters.Select(parameter => parameter.Name));
        Assert.Equal("立绘资源名", portrait.Parameters["ID"].Summary);
        Assert.True(portrait.Parameters["id"].Required);
        Assert.False(portrait.Parameters["slot"].Required);
        Assert.Equal(KtoryTagParameterType.String, portrait.Parameters["id"].Type);
        Assert.Equal(KtoryTagParameterType.Number, portrait.Parameters["x"].Type);
        Assert.Equal(KtoryTagParameterType.Boolean, portrait.Parameters["visible"].Type);
        Assert.Equal(KtoryTagParameterType.Any, portrait.Parameters["payload"].Type);
        Assert.True(declarations.Tags["shake"].OpenArgs);
    }

    [Theory]
    [InlineData("{\r\n  \"tags\" {}\r\n}", "KTR_D001", 2, 10, "Expected ':'")]
    [InlineData("{\n  \"tags\": { \"portrait\": {}, \"PORTRAIT\": {} }\n}", "KTR_D002", 2, 29, "rename the tag")]
    [InlineData("{\n  \"tags\": { \"portrait\": { \"params\": [{\"name\":\"id\"}, {\"name\":\"ID\"}] } }\n}", "KTR_D002", 2, 61, "rename the parameter")]
    [InlineData("{\n  \"tags\": { \"portrait\": { \"params\": [{\"name\":\"id\", \"type\":\"text\"}] } }\n}", "KTR_D002", 2, 59, "parameter type")]
    [InlineData("{\n  \"tags\": { \"portrait\": { \"params\": [{\"name\":\"id\"}, {\"name\":\"slot\", \"positional\":true}] } }\n}", "KTR_D002", 2, 61, "before all named-only")]
    [InlineData("{\n  \"tags\": { \"WAIT\": {} }\n}", "KTR_D002", 2, 13, "'WAIT' is a reserved Ktory tag. Choose a different name.")]
    [InlineData("{\n  \"tags\": { \"shake\": { \"openArgs\": null } }\n}", "KTR_D002", 2, 36, "Use true or false")]
    public void ParseReportsErrorsAtTheirDeclarationLocation(string json, string code, int line, int column, string message)
    {
        var result = KtoryTagDeclarations.Parse(json);

        Assert.Null(result.Declarations);
        var error = Assert.Single(result.Errors);
        Assert.Equal(KtoryDiagnosticSeverity.Error, error.Severity);
        Assert.Equal(code, error.Code);
        Assert.Equal((line, column), (error.Line, error.Column));
        Assert.Contains(message, error.Message);
    }

    [Theory]
    [InlineData("""{"tags": {},}""")]
    [InlineData("""{"tags": {"tag": {"summary": "\q"}}}""")]
    [InlineData("""{"tags": {"tag": {"openArgs": 1e+}}}""")]
    [InlineData("""{"tags": {"tag": {"params": [}}}""")]
    [InlineData("""{"tags": {}} false""")]
    public void ParseRejectsInvalidJson(string json) =>
        Assert.Equal("KTR_D001", Assert.Single(KtoryTagDeclarations.Parse(json).Errors).Code);

    [Fact]
    public void ParseReportsIndependentSchemaErrors()
    {
        var result = KtoryTagDeclarations.Parse("""
            {"tags": {
              "wait": {},
              "next": {"params": [{}]},
              "portrait": {"openargs": true}
            }}
            """);
        Assert.Null(result.Declarations);
        Assert.Equal(new[] { 2, 3, 3, 4 }, result.Errors.Select(error => error.Line));
    }

    [Fact]
    public void HostCanConstructDeclarationsAndCannotRedeclareAnyBuiltin()
    {
        foreach (var name in BuiltinTags.Names)
        {
            Assert.Throws<ArgumentException>(() => new KtoryTagDeclaration(name.ToUpperInvariant()));
        }

        var declarations = new KtoryTagDeclarations(new[]
        {
            new KtoryTagDeclaration("sfx", new[]
            {
                new KtoryTagParameter("asset", KtoryTagParameterType.String, required: true, positional: true)
            })
        });
        Assert.Empty(KtoryLinter.Analyze("#.SFX(ASSET=ping)", declarations));
        Assert.Equal("KTR_W010", Assert.Single(KtoryLinter.Analyze("#.sfx", declarations)).Code);
    }

    [Fact]
    public void UnknownTagSuggestsClosestNameAndMarksOnlyThatTag()
    {
        const string script = "\t#  .portriat(hero).next .somethingDistant";
        var warnings = KtoryLinter.Analyze(script, Parse(Example));
        Assert.Equal(2, warnings.Count);
        AssertWarning(warnings[0], script, 1, ".portriat(hero)", "KTR_W007");
        Assert.Contains("Did you mean '.portrait'?", warnings[0].Message);
        AssertWarning(warnings[1], script, 1, ".somethingDistant", "KTR_W007");
        Assert.DoesNotContain("Did you mean", warnings[1].Message);
    }

    [Theory]
    [InlineData(".portrait(hero, colour=red)", "KTR_W008", "'colour'")]
    [InlineData(".portrait(hero, left, 1)", "KTR_W009", "at most 2")]
    [InlineData(".portrait(slot=left)", "KTR_W010", "'id'")]
    [InlineData(".portrait(42)", "KTR_W011", "'string'")]
    [InlineData(".portrait(hero, x=\"2\")", "KTR_W011", "'number'")]
    [InlineData(".portrait(hero, visible=1)", "KTR_W011", "'boolean'")]
    [InlineData(".portrait(hero, ID=other)", "KTR_W012", "'id'")]
    [InlineData(".portrait(id=hero, ID=other)", "KTR_W012", "repeats argument")]
    public void InvalidArgumentsAreWarnings(string tag, string code, string message)
    {
        string script = ": text " + tag;
        var warning = Assert.Single(KtoryLinter.Analyze(script, Parse(Example)));
        AssertWarning(warning, script, 1, tag, code);
        Assert.Contains(message, warning.Message);
    }

    [Fact]
    public void ChecksTypesWithoutCoercionAndOpenArgsSkipsEvenDuplicateArguments()
    {
        var declarations = Parse(Example);
        Assert.Empty(KtoryLinter.Analyze("""
            #.PORTRAIT(hero, SLOT=left, x=1.5, visible=true, payload=false)
            #.portrait(slot=left, id=hero, x=2)
            : text .ShAkE(a, 2, extra=true, EXTRA=another)
            """, declarations));
    }

    [Fact]
    public void ChecksDefaultsOnceAndChecksInlineOptionsNestedStepsAndAuxiliaryTracks()
    {
        const string script = """
            @speaker alice: zh=Alice
              .defaultEffect
            alice: first
            alice: second
            #choice.containerEffect
              + ? {ready} [Pick] .optionEffect
                .optionContinuation
                : branch .branchEffect
            #.track(source=Child)
            === Child ===
              : child .auxEffect
            """;
        var warnings = KtoryLinter.Analyze(script, Parse("""{"tags": {}}"""));
        Assert.Equal(6, warnings.Count);
        AssertWarning(warnings[0], script, 2, ".defaultEffect", "KTR_W007");
        AssertWarning(warnings[1], script, 5, ".containerEffect", "KTR_W007");
        AssertWarning(warnings[2], script, 6, ".optionEffect", "KTR_W007");
        AssertWarning(warnings[3], script, 7, ".optionContinuation", "KTR_W007");
        AssertWarning(warnings[4], script, 8, ".branchEffect", "KTR_W007");
        AssertWarning(warnings[5], script, 11, ".auxEffect", "KTR_W007");
    }

    [Fact]
    public void MarksPhysicalRangesAfterRawSpansInDialogueAndTranslations()
    {
        const string script = """
            @defaultLang: zh
            : '''literal .ignored''' .inline // comment
              @en: '''
              literal .ignored
              ''' .translated(1) .another
            """;
        var warnings = KtoryLinter.Analyze(script, Parse("""{"tags": {}}"""));
        Assert.Equal(3, warnings.Count);
        AssertWarning(warnings[0], script, 2, ".inline", "KTR_W007");
        AssertWarning(warnings[1], script, 5, ".translated(1)", "KTR_W007");
        AssertWarning(warnings[2], script, 5, ".another", "KTR_W007");
    }

    [Fact]
    public void WarningsLeaveDispatchIntactAndBuiltinValidationUnchanged()
    {
        var declarations = Parse(Example);
        Assert.Empty(KtoryLinter.Analyze("#.WAIT(1).next", declarations));

        const string invalidBuiltin = "#.wait(seconds=false)";
        var originalError = Assert.Single(KtoryLinter.Analyze(invalidBuiltin));
        var error = Assert.Single(KtoryLinter.Analyze(invalidBuiltin, declarations));
        Assert.Equal(KtoryDiagnosticSeverity.Error, error.Severity);
        Assert.Equal(originalError.Code, error.Code);
        Assert.Equal(originalError.Message, error.Message);

        const string script = ": text .portrait(42, Color=red).extra";
        Assert.Equal(3, KtoryLinter.Analyze(script, declarations).Count);
        var sequencer = new KtorySequencer(KtoryParser.Parse(script));
        var dispatched = new List<TagData>();
        void Record(TurnResult result)
        {
            foreach (var tags in result.TagDispatches) dispatched.AddRange(tags);
        }
        Record(sequencer.Start());
        Assert.Equal(new[] { "portrait", "extra" }, dispatched.Select(tag => tag.Name));
        Assert.Equal(42L, Assert.Single(dispatched[0].PositionalArgs));
        Assert.Equal("red", dispatched[0].NamedArgs["Color"]);
    }

    [Fact]
    public void MergeUsesSingleDeclarationWithoutWarning()
    {
        var merged = KtoryTagDeclarations.Merge(new Dictionary<string, string>
        {
            [KtoryTagDeclarations.FileName] = Example
        });
        Assert.Empty(merged.Diagnostics);
        Assert.Empty(KtoryLinter.Analyze("#.portrait(hero).shake", merged.Declarations));
        Assert.Equal("KTR_W007", Assert.Single(KtoryLinter.Analyze("#.extra", merged.Declarations)).Code);
    }

    [Fact]
    public void MergeUnionsDistinctTagsAndAcceptsEquivalentDefinitions()
    {
        var merged = KtoryTagDeclarations.Merge(new Dictionary<string, string>
        {
            ["Assets/ktory.tags.json"] = """{"tags":{"sfx":{"params":[{"name":"clip","positional":true}]},"shake":{}}}""",
            ["Packages/ktory.tags.json"] = """{"tags":{"SFX":{"params":[{"name":"CLIP","type":"any","positional":true}]},"glow":{}}}"""
        });
        var notice = Assert.Single(merged.Diagnostics);
        Assert.Equal(KtoryDiagnosticSeverity.Warning, notice.Diagnostic.Severity);
        Assert.Equal("KTR_D003", notice.Diagnostic.Code);
        Assert.Contains("Assets/ktory.tags.json", notice.Diagnostic.Message);
        Assert.Contains("Packages/ktory.tags.json", notice.Diagnostic.Message);
        Assert.Empty(KtoryLinter.Analyze("""#.shake.glow.sfx("wind")""", merged.Declarations));
        Assert.Equal("KTR_W008", Assert.Single(KtoryLinter.Analyze("#.sfx(volume=1)", merged.Declarations)).Code);
    }

    [Fact]
    public void MergeConflictsOnlyDisableArgumentChecksForTheConflictingTag()
    {
        var merged = KtoryTagDeclarations.Merge(new Dictionary<string, string>
        {
            ["a/ktory.tags.json"] = """{"tags":{"sfx":{"params":[{"name":"clip","positional":true}]},"glow":{}}}""",
            ["b/ktory.tags.json"] = """{"tags":{"sfx":{}}}"""
        });
        Assert.Equal(new[] { "KTR_D003", "KTR_D004" }, merged.Diagnostics.Select(d => d.Diagnostic.Code));
        var conflict = merged.Diagnostics[1];
        Assert.Equal(KtoryDiagnosticSeverity.Warning, conflict.Diagnostic.Severity);
        Assert.Equal("b/ktory.tags.json", conflict.Path);
        Assert.Contains("a/ktory.tags.json", conflict.Diagnostic.Message);
        Assert.Contains("b/ktory.tags.json", conflict.Diagnostic.Message);
        Assert.Contains(".sfx", conflict.Diagnostic.Message);
        Assert.Equal(new[] { "KTR_W008", "KTR_W007" },
            KtoryLinter.Analyze("#.sfx(unknown=1).glow(unknown=1).extra", merged.Declarations).Select(d => d.Code));
    }

    [Fact]
    public void MergeRetainsFileErrorsAndUsesTheRemainingValidFile()
    {
        var merged = KtoryTagDeclarations.Merge(new Dictionary<string, string>
        {
            ["a/ktory.tags.json"] = """{"tags":{"wait":{}}}""",
            ["b/ktory.tags.json"] = """{"tags":{"sfx":{}}}"""
        });
        var error = Assert.Single(merged.Diagnostics, d => d.Diagnostic.Severity == KtoryDiagnosticSeverity.Error);
        Assert.Equal("a/ktory.tags.json", error.Path);
        Assert.Equal("KTR_D002", error.Diagnostic.Code);
        Assert.Empty(KtoryLinter.Analyze("#.sfx", merged.Declarations));
        Assert.Null(KtoryTagDeclarations.Merge(new Dictionary<string, string>()).Declarations);
    }

    [Theory]
    [InlineData("@tagCheck: OFF\n@defaultLang: en")]
    [InlineData("@defaultLang: en\n@tagCheck: off // local exception")]
    public void FileHeaderDisablesOnlyProjectTagChecks(string header)
    {
        var declarations = Parse(Example);
        const string script = ": text .portrait(42).unknown";
        Assert.Equal(2, KtoryLinter.Analyze(script, declarations).Count);
        Assert.Empty(KtoryLinter.Analyze(header + "\n" + script, declarations));
        Assert.Equal("en", KtoryParser.Parse(header + "\n" + script).DefaultLang);

        var unreferenced = Assert.Single(KtoryLinter.Analyze(header + "\n" + script + "\n=== Unused ===\n  : aside", declarations));
        Assert.Equal("KTR_W002", unreferenced.Code);
        foreach (var invalid in new[] { "-> Missing", "#.wait(seconds=false)" })
        {
            var expected = Assert.Single(KtoryLinter.Analyze(invalid));
            var actual = Assert.Single(KtoryLinter.Analyze(header + "\n" + invalid, declarations));
            Assert.Equal(KtoryDiagnosticSeverity.Error, actual.Severity);
            Assert.Equal(expected.Code, actual.Code);
        }
    }

    [Theory]
    [InlineData("on")]
    [InlineData("")]
    [InlineData("off extra")]
    [InlineData("'''")]
    public void InvalidTagCheckValueReportsSupportedValue(string value)
    {
        var error = Assert.Single(KtoryLinter.Analyze("@defaultLang: en\n@tagCheck: " + value + "\n: text"));
        Assert.Equal(KtoryDiagnosticSeverity.Error, error.Severity);
        Assert.Equal(2, error.Line);
        Assert.Contains("only supports 'off'", error.Message);
    }

    private static KtoryTagDeclarations Parse(string json)
    {
        var result = KtoryTagDeclarations.Parse(json);
        Assert.Empty(result.Errors);
        return Assert.IsType<KtoryTagDeclarations>(result.Declarations);
    }

    private static void AssertWarning(KtoryDiagnostic warning, string script, int line, string tag, string code)
    {
        var column = script.Split('\n')[line - 1].IndexOf(tag, StringComparison.Ordinal) + 1;
        Assert.True(column > 0);
        Assert.Equal(KtoryDiagnosticSeverity.Warning, warning.Severity);
        Assert.Equal(code, warning.Code);
        Assert.Equal((line, column, line, column + tag.Length),
            (warning.Line, warning.Column, warning.EndLine, warning.EndColumn));
    }
}
