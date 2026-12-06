using System.Text.Json;
using Ktory.Core.Runtime;

namespace Ktory.WebReader.Tests;

public class ReaderBridgeContractTests
{
    [Fact]
    public void ReloadRejectsOldTokensAndDuplicateChoicePreservesFirstBeat()
    {
        var host = new Host();
        const string script = "#choice\n  * [Enter]\n    .selected\n    : first\n    : second";
        var old = host.Start(script);
        string oldOption = Option(old, 0).GetProperty("id").GetString()!;
        var current = host.Start(script);
        Assert.NotEqual(Token(old).SessionId, Token(current).SessionId);

        var rejected = host.Choice(oldOption, Token(old));
        Assert.Equal("AwaitingChoice", rejected.GetProperty("status").GetString());
        Assert.Equal(Token(current), Token(rejected));
        Assert.Empty(rejected.GetProperty("visitedItems").EnumerateArray());
        Assert.Empty(rejected.GetProperty("recentTags").EnumerateArray());
        Assert.Contains(rejected.GetProperty("diagnostics").EnumerateArray(), item =>
            item.GetProperty("kind").GetInt32() == (int)ExecutionTraceKind.InputIgnored);

        Assert.Equal(Token(current), Token(host.Step(Token(old))));
        Assert.Equal(Token(current), Token(host.Step(new PresentationToken("", 0))));
        string option = Option(current, 0).GetProperty("id").GetString()!;
        var first = host.Choice(option, Token(current));
        Assert.Equal("first", Content(first));
        Assert.Single(first.GetProperty("recentTags").EnumerateArray());
        var duplicate = host.Choice(option, Token(current));
        Assert.Equal("first", Content(duplicate));
        Assert.Equal(Token(first), Token(duplicate));
        Assert.Single(duplicate.GetProperty("recentTags").EnumerateArray());
        Assert.Equal("second", Content(host.Step(Token(first))));
    }

    [Fact]
    public void DiagnosticsAndIndependentSpeakerLanguageSurviveSerialization()
    {
        var host = new Host();
        const string script = "@speaker alice: ja=\"アリス\"\nalice:\n  @fr: Bonjour\n  .effect\n#mystery\n  + [@ja: 次へ]\n    : branch";
        var first = host.Start(script, "en");
        var payload = first.GetProperty("payload");
        Assert.Equal("Bonjour", payload.GetProperty("content").GetString());
        Assert.Equal("fr", payload.GetProperty("actualLanguage").GetString());
        Assert.Equal("ja", payload.GetProperty("speakerActualLanguage").GetString());
        var warnings = first.GetProperty("diagnostics");
        Assert.Equal(2, warnings.GetArrayLength());
        Assert.All(warnings.EnumerateArray(), item => Assert.Equal(2, item.GetProperty("lineNumber").GetInt32()));
        var refresh = host.Language("en", Token(first));
        Assert.Equal(2, refresh.GetProperty("diagnostics").GetArrayLength());
        Assert.Single(refresh.GetProperty("recentTags").EnumerateArray());

        var menu = host.Step(Token(refresh));
        Assert.Equal("ja", Option(menu, 0).GetProperty("actualLanguage").GetString());
        Assert.Contains(menu.GetProperty("diagnostics").EnumerateArray(), item =>
            item.GetProperty("message").GetString()!.Contains("mystery") &&
            item.GetProperty("lineNumber").GetInt32() == 5);
        var clean = host.Start(": clean");
        Assert.Empty(clean.GetProperty("diagnostics").EnumerateArray());
    }

    [Fact]
    public void PreviewPolicyIsExplicitAndSessionCommandsRejectOldSession()
    {
        var host = new Host();
        const string script = "#choice.loop\n  + ? {has_key} [Unknown]\n    : unknown branch\n  + ? {false} [False]\n    : false branch\n: after";
        var old = host.Start(script);
        var current = host.Start(script);
        Assert.True(Option(current, 0).GetProperty("canSelect").GetBoolean());
        Assert.False(Option(current, 1).GetProperty("canSelect").GetBoolean());
        Assert.Empty(current.GetProperty("diagnostics").EnumerateArray());
        Assert.Equal("zh", host.Language("en", Token(old)).GetProperty("requestedLanguage").GetString());
        Assert.Equal("AwaitingChoice", host.Break(Token(old)).GetProperty("status").GetString());
        var translated = host.Language("en", Token(current));
        Assert.Equal("en", translated.GetProperty("requestedLanguage").GetString());
        Assert.Equal("after", Content(host.Break(Token(translated))));
    }

    [Fact]
    public void SpeakerDefaultsResolveBeforeSerializationAndRefreshDoesNotReplay()
    {
        var host = new Host();
        var first = host.Start("@speaker alice: zh=Alice\n  .emotion(normal).voice(soft)\nalice: first .emotion(happy)\nalice: second");
        var tags = first.GetProperty("payload").GetProperty("tags");
        Assert.Equal("happy", tags[1].GetProperty("positionalArgs")[0].GetString());
        var refreshed = host.Language("en", Token(first));
        Assert.Equal(first.GetProperty("recentTags").GetArrayLength(), refreshed.GetProperty("recentTags").GetArrayLength());
        var second = host.Step(Token(refreshed));
        Assert.Equal("normal", second.GetProperty("payload").GetProperty("tags")[0].GetProperty("positionalArgs")[0].GetString());
    }

    [Fact]
    public void HttpBridgeSerializesLiteralSegmentsInBothLanguagesAndChoices()
    {
        const string script = "@defaultLang: zh\nAlice:\n  @zh: 前'''<b>.wait</b>'''后\n  @en: '''\n    **literal**\n    // text\n  '''\n#choice\n  + [@zh: '''[literal]'''] [@en: '''<i>literal</i>''']\n    : branch";
        var http = new RunnerSessionService();
        var options = new JsonSerializerOptions(JsonSerializerDefaults.Web);
        var first = JsonSerializer.SerializeToElement(http.Start(script, "zh", null, "en"), options);
        var text = first.GetProperty("payload").GetProperty("text");
        Assert.True(text.GetProperty("primary").GetProperty("segments")[1].GetProperty("isLiteral").GetBoolean());
        Assert.Equal("**literal**\n// text", text.GetProperty("secondary").GetProperty("segments")[0].GetProperty("content").GetString());
        var token = new PresentationToken(first.GetProperty("sessionId").GetString()!, first.GetProperty("presentationId").GetInt64());
        var next = JsonSerializer.SerializeToElement(http.Step(token), options);
        var choice = next.GetProperty("choice").GetProperty("options")[0].GetProperty("text");
        Assert.Equal("[literal]", choice.GetProperty("primary").GetProperty("segments")[0].GetProperty("content").GetString());
        Assert.True(choice.GetProperty("secondary").GetProperty("segments")[0].GetProperty("isLiteral").GetBoolean());
    }

    private static JsonElement Option(JsonElement state, int index) => state.GetProperty("choice").GetProperty("options")[index];
    private static string? Content(JsonElement state) => state.GetProperty("payload").GetProperty("content").GetString();
    private static PresentationToken Token(JsonElement state) => new(
        state.GetProperty("sessionId").GetString()!, state.GetProperty("presentationId").GetInt64());

    private sealed class Host
    {
        private readonly RunnerSessionService _http = new();
        private static readonly JsonSerializerOptions JsonOptions = new(JsonSerializerDefaults.Web);
        private static JsonElement State(RunnerSessionState state) => JsonSerializer.SerializeToElement(state, JsonOptions);
        public JsonElement Start(string script, string locale = "zh") => State(_http.Start(script, locale, null));
        public JsonElement Step(PresentationToken token) => State(_http.Step(token));
        public JsonElement Choice(string id, PresentationToken token) => State(_http.SubmitChoice(id, token));
        public JsonElement Language(string locale, PresentationToken token) => State(_http.SetLanguage(locale, token));
        public JsonElement Break(PresentationToken token) => State(_http.Break(token));
    }
}
