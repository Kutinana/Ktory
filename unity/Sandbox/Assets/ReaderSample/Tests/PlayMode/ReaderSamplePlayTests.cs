using System.Collections;
using System.Collections.Generic;
using System.Linq;
using Ktory.Core.Runtime;
using Ktory.Unity;
using Ktory.Unity.MinimalUI;
using NUnit.Framework;
using TMPro;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.SceneManagement;
using UnityEngine.TestTools;
using UnityEngine.UI;

public sealed class RecordingBgmHandler : BgmTagHandler
{
    public int Calls;
    public override void PlayBgm(string id, float volume, bool loop)
    {
        Calls++;
        // Exercise the real parsing/binding path without requiring hardware playback.
        source.clip = audioSet.Find(id);
        source.volume = volume; source.loop = loop;
    }
}

public sealed class ReaderSamplePlayTests
{
    private readonly List<Object> testAssets = new List<Object>();

    [TearDown]
    public void DestroyTestAssets()
    {
        foreach (var asset in testAssets) Object.Destroy(asset);
        testAssets.Clear();
    }

    private void BindTestPortraits(PortraitTagHandler handler)
    {
        var set = ScriptableObject.CreateInstance<KtoryPortraitSet>();
        testAssets.Add(set);
        foreach (var id in new[] { "hero", "guest" })
        {
            var sprite = Sprite.Create(Texture2D.whiteTexture, new Rect(0, 0, 1, 1), Vector2.zero);
            testAssets.Add(sprite);
            set.entries.Add(new KtoryPortraitSet.Entry { id = id, sprite = sprite });
        }
        handler.portraits = set;
    }

    private void BindTestAudio(BgmTagHandler handler)
    {
        var set = ScriptableObject.CreateInstance<KtoryAudioSet>();
        var clip = AudioClip.Create("theme", 44100, 1, 44100, false);
        testAssets.Add(set);
        testAssets.Add(clip);
        set.entries.Add(new KtoryAudioSet.Entry { id = "theme.mp3", clip = clip });
        handler.audioSet = set;
    }

    private static IEnumerator LoadManualSample()
    {
        // sceneLoaded runs before Start, so tests can control the first beat and clock tick.
        void DisableAutoStart(Scene scene, LoadSceneMode mode)
        {
            foreach (var go in scene.GetRootGameObjects())
            {
                var candidate = go.GetComponent<KtoryPlayer>();
                if (candidate != null) { candidate.playOnStart = false; candidate.manualTick = true; }
            }
        }
        SceneManager.sceneLoaded += DisableAutoStart;
        try { yield return SceneManager.LoadSceneAsync("ReaderSample"); }
        finally { SceneManager.sceneLoaded -= DisableAutoStart; }
    }

    [UnityTest]
    public IEnumerator BundledSamplePlaysOpeningAndShowsTheLocalizedPortraits()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var main = (TmpLinePresenter)player.mainLinePresenter;
        var portrait = player.GetComponent<PortraitTagHandler>();
        var original = player.GetComponent<BgmTagHandler>();
        var bgm = player.gameObject.AddComponent<RecordingBgmHandler>();
        bgm.source = original.source;
        bgm.audioSet = original.audioSet;
        player.tagHandlers = player.tagHandlers.Select(handler => handler == original ? bgm : handler).ToArray();
        main.method = TmpLinePresenter.Method.Instant;
        player.Play();

        Assert.AreEqual(1, bgm.Calls);
        Assert.IsNotNull(bgm.source.clip);
        Assert.AreSame(original.audioSet.Find("phosphorescence.mp3"), bgm.source.clip);
        Assert.AreEqual(0.6f, bgm.source.volume);
        Assert.True(bgm.source.loop);
        player.Tick(0);
        player.Tick(1.5f);
        Assert.IsEmpty(main.body.text);
        player.Tick(0.5f);
        StringAssert.StartsWith("七年前", main.body.text);
        StringAssert.StartsWith("Seven years ago", main.secondary.text);

        for (int i = 0; i < 64 && string.IsNullOrEmpty(main.speaker.text); i++)
        {
            player.Tick(0);
            player.Advance();
        }
        player.Tick(0.3f);
        Assert.AreEqual("薄明", main.speaker.text);
        Assert.AreSame(portrait.portraits.Find("hakumei"), portrait.left.sprite);
        Assert.True(portrait.left.enabled);
        Assert.False(portrait.right.enabled);

        player.Advance();
        player.Tick(0.3f);
        Assert.AreEqual("磷光", main.speaker.text);
        Assert.AreSame(portrait.portraits.Find("phos"), portrait.right.sprite);
        Assert.True(portrait.right.enabled);
        Assert.False(portrait.left.enabled);
        var token = player.CurrentSequencer.CurrentPresentationToken;
        player.SetLanguages("ja", "en");
        Assert.AreEqual(token, player.CurrentSequencer.CurrentPresentationToken);
        Assert.AreEqual("燐光", main.speaker.text);
        StringAssert.StartsWith("違うって", main.body.text);
        StringAssert.StartsWith("No, no.", main.secondary.text);
        Assert.AreEqual(1, bgm.Calls);
        player.Stop();
    }

    [UnityTest]
    public IEnumerator IndependentClockAndChoiceKeepLocalizedDisplays()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var end = player.GetComponent<StoryEndPanel>();
        var main = (TmpLinePresenter)player.mainLinePresenter;
        var captions = (TmpLinePresenter)player.trackPresenters[0].presenter;
        var choices = (ButtonChoicePresenter)player.choicePresenter;
        main.method = TmpLinePresenter.Method.Instant;
        var script = new TextAsset(@"@defaultLang: zh
@speaker guide: zh=""向导"" | ja=""案内役"" | en=""Guide""
#.clock(name=""cue"")
#.track(source=""Captions"", name=""captions"")
guide: 可以入场了。
  @ja: 入場できます。
  @en: You can come in now.
#choice
  * [入场]
    : 请进。
      @ja: どうぞ。
  * [等候]
    : 请稍等。
#.awaitTrack(name=""captions"")
=== Captions ===
  @defaultLang: en
  @primaryLang: en
  : Welcome. .at(value=2, clock=""cue"")
    @zh: 欢迎。
    @ja: ようこそ。
  : The show is starting. .at(value=5, clock=""cue"").duration(seconds=4)
    @zh: 演出即将开始。
    @ja: まもなく開演です。");
        testAssets.Add(script);
        player.Play(script);

        var clock = player.CurrentSequencer.GetClocks().Single();
        Assert.AreEqual("cue", clock.Name);
        Assert.IsNull(clock.SourceName);
        Assert.AreEqual("向导", main.speaker.text);
        Assert.AreEqual("可以入场了。", main.body.text);
        player.SetLanguages("zh", "en");
        var token = player.CurrentSequencer.CurrentPresentationToken;
        player.Tick(1.5f);
        Assert.IsEmpty(captions.body.text);
        player.Tick(0.5f);
        Assert.AreEqual("Welcome.", captions.body.text);
        Assert.AreEqual("欢迎。", captions.secondary.text);
        player.Tick(0.3f);
        Assert.AreEqual(0.5f, captions.group.alpha, 0.001f);
        player.SetLanguages("ja", "en");
        Assert.AreEqual(token, player.CurrentSequencer.CurrentPresentationToken);
        Assert.AreEqual("案内役", main.speaker.text);
        Assert.AreEqual("入場できます。", main.body.text);
        Assert.AreEqual("ようこそ。", captions.secondary.text);

        player.Advance();
        Assert.AreEqual(ExecutionStatus.AwaitingChoice, player.CurrentSequencer.Status);
        player.Tick(0);
        choices.container.GetComponentInChildren<Button>().onClick.Invoke();
        Assert.AreEqual("どうぞ。", main.body.text);
        player.Tick(0);
        player.Advance();
        Assert.AreEqual(ExecutionStatus.WaitingForTrack, player.CurrentSequencer.Status);
        player.Tick(2.7f);
        Assert.AreEqual("The show is starting.", captions.body.text);
        Assert.AreEqual("Welcome.", captions.outgoingBody.text);
        Assert.AreEqual(ExecutionStatus.Completed, player.CurrentSequencer.Status);
        Assert.True(player.HasPendingDisplayLifetime);
        player.Tick(0);
        player.Tick(3.9f);
        Assert.False(end.panel.gameObject.activeSelf);
        player.Tick(0.11f);
        Assert.False(player.HasPendingDisplayLifetime);
        player.Tick(0.61f);
        player.Tick(0.31f);
        Assert.True(end.panel.gameObject.activeSelf);
        player.Stop();

        // The imported TMP renderer must keep literal markup literal, including a closing
        // noparse tag inside the fence, alongside the surrounding Ktory rich text.
        main.method = TmpLinePresenter.Method.Typewriter;
        player.Play(new TextAsset(": <.b>bold</.b> '''<i>literal</i> </noparse>''' \\<b>escaped\\</b> .typeMethod(\"instant\")"));
        main.body.ForceMeshUpdate(true, true);
        Assert.AreEqual("bold <i>literal</i> </noparse> <b>escaped</b>", main.body.GetParsedText());
        Assert.AreEqual(int.MaxValue, main.body.maxVisibleCharacters);
        player.Stop();
    }

    [UnityTest]
    public IEnumerator StoryEndClearsTheStageAndRestartsOnlyFromTheButton()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var main = (TmpLinePresenter)player.mainLinePresenter;
        var end = player.GetComponent<StoryEndPanel>();
        var portrait = end.portraits;
        var bgm = player.gameObject.AddComponent<RecordingBgmHandler>();
        bgm.source = end.bgm.source;
        BindTestAudio(bgm);
        BindTestPortraits(portrait);
        player.tagHandlers = player.tagHandlers.Select(handler => handler == end.bgm ? bgm : handler).ToArray();
        end.bgm = bgm;
        main.method = TmpLinePresenter.Method.Instant;
        var script = new TextAsset("@defaultLang: ja\n" +
            ": First .portrait(hero, left) .playBgm(\"theme.mp3\", loop=true)\n" +
            ": Last .portrait(hero, left)");
        player.Play(script);
        Assert.False(end.panel.gameObject.activeSelf);
        Assert.AreEqual("First", main.body.text);
        player.Tick(0.31f);
        player.Advance();
        Assert.AreEqual("Last", main.body.text);
        player.Tick(0);
        player.Advance();
        Assert.AreEqual(ExecutionStatus.Completed, player.CurrentSequencer.Status);
        Assert.IsEmpty(main.body.text);
        Assert.AreEqual(0, main.group.alpha);
        Assert.True(portrait.left.enabled);
        Assert.False(end.panel.gameObject.activeSelf);
        player.Tick(0.12f);
        Assert.That(portrait.left.color.a, Is.GreaterThan(0).And.LessThan(1));
        Assert.False(end.panel.gameObject.activeSelf);
        player.Tick(0.15f);
        Assert.False(portrait.left.enabled);
        Assert.That(end.panel.alpha, Is.GreaterThan(0).And.LessThan(1));
        player.Tick(0.30f);
        Assert.True(end.panel.gameObject.activeSelf);
        Assert.AreEqual(1, end.panel.alpha);
        Assert.AreEqual("終演", end.title.text);
        Assert.AreEqual("最初から", end.restartLabel.text);
        Assert.That(bgm.source.volume, Is.GreaterThan(0).And.LessThan(0.8f));

        player.SetLanguages("zh-Hans", "en");
        player.Tick(0);
        Assert.AreEqual("演出结束", end.title.text);
        Assert.AreEqual("重新开始", end.restartLabel.text);
        Assert.AreSame(end.fonts.entries.Single(entry => entry.prefix == "zh").regular, end.title.font);
        Assert.IsEmpty(main.body.text);
        player.SetLanguages("fr", "");
        player.Tick(0);
        Assert.AreEqual("The End", end.title.text);
        Assert.AreEqual("Restart", end.restartLabel.text);
        Assert.AreSame(end.fonts.entries.Single(entry => entry.prefix == "").regular, end.title.font);
        player.Tick(0.94f);
        Assert.IsNull(bgm.source.clip);

        var finishedSession = player.CurrentSequencer.CurrentSessionId;
        var raycaster = player.GetComponent<GraphicRaycaster>();
        var click = player.GetComponentInChildren<AdvanceClickArea>();
        SendClick(raycaster, click.GetComponent<RectTransform>());
        player.Tick(0);
        player.Advance(); // The keyboard route also calls Advance().
        Assert.AreEqual(finishedSession, player.CurrentSequencer.CurrentSessionId);
        SendClick(raycaster, (RectTransform)end.restartButton.transform);
        Assert.False(end.panel.gameObject.activeSelf);
        Assert.AreNotEqual(finishedSession, player.CurrentSequencer.CurrentSessionId);
        Assert.AreEqual("First", main.body.text);
        Assert.AreSame(portrait.portraits.Find("hero"), portrait.left.sprite);
        Assert.AreEqual(2, bgm.Calls);
        Assert.AreEqual(0.8f, bgm.source.volume);

        player.Tick(0);
        player.Advance();
        player.Tick(0);
        player.Advance();
        player.Tick(0.6f);
        Assert.True(end.panel.gameObject.activeSelf);
        player.Play(new TextAsset(": Replacement"));
        Assert.False(end.panel.gameObject.activeSelf);
        Assert.AreEqual("Replacement", main.body.text);
        player.Tick(0);
        player.Advance();
        player.Tick(0.6f);
        Assert.True(end.panel.gameObject.activeSelf);
        LogAssert.Expect(LogType.Exception, new System.Text.RegularExpressions.Regex("ArgumentNullException"));
        player.Play((TextAsset)null);
        player.Tick(1);
        Assert.False(end.panel.gameObject.activeSelf);
        Object.Destroy(script);
    }

    [UnityTest]
    public IEnumerator StoryEndWaitsForFinalMainDisplayLifetime()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var main = (TmpLinePresenter)player.mainLinePresenter;
        var end = player.GetComponent<StoryEndPanel>();
        main.method = TmpLinePresenter.Method.Instant;
        var script = new TextAsset(": Last .duration(seconds=1)");
        player.Play(script);
        player.Tick(0);
        player.Advance();

        Assert.AreEqual(ExecutionStatus.Completed, player.CurrentSequencer.Status);
        Assert.True(player.HasPendingDisplayLifetime);
        Assert.AreEqual("Last", main.body.text);
        Assert.False(end.panel.gameObject.activeSelf);
        player.Tick(0.75f);
        Assert.AreEqual("Last", main.body.text);
        Assert.False(end.panel.gameObject.activeSelf);

        player.Tick(0.25f);
        Assert.False(player.HasPendingDisplayLifetime);
        Assert.IsEmpty(main.body.text);
        Assert.False(end.panel.gameObject.activeSelf);
        player.Tick(0.6f);
        Assert.True(end.panel.gameObject.activeSelf);
        Assert.AreEqual(1f, end.panel.alpha);
        player.Stop();
        Object.Destroy(script);
    }

    [UnityTest]
    public IEnumerator InlinePausesFollowVisibleCharactersAndFastForwardSkipsTheRest()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var main = (TmpLinePresenter)player.mainLinePresenter;
        main.charsPerSecond = 4;
        var script = new TextAsset(
            ": <.wait(0.5)><.b><color=red>AB<.wait(seconds=0.25)><.wait(0.25)><.i>CD</.i></color></.b><.wait(0)>!<.wait(0.5)> .skippable(false)\n" +
            ": <.wait(10)><.ruby(\"read\")><.s>Base</.s></.ruby>\n" +
            ": Follow-up");
        testAssets.Add(script);
        player.Play(script);
        Assert.AreEqual("ABCD!", main.body.GetParsedText());
        player.Tick(0.375f);
        Assert.AreEqual(0, main.body.maxVisibleCharacters);
        player.Tick(0.4375f);
        Assert.AreEqual(1, main.body.maxVisibleCharacters);
        player.Tick(0.5625f);
        Assert.AreEqual(2, main.body.maxVisibleCharacters);
        player.Tick(0.4375f);
        Assert.AreEqual(3, main.body.maxVisibleCharacters);
        player.Tick(0.5f);
        Assert.AreEqual(5, main.body.maxVisibleCharacters);
        player.Advance();
        Assert.False(player.AwaitingAdvance, "The locked trailing wait keeps the line active.");
        player.Tick(0.5f);
        Assert.True(player.AwaitingAdvance);
        player.Advance();
        Assert.AreEqual("Base(read)", main.body.GetParsedText());
        Assert.AreEqual(0, main.body.maxVisibleCharacters);
        var token = player.CurrentSequencer.CurrentPresentationToken;
        player.Tick(0);
        player.Advance();
        Assert.AreEqual(int.MaxValue, main.body.maxVisibleCharacters);
        Assert.AreEqual(token, player.CurrentSequencer.CurrentPresentationToken);
        player.Tick(0);
        player.Advance();
        Assert.AreEqual("Follow-up", main.body.text);
        player.Stop();
    }

    [UnityTest]
    public IEnumerator RaycastClicksAdvanceOrSubmitAndMenuFontsFollowLanguages()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var main = (TmpLinePresenter)player.mainLinePresenter;
        var click = player.GetComponentInChildren<AdvanceClickArea>();
        var raycaster = player.GetComponent<GraphicRaycaster>();
        var choices = (ButtonChoicePresenter)player.choicePresenter;
        var fonts = player.GetComponent<LanguageFonts>().entries;
        var jp = fonts.Single(entry => entry.prefix == "");
        var sc = fonts.Single(entry => entry.prefix == "zh");
        player.SetLanguages("ja", "zh");
        player.Play(new TextAsset("@defaultLang: ja\n: First\n#choice\n  * [@ja: 選ぶ] [@zh: 选择]\n    : Branch"));
        Assert.False(player.AwaitingAdvance);

        SendClick(raycaster, click.GetComponent<RectTransform>(), PointerEventData.InputButton.Right);
        Assert.AreEqual(0, main.body.maxVisibleCharacters);
        Assert.False(player.AwaitingAdvance);
        SendClick(raycaster, click.GetComponent<RectTransform>());
        Assert.True(player.AwaitingAdvance);
        player.Tick(0);
        SendClick(raycaster, click.GetComponent<RectTransform>());
        Assert.AreEqual(ExecutionStatus.AwaitingChoice, player.CurrentSequencer.Status);
        Assert.False(player.AwaitingAdvance);
        var menu = player.CurrentSequencer.CurrentPresentationToken;

        var button = choices.container.GetComponentInChildren<Button>();
        var labels = button.GetComponentsInChildren<TMP_Text>();
        Assert.AreSame(jp.regular, labels[0].font);
        Assert.AreSame(sc.regular, labels[1].font);
        player.SetLanguages("zh", "ja");
        Assert.AreEqual(menu, player.CurrentSequencer.CurrentPresentationToken);
        Assert.AreSame(sc.regular, labels[0].font);
        Assert.AreSame(jp.regular, labels[1].font);

        player.Tick(0);
        SendClick(raycaster, (RectTransform)button.transform);
        Assert.AreEqual("Branch", main.body.text);
        Assert.AreEqual(0, main.body.maxVisibleCharacters);
        Assert.False(player.AwaitingAdvance);
        Assert.False(button.gameObject.activeSelf);
        player.Stop();
    }

    private static void SendClick(GraphicRaycaster raycaster, RectTransform expectedTarget,
        PointerEventData.InputButton button = PointerEventData.InputButton.Left)
    {
        // Graphics get a raycast depth only once their canvas is drawn, and batchmode never draws
        // overlay canvases. Draw this canvas through an offscreen camera so the real raycaster runs.
        var canvas = raycaster.GetComponent<Canvas>();
        if (canvas.renderMode == RenderMode.ScreenSpaceOverlay)
        {
            var offscreen = new GameObject("Test raycast camera").AddComponent<Camera>();
            offscreen.targetTexture = new RenderTexture(1280, 720, 24);
            canvas.renderMode = RenderMode.ScreenSpaceCamera;
            canvas.worldCamera = offscreen;
            canvas.planeDistance = 10;
        }
        var camera = canvas.worldCamera;
        Canvas.ForceUpdateCanvases();
        camera.Render();
        var position = RectTransformUtility.WorldToScreenPoint(camera, expectedTarget.TransformPoint(expectedTarget.rect.center));
        var pointer = new PointerEventData(EventSystem.current)
        {
            position = position,
            button = button
        };
        var hits = new List<RaycastResult>();
        raycaster.Raycast(pointer, hits);
        Assert.IsNotEmpty(hits);
        Assert.AreEqual(expectedTarget.gameObject, hits[0].gameObject);
        Assert.AreEqual(expectedTarget.gameObject,
            ExecuteEvents.ExecuteHierarchy(hits[0].gameObject, pointer, ExecuteEvents.pointerClickHandler));
    }

    [UnityTest]
    public IEnumerator PortraitsPreserveUntaggedDirectivesAndRecomputeTaggedDirectivesAndText()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var portrait = player.GetComponent<PortraitTagHandler>();
        BindTestPortraits(portrait);
        ((TmpLinePresenter)player.mainLinePresenter).method = TmpLinePresenter.Method.Instant;
        portrait.defaultSlot = PortraitTagHandler.Slot.Right;
        var hero = portrait.portraits.Find("hero");
        var guest = portrait.portraits.Find("guest");

        player.Play(new TextAsset(": First .portrait(hero, left).portrait(guest, right)\n" +
            "#.setBgmVolume(1).wait(1)\n" +
            "#.portrait(id=hero).wait(1)\n" +
            "#.portrait(guest, left).portrait(none, right).wait(1)\n" +
            ": Both .portrait(hero, left).portrait(guest, right)\n" +
            ": Single .portrait(guest, right)\n" +
            ": .portrait(hero, left)\n" +
            ":"));

        player.Tick(0.3f);
        player.Advance();
        player.Tick(0.3f); // Untagged directive is still holding.
        Assert.AreSame(hero, portrait.left.sprite);
        Assert.AreSame(guest, portrait.right.sprite);
        player.Tick(0.71f); // The tagged directive uses defaultSlot (right).
        player.Tick(0.41f);
        Assert.IsNull(portrait.left.sprite);
        Assert.AreSame(hero, portrait.right.sprite);
        player.Tick(0.6f); // Next directive explicitly hides the right slot.
        player.Tick(0.3f);
        Assert.AreSame(guest, portrait.left.sprite);
        Assert.IsNull(portrait.right.sprite);
        player.Tick(0.71f);
        player.Tick(0.41f);
        Assert.AreSame(hero, portrait.left.sprite);
        Assert.AreSame(guest, portrait.right.sprite);
        player.Advance(); // Single
        player.Tick(0.3f);
        Assert.IsNull(portrait.left.sprite);
        Assert.AreSame(guest, portrait.right.sprite);
        player.Advance(); // Tagged empty input anchor
        player.Tick(0.3f);
        Assert.AreSame(hero, portrait.left.sprite);
        Assert.IsNull(portrait.right.sprite);
        player.Advance(); // Untagged empty input anchor
        player.Tick(0.3f);
        Assert.IsNull(portrait.left.sprite);
        Assert.IsNull(portrait.right.sprite);
        player.Stop();
    }

    [UnityTest]
    public IEnumerator InvalidArgumentsWarnOnceAndObsoleteNamesAreUnclaimed()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var original = player.GetComponent<BgmTagHandler>();
        var portrait = player.GetComponent<PortraitTagHandler>();
        var bgm = player.gameObject.AddComponent<RecordingBgmHandler>();
        bgm.source = original.source;
        BindTestAudio(bgm);
        BindTestPortraits(portrait);
        player.tagHandlers = new KtoryTagHandler[] { bgm, portrait };
        var main = (TmpLinePresenter)player.mainLinePresenter;
        main.method = TmpLinePresenter.Method.Instant;

        string[] expected =
        {
            "Unhandled tag .bgm at line 2.",
            "Unhandled tag .fadeBgm at line 2.",
            "Unhandled tag .char at line 2.",
            "Unhandled tag .portraitLeft at line 2.",
            ".playBgm at line 3: Unknown argument 'file'.",
            ".setBgmVolume at line 3: Expected a finite number for 'volume'.",
            ".pauseBgm at line 3: Too many positional arguments.",
            ".stopBgm at line 3: Unknown argument 'fade'.",
            ".portrait at line 3: Unknown argument 'slot'.",
            ".playBgm at line 4: Expected a finite number for 'volume'.",
            ".setBgmVolume at line 4: Too many positional arguments.",
            ".portrait at line 4: Expected 'side' to be left or right.",
            ".playBgm at line 5: Expected a non-empty 'track'.",
            ".portrait at line 5: Expected a non-empty 'id'."
        };
        var warnings = new List<string>();
        void Record(string message, string stack, LogType type)
        {
            if (type == LogType.Warning) warnings.Add(message);
        }
        Application.logMessageReceived += Record;
        try
        {
            player.Play(new TextAsset(": First .playBgm(\"theme.mp3\").portrait(hero, left)\n" +
                "#.bgm(\"theme.mp3\").fadeBgm(0).char(guest, right).portraitLeft(guest).wait(1)\n" +
                "#.playBgm(file=wrong).setBgmVolume(seconds=1).pauseBgm(1).stopBgm(fade=1).portrait(hero, slot=right).wait(1)\n" +
                "#.playBgm(\"theme.mp3\", volume=\"volume:0.5\").setBgmVolume(1, 0.5).portrait(left, hero).wait(1)\n" +
                "#.playBgm().portrait().wait(1)\n" +
                ": Finished"));
            player.Tick(0.3f);
            player.Advance();
            player.Tick(0.3f);
            Assert.AreSame(portrait.portraits.Find("hero"), portrait.left.sprite);
            Assert.IsNull(portrait.right.sprite);
            player.Tick(0.71f);
            player.Tick(1);
            player.Tick(1);
            player.Tick(1);
            CollectionAssert.AreEqual(expected, warnings);
            Assert.AreEqual(1, bgm.Calls);
            Assert.AreEqual(0.8f, bgm.source.volume);
            Assert.AreEqual("Finished", main.body.text);
        }
        finally
        {
            Application.logMessageReceived -= Record;
            player.Stop();
        }
    }

    [UnityTest]
    public IEnumerator BgmClockPreservesPausedPositionAndLosesItAfterFadeOut()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var bgm = player.GetComponent<BgmTagHandler>();
        var clock = player.GetComponent<AudioSourceClockSource>();
        var source = bgm.source;
        ((TmpLinePresenter)player.mainLinePresenter).method = TmpLinePresenter.Method.Instant;

        // Uncompressed in-memory audio gives the test a precise seek without relying on MP3 packets.
        var clip = AudioClip.Create("clock test", 441000, 1, 44100, false);
        var audioSet = ScriptableObject.CreateInstance<KtoryAudioSet>();
        audioSet.entries.Add(new KtoryAudioSet.Entry { id = "test", clip = clip });
        var original = bgm.audioSet;
        bgm.audioSet = audioSet;
        try
        {
            Assert.IsNull(clock.ReadPosition());
            player.Play(new TextAsset(": Start .playBgm(test)\n" +
                ": Pause .pauseBgm()\n" +
                ": Resume .playBgm(track=test, volume=0.25, loop=true)\n" +
                ": Default .playBgm(test)\n" +
                ": Stop .stopBgm(seconds=1)"));
            Assert.AreEqual(0.8f, source.volume);
            Assert.False(source.loop);

            yield return null;
            source.timeSamples = 88200;
            var beforePause = clock.ReadPosition();
            Assert.That(beforePause, Is.EqualTo(2).Within(0.1));
            player.Tick(0);
            player.Advance();
            Assert.False(source.isPlaying);
            var paused = clock.ReadPosition();
            Assert.That(paused, Is.EqualTo(beforePause.Value).Within(0.1));
            yield return null;
            Assert.AreEqual(paused, clock.ReadPosition());

            player.Tick(0);
            player.Advance();
            Assert.True(source.isPlaying);
            Assert.That(clock.ReadPosition(), Is.EqualTo(paused.Value).Within(0.1));
            Assert.AreEqual(0.25f, source.volume);
            Assert.True(source.loop);
            player.Tick(0);
            player.Advance();
            Assert.AreEqual(0.8f, source.volume);
            Assert.False(source.loop);
            Assert.That(clock.ReadPosition(), Is.EqualTo(paused.Value).Within(0.1));

            player.Tick(0);
            player.Advance();
            player.Tick(0.5f);
            Assert.AreEqual(0.4f, source.volume, 0.001f);
            Assert.NotNull(clock.ReadPosition());
            player.Tick(0.5f);
            Assert.IsNull(source.clip);
            Assert.IsNull(clock.ReadPosition());
        }
        finally
        {
            player.Stop();
            bgm.audioSet = original;
            Object.Destroy(clip);
            Object.Destroy(audioSet);
        }
    }

    [UnityTest]
    public IEnumerator PortraitSwapUsesOneTransitionAndStopClearsItImmediately()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        var portrait = player.GetComponent<PortraitTagHandler>();
        BindTestPortraits(portrait);
        var main = (TmpLinePresenter)player.mainLinePresenter;
        main.method = TmpLinePresenter.Method.Instant;
        player.Play(new TextAsset(": First .portrait(hero, left)\n: Swap .portrait(guest, left)\n: Hide"));
        player.Tick(0.3f);
        player.Advance();
        player.Tick(0.1f);
        Assert.AreSame(portrait.portraits.Find("hero"), portrait.left.sprite);
        Assert.That(portrait.left.color.a, Is.GreaterThan(0).And.LessThan(1));
        player.Tick(0.06f);
        Assert.AreSame(portrait.portraits.Find("guest"), portrait.left.sprite);
        Assert.That(portrait.left.color.a, Is.GreaterThan(0).And.LessThan(1));
        player.Tick(0.24f);
        Assert.AreEqual(1, portrait.left.color.a, 0.001f);
        player.Advance();
        player.Tick(0.1f);
        Assert.That(portrait.left.color.a, Is.GreaterThan(0).And.LessThan(1));
        player.Stop();
        Assert.AreEqual(0, portrait.left.color.a);
        Assert.False(portrait.left.enabled);
        Assert.IsNull(portrait.left.sprite);
    }
}
