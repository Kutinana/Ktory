using System;
using System.Collections.Generic;
using System.Text.RegularExpressions;
using Ktory.Core.Ast;
using Ktory.Core.Common;
using Ktory.Core.Runtime;
using Ktory.Unity;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.TestTools;

public sealed class RecordingLinePresenter : KtoryLinePresenter
{
    public KtoryLine Line;
    public bool Revealed, Hidden;
    public bool CompleteOnTick;
    public int Refreshes;
    public override void Show(KtoryLine line) { Line = line; Revealed = Hidden = false; }
    public override bool Tick(float dt) => CompleteOnTick;
    public override void RevealImmediately() => Revealed = true;
    public override void Refresh(KtoryLine line)
    {
        Line = line;
        if (line.LanguageChange == LanguageRefreshChange.PrimaryChanged) Revealed = true;
        Refreshes++;
    }
    public override void Hide() => Hidden = true;
    public override void Clear() { Line = null; Revealed = Hidden = false; }
}

public sealed class RecordingChoicePresenter : KtoryChoicePresenter
{
    public Action<string> Submit;
    public ChoicePayload Choice;
    public override void Show(ChoicePayload choice, Action<string> submit) { Choice = choice; Submit = submit; }
    public override void Clear() { Choice = null; Submit = null; }
}

public sealed class SnapshotTagHandler : KtoryTagHandler
{
    public override IEnumerable<string> TagNames => new[] { "effect" };
    public int Effects, Beats, Clears;
    public override void Handle(TagData tag, KtoryTagContext ctx) => Effects++;
    public override void OnBeat(KtoryLine line) => Beats++;
    public override void Clear() => Clears++;
}

public sealed class RecordingClockSource : KtoryClockSource
{
    public double? Position;
    public int Resets;
    public override string SourceName => "progress";
    public override double? ReadPosition() => Position;
    public override void ResetPosition() { Resets++; Position = 0; }
}

public sealed class KtoryPlayerTests
{
    private GameObject root;
    private KtoryPlayer player;
    private RecordingLinePresenter line;
    private RecordingChoicePresenter choices;

    [SetUp]
    public void SetUp()
    {
        root = new GameObject("Test Player");
        line = root.AddComponent<RecordingLinePresenter>();
        choices = root.AddComponent<RecordingChoicePresenter>();
        player = root.AddComponent<KtoryPlayer>();
        player.playOnStart = false; player.manualTick = true;
        player.mainLinePresenter = line; player.choicePresenter = choices;
    }
    [TearDown]
    public void TearDown() => UnityEngine.Object.DestroyImmediate(root);

    [Test]
    public void LockedClicksAreDiscardedAndRevealDoesNotAdvance()
    {
        player.Play(new TextAsset(": First .skippable(enabled=false, seconds=2)\n: Second"));
        var first = line.Line.Token;
        player.Advance();
        Assert.False(line.Revealed);
        Assert.False(player.AwaitingAdvance);
        player.Tick(1);
        player.Advance();
        Assert.False(line.Revealed);
        Assert.False(player.AwaitingAdvance);
        player.Tick(1);
        Assert.False(line.Revealed);
        player.Advance();
        Assert.True(line.Revealed);
        Assert.True(player.AwaitingAdvance);
        Assert.AreEqual(first, line.Line.Token);
        player.Advance();
        Assert.AreEqual(first, line.Line.Token);
        player.Tick(0);
        player.Advance();
        Assert.AreEqual("Second", line.Line.Payload.Content);
        Assert.False(player.AwaitingAdvance);
    }

    [Test]
    public void AwaitingAdvanceTracksPrintingAndChoice()
    {
        player.Play(new TextAsset(": First\n#choice\n  * [Enter]\n    : Branch"));
        Assert.False(player.AwaitingAdvance);
        line.CompleteOnTick = true;
        player.Tick(0.1f);
        Assert.True(player.AwaitingAdvance);
        line.CompleteOnTick = false;
        player.Advance();
        Assert.AreEqual(ExecutionStatus.AwaitingChoice, player.CurrentSequencer.Status);
        Assert.False(player.AwaitingAdvance);
        player.Tick(0);
        choices.Submit(choices.Choice.Options[0].Id);
        Assert.AreEqual("Branch", line.Line.Payload.Content);
        Assert.False(player.AwaitingAdvance);
    }

    [Test]
    public void AwaitingAdvanceStaysFalseThroughAutomaticHold()
    {
        player.Play(new TextAsset(": Automatic .wait(seconds=1).next\n: Manual"));
        Assert.False(player.AwaitingAdvance);
        player.Advance(); // reveal Automatic; its hold has started
        Assert.AreEqual("Automatic", line.Line.Payload.Content);
        Assert.False(player.AwaitingAdvance);
        player.Tick(0.5f);
        Assert.False(player.AwaitingAdvance);
        player.Tick(0.5f);
        Assert.AreEqual("Manual", line.Line.Payload.Content);
        Assert.False(player.AwaitingAdvance);
    }

    [Test]
    public void OldMenuCallbackCannotSubmitIntoRestartedSession()
    {
        var text = new TextAsset("#choice\n  * [Enter]\n    : branch");
        player.Play(text);
        var old = choices.Submit;
        string id = choices.Choice.Options[0].Id;
        player.Stop();
        player.Play(text);
        var current = player.CurrentSequencer.CurrentPresentationToken;
        old(id);
        Assert.AreEqual(current, player.CurrentSequencer.CurrentPresentationToken);
        Assert.AreEqual(ExecutionStatus.AwaitingChoice, player.CurrentSequencer.Status);
        choices.Submit(choices.Choice.Options[0].Id);
        Assert.AreEqual("branch", line.Line.Payload.Content);
    }

    [Test]
    public void PlayerDeliversTagsBeforeCallingItsConditionHandler()
    {
        var handler = root.AddComponent<SnapshotTagHandler>();
        player.tagHandlers = new KtoryTagHandler[] { handler };
        var effectsAtEvaluation = new List<int>();
        player.EvaluateCondition = request =>
        {
            effectsAtEvaluation.Add(handler.Effects);
            return request.Expression == "have_key";
        };
        player.Play(new TextAsset("#choice.effect\n  #if have_key\n    + [Enter]\n      : Branch .effect\n  #if locked\n    + [Locked]"));

        CollectionAssert.AreEqual(new[] { 1, 1 }, effectsAtEvaluation);
        Assert.AreEqual(1, handler.Effects);
        Assert.True(choices.Choice.Options[0].CanSelect);
        Assert.False(choices.Choice.Options[1].CanSelect);
        choices.Submit(choices.Choice.Options[0].Id);
        Assert.AreEqual("Branch", line.Line.Payload.Content);
        Assert.AreEqual(2, handler.Effects);
    }

    [Test]
    public void PlayerEstablishesTimingForALineReachedByAutomaticConditionEvaluation()
    {
        var handler = root.AddComponent<SnapshotTagHandler>();
        player.tagHandlers = new KtoryTagHandler[] { handler };
        line.CompleteOnTick = true;
        var evaluations = new List<string>();
        player.EvaluateCondition = request =>
        {
            evaluations.Add(request.Expression);
            return true;
        };
        player.Play(new TextAsset(": First .next(1)\n#if cue\n  : Second .effect.next(2)\n: Third"));

        player.Tick(1);
        CollectionAssert.AreEqual(new[] { "cue" }, evaluations);
        Assert.AreEqual("Second", line.Line.Payload.Content);
        Assert.AreEqual(1, handler.Effects);
        player.Tick(1);
        Assert.AreEqual("Second", line.Line.Payload.Content);
        player.Tick(1);
        Assert.AreEqual("Third", line.Line.Payload.Content);
        Assert.AreEqual(1, handler.Effects);
    }

    [Test]
    public void PlayerResetsExternalClockAndPublishesItsNextPosition()
    {
        var clock = root.AddComponent<RecordingClockSource>();
        clock.Position = 8;
        player.clockSources = new KtoryClockSource[] { clock };
        player.Play(new TextAsset("#.clock(source=progress)\n: First .at(5)\n#.resetClock()\n: Second .at(5)"));
        Assert.AreEqual("First", line.Line.Payload.Content);

        player.Advance(); // Reveal.
        player.Tick(0);
        player.Advance(); // Advance to the external reset and the next gate.
        Assert.AreEqual(1, clock.Resets);
        var sequencer = player.CurrentSequencer!;
        Assert.AreEqual(ExecutionStatus.WaitingForClock, sequencer.Status);
        player.Tick(0);
        Assert.AreEqual(0, sequencer.GetClocks()[0].Position);
        Assert.AreEqual("First", line.Line.Payload.Content);

        clock.Position = 5;
        player.Tick(0);
        Assert.AreEqual("Second", line.Line.Payload.Content);
    }

    [UnityTest]
    public System.Collections.IEnumerator AutomaticClockExcludesTheFrameBeforePlayAndRestore()
    {
        yield return null;
        Assert.Greater(Time.unscaledDeltaTime, 0);
        player.manualTick = false;
        player.Play(new TextAsset(": First\n: Second"));
        player.SendMessage("Update");
        Assert.AreEqual(0, player.CurrentSequencer.ElapsedSeconds);

        player.Tick(0.5f);
        string saved = player.SaveSnapshot();
        player.LoadSnapshot(saved);
        double restored = player.CurrentSequencer.ElapsedSeconds;
        Assert.AreEqual(0.5, restored);
        player.SendMessage("Update");
        Assert.AreEqual(restored, player.CurrentSequencer.ElapsedSeconds);
        yield return null;
        yield return null;
        Assert.Greater(player.CurrentSequencer.ElapsedSeconds, restored);
    }

    [Test]
    public void LoadSnapshotRedrawsTheLineWithoutReplayingOrClearingEffects()
    {
        var handler = root.AddComponent<SnapshotTagHandler>();
        player.tagHandlers = new KtoryTagHandler[] { handler };
        line.CompleteOnTick = true;
        player.Play(new TextAsset(": Saved .effect\n: Later .effect"));
        string snapshot = player.SaveSnapshot();
        var old = line.Line.Token;
        player.Advance();
        Assert.AreEqual("Later", line.Line.Payload.Content);
        int clears = handler.Clears;
        Assert.False(player.LoadSnapshot(snapshot));
        Assert.AreEqual("Saved", line.Line.Payload.Content);
        Assert.True(line.Line.IsRestored);
        Assert.AreNotEqual(old.SessionId, line.Line.Token.SessionId);
        Assert.AreEqual(2, handler.Effects);
        Assert.AreEqual(2, handler.Beats);
        Assert.AreEqual(clears, handler.Clears);
        Assert.AreEqual(snapshot, player.SaveSnapshot());

        Assert.Throws<KtorySnapshotException>(() => player.LoadSnapshot("{}"));
        Assert.AreEqual("Saved", line.Line.Payload.Content);
        Assert.AreEqual(clears, handler.Clears);
    }

    [Test]
    public void MissingReleaseMapDoesNotReplaceLiveSessionOrClearEffects()
    {
        var handler = root.AddComponent<SnapshotTagHandler>();
        player.tagHandlers = new KtoryTagHandler[] { handler };
        player.Play(new TextAsset(": Saved .effect\n: Next"));
        var save = player.SaveSnapshot();
        player.Play(new TextAsset(": Inserted .effect\n: Saved .effect\n: Next"));
        var active = line.Line.Token;
        var clears = handler.Clears;
        Assert.Throws<KtorySnapshotException>(() => player.LoadSnapshot(save));
        Assert.AreEqual(active, line.Line.Token);
        Assert.AreEqual("Inserted", line.Line.Payload.Content);
        Assert.AreEqual(clears, handler.Clears);
        Assert.AreEqual(2, handler.Effects);
    }

    [Test]
    public void LoadSnapshotReopensAChoiceWithANewCallback()
    {
        player.Play(new TextAsset("#choice\n  + [Enter]\n    : Branch"));
        string snapshot = player.SaveSnapshot();
        var submitOld = choices.Submit;
        string id = choices.Choice.Options[0].Id;
        submitOld(id);
        Assert.AreEqual("Branch", line.Line.Payload.Content);

        player.LoadSnapshot(snapshot);
        Assert.AreEqual("Enter", choices.Choice.Options[0].Label);
        submitOld(id);
        Assert.AreEqual(ExecutionStatus.AwaitingChoice, player.CurrentSequencer.Status);
        choices.Submit(choices.Choice.Options[0].Id);
        Assert.AreEqual("Branch", line.Line.Payload.Content);
    }

    [Test]
    public void InvalidScriptRaisesErrorWithoutEscaping()
    {
        Exception error = null;
        player.Error += value => error = value;
        LogAssert.Expect(LogType.Exception, new Regex(".*", RegexOptions.Singleline));
        Assert.DoesNotThrow(() => player.Play(new TextAsset(": '''unterminated")));
        Assert.NotNull(error);
        Assert.False(player.HasSession);
    }

    [Test]
    public void LoopAndAwaitAreRecognizedAsCoreTags()
    {
        player.trackPresenters.Add(new KtoryPlayer.TrackPresenter { trackName = "", presenter = root.AddComponent<RecordingLinePresenter>() });
        var warnings = new List<string>();
        void Record(string message, string stack, LogType type)
        {
            if (type == LogType.Warning && message.StartsWith("Unhandled tag", StringComparison.Ordinal))
                warnings.Add(message);
        }
        Application.logMessageReceived += Record;
        try
        {
            player.Play(new TextAsset("#.track(source=Child).await\n: Main .LoOp(count=1)\n=== Child ===\n  : auxiliary"));
            Assert.AreEqual("Main", line.Line.Payload.Content);
            Assert.IsEmpty(warnings);
        }
        finally { Application.logMessageReceived -= Record; }
    }

    [Test]
    public void DurationAndHoldDoNotRestartOnLanguageRefresh()
    {
        player.Play(new TextAsset("@defaultLang: en\n: hello .wait(seconds=3).duration(seconds=2)\n  @zh: hi\n: next"));
        player.Advance();
        Assert.False(player.AwaitingAdvance);
        player.Tick(1);
        player.SetLanguages("zh", "en");
        Assert.AreEqual("hi", line.Line.Payload.Content);
        Assert.AreEqual(1, line.Refreshes);
        player.Tick(1);
        Assert.True(line.Hidden);
        Assert.False(player.AwaitingAdvance);
        player.Advance(); // still waiting at 2 seconds
        Assert.AreEqual("hi", line.Line.Payload.Content);
        player.Tick(1);
        player.Advance();
        Assert.AreEqual("next", line.Line.Payload.Content);
    }

    [Test]
    public void SectionLanguagesRevealOnlyWhenThePrimaryDisplayChanges()
    {
        player.primaryLanguage = "zh";
        player.Play(new TextAsset("-> Song\n=== Song ===\n  @defaultLang: en\n  @primaryLang: en\n  : Song .wait\n    @zh: 歌词\n    @ja: 歌詞"));
        var token = line.Line.Token;
        player.Tick(0.5f);
        player.SetLanguages("ja", "");
        Assert.AreEqual(LanguageRefreshChange.SecondaryOnly, line.Line.LanguageChange);
        Assert.AreEqual("歌詞", line.Line.Secondary.Content);
        Assert.False(line.Revealed);
        Assert.False(player.AwaitingAdvance);
        player.SetSectionLanguages("Song", "zh", null);
        Assert.AreEqual(LanguageRefreshChange.PrimaryChanged, line.Line.LanguageChange);
        Assert.AreEqual("歌词", line.Line.Payload.Content);
        Assert.True(line.Revealed);
        player.ClearSectionLanguages("Song");
        Assert.AreEqual("Song", line.Line.Payload.Content);
        Assert.AreEqual("歌詞", line.Line.Secondary.Content);
        Assert.AreEqual(token, line.Line.Token);
    }

    [Test]
    public void DurationContinuesAfterNaturalSessionCompletion()
    {
        int completed = 0;
        player.Completed += () => completed++;
        player.Play(new TextAsset(": last .duration(seconds=2)"));
        player.Advance();
        player.Tick(1);
        player.Advance();
        Assert.AreEqual(1, completed);
        Assert.False(line.Hidden);
        player.Tick(1);
        Assert.True(line.Hidden);
        Assert.AreEqual(1, completed);
    }
}
