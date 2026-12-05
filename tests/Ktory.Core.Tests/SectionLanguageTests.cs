using Ktory.Core.Ast;
using Ktory.Core.Common;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;

namespace Ktory.Core.Tests;

public class SectionLanguageTests
{
    private const string Script = """
        @defaultLang: ja
        : 本文
          @en: Prose
          @zh: 正文
        === Song ===
          @defaultLang: en
          @primaryLang: en
          : English lyrics
            @ja: 歌詞
            @zh: 歌词
        """;

    [Fact]
    public void ReadsDeclaredAndInheritedValuesAndBindsInlineContentToItsSection()
    {
        var file = KtoryParser.Parse("""
            @tagCheck: off
            @DeFaUlTlAnG = ja
            @PRIMARYlang: es
            @secondaryLang = fr
            : root
            === Song ===
              // A comment can precede language settings.
              @defaultLang: en
              @secondaryLang: OFF
              #choice
                * [Label]
                  [@es: Etiqueta]
                  : inline
            === Other ===
              @primaryLang = en
              : other
            """);

        Assert.True(file.TagCheckDisabled);
        Assert.True(file.HasExplicitDefaultLang);
        Assert.Equal("ja", file.DefaultLang);
        Assert.Equal("es", file.RootBlock.Languages.PrimaryLanguage);
        Assert.Equal("fr", file.RootBlock.Languages.SecondaryLanguage);
        Assert.Same(file.RootBlock, Assert.IsType<TextStep>(Assert.Single(file.RootBlock.Steps)).Section);
        var song = file.Blocks["Song"];
        Assert.Equal("en", song.DeclaredLanguages.DefaultLanguage);
        Assert.Null(song.DeclaredLanguages.PrimaryLanguage);
        Assert.Equal("OFF", song.DeclaredLanguages.SecondaryLanguage);
        Assert.Equal("en", song.Languages.DefaultLanguage);
        Assert.Equal("es", song.Languages.PrimaryLanguage);
        Assert.Equal("OFF", song.Languages.SecondaryLanguage);
        var item = Assert.Single(Assert.IsType<ContainerStep>(Assert.Single(song.Steps)).Items);
        Assert.Same(song, item.Section);
        Assert.Same(song, Assert.IsType<TextStep>(Assert.Single(item.InlineSteps)).Section);
        var other = file.Blocks["Other"];
        Assert.Null(other.DeclaredLanguages.DefaultLanguage);
        Assert.Equal("ja", other.Languages.DefaultLanguage);
        Assert.Equal("en", other.Languages.PrimaryLanguage);
        Assert.Equal("fr", other.Languages.SecondaryLanguage);
        Assert.Equal("other", Assert.IsType<TextStep>(Assert.Single(other.Steps)).TextVariants[""]);
    }

    [Fact]
    public void ImplicitFileBaselineIsInheritedEvenWhenAnotherSectionDeclaresItsOwn()
    {
        var file = KtoryParser.Parse("=== A ===\n  @defaultLang: en\n  : Hello\n    @ja: こんにちは\n=== B ===\n  : 你好");
        Assert.False(file.HasExplicitDefaultLang);
        Assert.Null(file.RootBlock.DeclaredLanguages.DefaultLanguage);
        Assert.Equal("zh", file.RootBlock.Languages.DefaultLanguage);
        Assert.Equal("en", file.Blocks["A"].Languages.DefaultLanguage);
        Assert.Equal("zh", file.Blocks["B"].Languages.DefaultLanguage);
    }

    [Theory]
    [InlineData(": root\n@defaultLang: en", 2, 1)]
    [InlineData(": Text\n  @primaryLang: en", 2, 3)]
    [InlineData("=== A ===\n  : Text\n    @SECONDARYLANG = off", 3, 5)]
    [InlineData("=== A ===\n@primaryLang: en", 2, 1)]
    [InlineData("=== A ===\n  #choice\n    * [Label]\n      @primaryLang = en", 4, 7)]
    [InlineData("#choice\n  * [@primaryLang: en]", 2, 6)]
    [InlineData("@speaker a: en=A\n  @secondaryLang: off", 2, 3)]
    public void MisplacedDeclarationsReportTheirLineAndColumn(string script, int line, int column)
    {
        var error = Assert.Throws<KtoryException>(() => KtoryParser.Parse(script));
        Assert.Equal(line, error.Line);
        Assert.Equal(column, error.Column);
        Assert.Contains("only appear at the start of the file or at the start of a section", error.Message);
    }

    [Theory]
    [InlineData("@primaryLang: off")]
    [InlineData("=== A ===\n  @defaultLang: OFF")]
    public void OnlySecondaryLanguageAcceptsOff(string script)
    {
        var error = Assert.Throws<KtoryException>(() => KtoryParser.Parse(script));
        Assert.Contains("only @secondaryLang accepts 'off'", error.Message);
    }

    [Theory]
    [InlineData("zh", "en", "zh", "en")]
    [InlineData("ja", null, "ja", null)]
    [InlineData("EN", "zh", "zh", "zh")]
    [InlineData("en", null, null, null)]
    public void FixedPrimaryMovesTheReadersLanguageToSecondary(string primary, string? secondary,
        string? songSecondary, string? rootSecondary)
    {
        var seq = Create(Script);
        seq.Start(requestedLocale: primary, secondaryLocale: secondary);
        Assert.Equal(primary, seq.CurrentPayload!.RequestedLanguage);
        Assert.Equal(rootSecondary, seq.CurrentPayload.Text.Secondary?.RequestedLanguage);
        seq.Start("Song", primary, secondary);
        Assert.Equal(primary, seq.RequestedLanguage);
        Assert.Equal(secondary, seq.SecondaryLanguage);
        Assert.Equal("English lyrics", seq.CurrentPayload!.Content);
        Assert.Equal("en", seq.CurrentPayload.RequestedLanguage);
        Assert.Equal("en", seq.CurrentPayload.ActualLanguage);
        Assert.Equal(songSecondary, seq.CurrentPayload.Text.Secondary?.RequestedLanguage);
        Assert.Equal(songSecondary, seq.CurrentPayload.Text.Secondary?.ActualLanguage);
    }

    [Theory]
    [InlineData("", "ja", "zh")]
    [InlineData("@primaryLang: en", "en", "zh")]
    [InlineData("@primaryLang: zh", "zh", null)]
    [InlineData("@primaryLang: en\n  @secondaryLang: OFF", "en", null)]
    public void FixedSecondaryOverridesGlobalAndSuppressesDuplicateActualLanguage(
        string declarations, string primary, string? secondary)
    {
        var seq = Create($"""
            @defaultLang: ja
            @secondaryLang: zh
            === A ===
              {declarations}
              : 日本語
                @en: English
                @zh: 中文
            """);
        seq.Start("A", "ja", "en");
        Assert.Equal(primary, seq.CurrentPayload!.ActualLanguage);
        Assert.Equal(secondary, seq.CurrentPayload.Text.Secondary?.ActualLanguage);
    }

    [Fact]
    public void NullGlobalPrimaryFollowsEachBaselineAndSurvivesSecondaryChanges()
    {
        var seq = Create(Script.Replace("@primaryLang: en", "// no fixed primary"));
        seq.Start();
        Assert.Equal("ja", seq.CurrentPayload!.RequestedLanguage);
        seq.Start("Song");
        Assert.Equal("ja", seq.RequestedLanguage);
        Assert.Equal("en", seq.CurrentPayload!.RequestedLanguage);
        seq.SetSecondaryLanguage("zh");
        Assert.Equal("en", seq.CurrentPayload.RequestedLanguage);
        Assert.Equal("歌词", seq.CurrentPayload.Text.Secondary?.Content);
        seq.SetLanguage("ja");
        Assert.Equal("歌詞", seq.CurrentPayload.Content);
        seq.SetLanguage(null);
        Assert.Equal("English lyrics", seq.CurrentPayload.Content);
        Assert.Equal("ja", seq.RequestedLanguage);
    }

    [Fact]
    public void TextFallbackAndExactSecondaryUseTheSectionBaseline()
    {
        var seq = Create(Script.Replace("@primaryLang: en", "// no fixed primary"));
        seq.Start("Song", "fr", "it");
        Assert.Equal("English lyrics", seq.CurrentPayload!.Content);
        Assert.Equal("fr", seq.CurrentPayload.RequestedLanguage);
        Assert.Equal("en", seq.CurrentPayload.ActualLanguage);
        Assert.Null(seq.CurrentPayload.Text.Secondary);
        seq.SetLanguageOutput("zh", "en");
        Assert.Equal("歌词", seq.CurrentPayload.Content);
        Assert.Equal("English lyrics", seq.CurrentPayload.Text.Secondary?.Content);
        seq.SetSecondaryLanguage("ja");
        Assert.Equal("歌詞", seq.CurrentPayload.Text.Secondary?.Content);
    }

    [Fact]
    public void SpeakerFallbackAndChoiceSubmissionUseTheSectionsEffectiveLanguages()
    {
        var seq = Create("""
            @defaultLang: ja
            @speaker alice: fr=Alicia | ja=アリス
            @speaker bob: en=Bob | ja=ボブ
            === Song ===
              @defaultLang: en
              @primaryLang: es
              alice: Prelude
              bob: Intro
              alice:
                @zh: 前奏
              #choice
                * [Continue] [@es: Seguir] [@ja: 続ける]
                  : English ending
                    @ja: 終わり
            """);
        var warnings = new List<ExecutionTrace>();
        void Record(TurnResult result)
        {
            warnings.AddRange(result.Diagnostics.Where(entry => entry.Kind == ExecutionTraceKind.Warning));
        }
        Record(seq.Start("Song", "ja"));
        Assert.Equal("アリス", seq.CurrentPayload!.Speaker);
        Assert.Equal("es", seq.CurrentPayload.SpeakerName!.Primary.RequestedLanguage);
        Assert.Equal("ja", seq.CurrentPayload.SpeakerActualLanguage);
        Assert.Null(seq.CurrentPayload.SpeakerName.Secondary);
        Record(seq.Step());
        Assert.Equal("Bob", seq.CurrentPayload!.Speaker);
        Assert.Equal("ボブ", seq.CurrentPayload.SpeakerName!.Secondary?.Content);
        Assert.Empty(warnings);
        Record(seq.Step());
        Assert.Equal("zh", seq.CurrentPayload!.ActualLanguage);
        Assert.Contains("default language 'en'", Assert.Single(warnings).Message);
        Record(seq.Step());
        var option = Assert.Single(seq.CurrentChoice!.Options);
        Assert.Equal("Seguir", option.Label);
        Assert.Equal("es", option.RequestedLanguage);
        Assert.Equal("続ける", option.Text.Secondary?.Content);
        Record(seq.SubmitChoice("[Seguir]"));
        Assert.Equal("English ending", seq.CurrentPayload!.Content);
        Assert.Equal("en", seq.CurrentPayload.ActualLanguage);
    }

    [Fact]
    public void SectionOverrideHasPriorityIsIdempotentAndUsesSessionTokens()
    {
        var seq = Create(Script.Replace("  @primaryLang: en", "  @primaryLang: en\n  @secondaryLang: off"));
        var refreshes = new List<StoryOutput>();
        void Record(TurnResult result)
        {
            refreshes.AddRange(result.Outputs.Where(output => output.Kind == StoryOutputKind.LanguageRefresh));
        }
        Record(seq.Start("Song", "zh", "ja"));
        var token = seq.CurrentPresentationToken;
        Assert.Null(seq.CurrentPayload!.Text.Secondary);

        Record(seq.SetSectionLanguageOutput("SONG", "ja", "zh", token));
        Assert.Equal("歌詞", seq.CurrentPayload.Content);
        Assert.Equal("歌词", seq.CurrentPayload.Text.Secondary?.Content);
        Assert.Equal(LanguageRefreshChange.PrimaryChanged, Assert.Single(refreshes).LanguageChange);
        Record(seq.SetSectionLanguageOutput("Song", "JA", "ZH"));
        Assert.Single(refreshes);
        Record(seq.SetSectionLanguageOutput("Song", "ja", null));
        Assert.Null(seq.CurrentPayload.Text.Secondary);
        Assert.Equal(LanguageRefreshChange.SecondaryOnly, refreshes.Last().LanguageChange);
        Record(seq.ClearSectionLanguageOutput("Song", token));
        Assert.Equal("English lyrics", seq.CurrentPayload.Content);
        Assert.Null(seq.CurrentPayload.Text.Secondary);
        Record(seq.ClearSectionLanguageOutput("Song"));
        Assert.Equal(3, refreshes.Count);
        Assert.Equal(token, seq.CurrentPresentationToken);
        Assert.Equal("zh", seq.RequestedLanguage);
        Assert.Equal("ja", seq.SecondaryLanguage);
        Assert.Contains("missing", Assert.Throws<ArgumentException>(() => seq.SetSectionLanguageOutput("missing", "ja", null)).Message);
        Assert.Contains("missing", Assert.Throws<ArgumentException>(() => seq.ClearSectionLanguageOutput("missing")).Message);

        Record(seq.SetSectionLanguageOutput("Song", "zh", null, token));
        Record(seq.Start("Song", "zh"));
        Record(seq.SetSectionLanguageOutput("Song", "ja", null));
        Record(seq.ClearSectionLanguageOutput("Song", token));
        Record(seq.SetSectionLanguageOutput("Song", "zh", null, token));
        Assert.Equal("歌詞", seq.CurrentPayload!.Content);
        Record(seq.Start("Song", "zh"));
        Assert.Equal("English lyrics", seq.CurrentPayload!.Content);
        Record(seq.Start(requestedLocale: "zh"));
        Record(seq.SetSectionLanguageOutput("root", "en", null));
        Assert.Equal("Prose", seq.CurrentPayload!.Content);
    }

    [Fact]
    public void RetainedLyricsUseTheirOriginalSectionAfterBothPlayheadsEnd()
    {
        var seq = Create("""
            @defaultLang: ja
            #.track(source=Wrapper).await
            === Wrapper ===
              => Song
              -> end
            === Song ===
              @defaultLang: en
              @primaryLang: en
              : English lyrics .effect
                @ja: 歌詞
                @zh: 歌词
              -> return
            """);
        int effects = 0;
        void Record(TurnResult result)
        {
            foreach (var tags in result.TagDispatches) effects += tags.Count(tag => tag.Name == "effect");
        }
        Record(seq.Start(requestedLocale: "en", secondaryLocale: "zh"));
        Assert.Equal(ExecutionStatus.Completed, seq.Status);
        var retained = Assert.Single(seq.GetRetainedPresentations());
        var turn = seq.SetSecondaryLanguage("ja");
        Record(turn);
        var refresh = Assert.Single(turn.Outputs);
        Assert.Equal(retained.Token, refresh.Token);
        Assert.Equal(LanguageRefreshChange.SecondaryOnly, refresh.LanguageChange);
        Assert.Equal("English lyrics", refresh.Payload!.Content);
        Assert.Equal("歌詞", refresh.Payload.Text.Secondary?.Content);
        var turn2 = seq.SetSectionLanguageOutput("Song", "zh", null);
        Record(turn2);
        Assert.Equal("歌词", Assert.Single(turn2.Outputs).Payload!.Content);
        seq.ReleaseOutput(retained.Token);
        var turn3 = seq.ClearSectionLanguageOutput("Song");
        Record(turn3);
        Assert.Empty(turn3.Outputs);
        Assert.Equal(1, effects);
    }

    [Fact]
    public void ActualChangesDrivePrintingAndReadingTiming()
    {
        var seq = Create(Script.Replace("English lyrics", "one two three four five six seven .wait"));
        var manager = new MultiTrackPresentationController(seq);
        seq.Start("Song", "zh");
        manager.Synchronize();
        var policy = manager.GetController("root")!;
        var token = seq.CurrentPresentationToken;
        manager.Update(0.25);
        var before = (policy.ElapsedInPhase, policy.HoldDuration, policy.MinimumHoldRemaining);

        var turn = seq.SetLanguage("ja");
        manager.RefreshLanguage();
        Assert.Equal(LanguageRefreshChange.SecondaryOnly, Assert.Single(turn.Outputs).LanguageChange);
        Assert.Equal("歌詞", seq.CurrentPayload!.Text.Secondary?.Content);
        Assert.Equal(PresentationPhase.Printing, policy.Phase);
        Assert.Equal(before, (policy.ElapsedInPhase, policy.HoldDuration, policy.MinimumHoldRemaining));

        var turn2 = seq.SetSecondaryLanguage("fr"); // Global primary still occupies the secondary slot.
        manager.RefreshLanguage();
        Assert.Equal(LanguageRefreshChange.Unchanged, Assert.Single(turn2.Outputs).LanguageChange);
        Assert.Equal(PresentationPhase.Printing, policy.Phase);
        Assert.Equal(before, (policy.ElapsedInPhase, policy.HoldDuration, policy.MinimumHoldRemaining));

        var turn3 = seq.SetSectionLanguageOutput("Song", "zh", null);
        manager.RefreshLanguage(secondaryOnly: true); // The actual primary change takes precedence.
        Assert.Equal(LanguageRefreshChange.PrimaryChanged, Assert.Single(turn3.Outputs).LanguageChange);
        Assert.Equal(PresentationPhase.Holding, policy.Phase);
        Assert.Equal(1, policy.HoldDuration);
        Assert.Equal(token, seq.CurrentPresentationToken);
    }

    [Fact]
    public void ChangesToThePrimarySpeakerAloneArePrimaryChanges()
    {
        var seq = Create("@defaultLang: ja\n@speaker a: ja=アリス | en=Alice\na: 本文");
        seq.Start(requestedLocale: "ja");
        var turn = seq.SetLanguage("en");
        var output = Assert.Single(turn.Outputs);
        Assert.Equal("本文", output.Payload!.Content);
        Assert.Equal("ja", output.Payload.ActualLanguage);
        Assert.Equal("Alice", output.Payload.Speaker);
        Assert.Equal(LanguageRefreshChange.PrimaryChanged, output.LanguageChange);
    }

    [Fact]
    public void LinterChecksTheInheritedAndLocalSettingsOnEveryTranslatedField()
    {
        var diagnostics = KtoryLinter.Analyze("""
            @defaultLang: ja
            @primaryLang: en
            @secondaryLang: fr
            === Song ===
              @defaultLang: en
              : Baseline
                @zh: 译文
              #choice
                * [@ja: 続ける]
                  : Untranslated
            === Muted ===
              @secondaryLang: off
              : 日本語
                @en: English
            """);
        var baseline = Assert.Single(diagnostics, d => d.Code == "KTR_W003");
        Assert.Equal(9, baseline.Line);
        Assert.Contains("default language 'en'", baseline.Message);
        var primary = Assert.Single(diagnostics, d => d.Code == "KTR_W013");
        Assert.Equal(9, primary.Line);
        Assert.Contains("section 'Song'", primary.Message);
        Assert.Contains("fixed primary language 'en'", primary.Message);
        Assert.Equal(new[] { 6, 9 }, diagnostics.Where(d => d.Code == "KTR_W014").Select(d => d.Line).ToArray());
        Assert.All(diagnostics.Where(d => d.Code == "KTR_W014"),
            d => Assert.Contains("fixed secondary language 'fr'", d.Message));
    }

    private static KtorySequencer Create(string source) => new(KtoryParser.Parse(source));
}
