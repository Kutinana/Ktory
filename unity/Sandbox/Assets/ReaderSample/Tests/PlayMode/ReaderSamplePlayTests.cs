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

public sealed class FakeMusicClock : KtoryClockSource
{
    public double? Position;
    public override string SourceName => "music.position";
    public override double? ReadPosition() => Position;
}

public sealed class RecordingBgmHandler : BgmTagHandler
{
    public int Calls;
    public string Track;
    public override void PlayBgm(string id, float volume, bool loop)
    {
        Calls++; Track = id;
        // Exercise the real parsing/binding path without requiring hardware playback.
        source.clip = audioSet.Find(id);
        source.volume = volume; source.loop = loop;
    }
}

public sealed class ReaderSamplePlayTests
{
    private static IEnumerator LoadManualSample()
    {
        // sceneLoaded runs before Start, so even the first beat uses the fake media source.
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
    public IEnumerator SampleRunsWithIndependentClockAndLocalizedDisplays()
    {
        yield return LoadManualSample();
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        player.manualTick = true;
        player.primaryLanguage = "";
        player.secondaryLanguage = "";
        var portrait = player.GetComponent<PortraitTagHandler>();
        var end = player.GetComponent<StoryEndPanel>();
        var original = end.bgm;
        var bgm = player.gameObject.AddComponent<RecordingBgmHandler>();
        bgm.source = original.source; bgm.audioSet = original.audioSet;
        end.bgm = bgm;
        var clock = player.gameObject.AddComponent<FakeMusicClock>();
        player.tagHandlers = new KtoryTagHandler[] { portrait, bgm, end };
        player.clockSources = new KtoryClockSource[] { clock };
        var main = (TmpLinePresenter)player.mainLinePresenter;
        var lyrics = (TmpLinePresenter)player.trackPresenters[0].presenter;
        var fonts = player.GetComponent<LanguageFonts>().entries;
        var jp = fonts.Single(entry => entry.prefix == "");
        var sc = fonts.Single(entry => entry.prefix == "zh");
        var leftRest = portrait.left.rectTransform.anchoredPosition;
        main.method = TmpLinePresenter.Method.Typewriter;
        main.charsPerSecond = 1;
        player.Play();
        Assert.AreEqual(1, bgm.Calls);
        Assert.AreEqual("Scarborough Fair.mp3", bgm.Track);
        Assert.AreEqual(0.5f, bgm.source.volume); // The bundled script explicitly requests 0.5.
        Assert.False(bgm.source.loop);
        Assert.NotNull(bgm.source.clip);
        Assert.AreEqual("music.position", player.CurrentSequencer.GetClocks().Single().SourceName);
        Assert.AreEqual(1, player.CurrentSequencer.GetPendingClockGates().Count);
        Assert.AreEqual("", main.body.text);
        player.Tick(4.9f);
        Assert.AreEqual("", main.body.text);
        player.Tick(0.11f);
        Assert.AreEqual("「いつまでも一緒にいるよ」と誓った", main.body.text);
        Assert.AreEqual("クトリ", main.speaker.text);
        Assert.AreEqual(portrait.portraits.Find("kutori"), portrait.left.sprite);
        Assert.True(portrait.left.enabled);
        Assert.AreEqual(0, portrait.left.color.a);
        Assert.AreEqual(leftRest.y - 16, portrait.left.rectTransform.anchoredPosition.y, 0.001f);
        Assert.False(portrait.right.enabled);
        Assert.AreSame(jp.semiBold, main.speaker.font);
        Assert.AreSame(jp.regular, main.body.font);
        player.Tick(0.1f);
        Assert.That(portrait.left.color.a, Is.GreaterThan(0).And.LessThan(1));
        Assert.That(portrait.left.rectTransform.anchoredPosition.y, Is.GreaterThan(leftRest.y - 16).And.LessThan(leftRest.y));
        player.Tick(0.21f);
        Assert.AreEqual(1, portrait.left.color.a, 0.001f);
        Assert.AreEqual(leftRest, portrait.left.rectTransform.anchoredPosition);

        var first = player.CurrentSequencer.CurrentPresentationToken;
        player.Advance();
        Assert.AreEqual(int.MaxValue, main.body.maxVisibleCharacters);
        player.Advance();
        Assert.AreEqual(first, player.CurrentSequencer.CurrentPresentationToken);
        player.Tick(0);
        player.Advance(); // second line
        Assert.AreEqual(1, portrait.left.color.a, 0.001f);
        Assert.AreEqual(leftRest, portrait.left.rectTransform.anchoredPosition);
        player.Tick(0);
        player.Advance(); // reveal second
        player.Tick(0);
        player.Advance(); // third, William
        Assert.AreEqual("ヴィレム", main.speaker.text);
        Assert.True(portrait.left.enabled);
        Assert.True(portrait.right.enabled);
        Assert.AreEqual(portrait.portraits.Find("william"), portrait.right.sprite);
        player.Tick(0.1f);
        Assert.That(portrait.left.color.a, Is.GreaterThan(0).And.LessThan(1));
        player.Tick(0.21f);
        Assert.AreEqual(0, portrait.left.color.a);
        Assert.False(portrait.left.enabled);
        Assert.AreEqual(leftRest, portrait.left.rectTransform.anchoredPosition);
        Assert.AreEqual(1, portrait.right.color.a, 0.001f);
        var third = player.CurrentSequencer.CurrentPresentationToken;

        player.SetLanguages("zh", "en");
        Assert.AreEqual(third, player.CurrentSequencer.CurrentPresentationToken);
        Assert.AreEqual("威廉", main.speaker.text);
        Assert.AreEqual("我曾许下誓言，与她携手同行", main.body.text);
        Assert.AreEqual("We vowed to be together forever.", main.secondary.text);
        Assert.AreSame(sc.semiBold, main.speaker.font);
        Assert.AreSame(sc.regular, main.body.font);
        Assert.AreSame(jp.regular, main.secondary.font);
        Assert.AreEqual(int.MaxValue, main.body.maxVisibleCharacters);
        Assert.AreEqual(1, bgm.Calls);
        Assert.True(portrait.right.enabled);

        clock.Position = 14.86; player.Tick(0);
        Assert.IsEmpty(lyrics.body.text);
        clock.Position = 14.87; player.Tick(0);
        Assert.AreEqual("Are you going to Scarborough Fair?", lyrics.body.text);
        Assert.AreEqual("你要去斯卡伯勒集市吗？", lyrics.secondary.text);
        Assert.AreSame(jp.regular, lyrics.body.font);
        Assert.AreSame(sc.regular, lyrics.secondary.font);
        Assert.AreEqual(third, player.CurrentSequencer.CurrentPresentationToken);
        Assert.AreEqual(int.MaxValue, lyrics.body.maxVisibleCharacters);
        Assert.AreEqual(int.MaxValue, lyrics.secondary.maxVisibleCharacters);
        Assert.AreEqual(0, lyrics.group.alpha);
        player.Tick(0.3f);
        Assert.AreEqual(0.5f, lyrics.group.alpha, 0.001f);
        player.Tick(0.3f);
        Assert.AreEqual(1, lyrics.group.alpha, 0.001f);
        player.SetLanguages("ja", "zh");
        Assert.AreSame(jp.semiBold, main.speaker.font);
        Assert.AreSame(sc.regular, main.secondary.font);
        Assert.AreEqual("Are you going to Scarborough Fair?", lyrics.body.text);
        Assert.AreEqual("スカボローの市へ行くのですか？", lyrics.secondary.text);
        Assert.AreSame(jp.regular, lyrics.body.font);
        Assert.AreSame(jp.regular, lyrics.secondary.font);
        Assert.AreSame(jp.regular.atlasTexture, lyrics.body.fontSharedMaterial.mainTexture);
        Assert.AreSame(jp.regular.atlasTexture, lyrics.secondary.fontSharedMaterial.mainTexture);
        Assert.AreEqual(1, lyrics.group.alpha, 0.001f);
        player.SetLanguages("zh", "en");

        clock.Position = 22.31; player.Tick(0);
        Assert.AreEqual("Parsley, sage, rosemary and thyme.", lyrics.body.text);
        Assert.AreEqual("欧芹、鼠尾草、迷迭香与百里香。", lyrics.secondary.text);
        Assert.AreEqual(third, player.CurrentSequencer.CurrentPresentationToken);
        Assert.AreEqual("Are you going to Scarborough Fair?", lyrics.outgoingBody.text);
        Assert.AreEqual("你要去斯卡伯勒集市吗？", lyrics.outgoingSecondary.text);
        Assert.AreSame(jp.regular.atlasTexture, lyrics.outgoingBody.fontSharedMaterial.mainTexture);
        Assert.AreSame(sc.regular.atlasTexture, lyrics.outgoingSecondary.fontSharedMaterial.mainTexture);
        Assert.AreEqual(1, lyrics.outgoingGroup.alpha, 0.001f);
        player.Tick(0.3f);
        Assert.AreEqual(0.5f, lyrics.outgoingGroup.alpha, 0.001f);
        Assert.AreEqual(0.5f, lyrics.group.alpha, 0.001f);

        // Run the rest of the actual sample to its awaitTrack, then finish the lyrics.
        main.method = TmpLinePresenter.Method.Instant;
        int completed = 0;
        player.Completed += () => completed++;
        int advanced = 0;
        while (player.CurrentSequencer.Status == ExecutionStatus.SuspendedAtBeat && advanced++ < 30)
        {
            player.Tick(0);
            player.Advance();
        }
        Assert.AreEqual(ExecutionStatus.WaitingForTrack, player.CurrentSequencer.Status);
        player.Tick(1.5f);
        Assert.AreEqual(1f, bgm.source.volume, 0.001f);
        clock.Position = 29.77; player.Tick(0);
        Assert.AreEqual("Remember me to one who lives there.", lyrics.body.text);
        clock.Position = 37.31; player.Tick(0);
        Assert.AreEqual("He once was a true love of mine.", lyrics.body.text);
        Assert.AreEqual(ExecutionStatus.WaitingForTrack, player.CurrentSequencer.Status);
        Assert.AreEqual(0, completed);
        Assert.AreEqual(0f, lyrics.group.alpha);
        player.Tick(7.13f);
        Assert.AreEqual(1f, lyrics.group.alpha);
        player.Tick(0.02f);
        Assert.AreEqual(1f, lyrics.group.alpha); // duration starts the visual exit at the cue boundary
        player.Tick(0.3f);
        Assert.AreEqual(0.5f, lyrics.group.alpha, 0.001f);
        player.Tick(0.3f);
        Assert.AreEqual(0f, lyrics.group.alpha);

        var remainingCues = new (double Position, string Text)[]
        {
            (47.33, "Tell him to make me a cambric shirt,"),
            (54.8, "Parsley, sage, rosemary and thyme."),
            (64, "Without no seams nor needlework."),
            (71.35, "Then he'll be a true love of mine."),
            (107.38, "Tell him to find me an acre of land,"),
            (114.85, "Parsley, sage, rosemary and thyme."),
            (122.34, "Between the salt water and the sea strand."),
            (129.75, "Then he'll be a true love of mine."),
            (138.39, "Are you going to Scarborough Fair?")
        };
        foreach (var cue in remainingCues)
        {
            clock.Position = cue.Position - 0.01;
            player.Tick(0);
            Assert.AreEqual(ExecutionStatus.WaitingForTrack, player.CurrentSequencer.Status);
            Assert.AreNotEqual(cue.Text, lyrics.body.text);
            clock.Position = cue.Position;
            player.Tick(0);
            Assert.AreEqual(cue.Text, lyrics.body.text);
        }
        Assert.AreEqual(ExecutionStatus.Completed, player.CurrentSequencer.Status);
        Assert.AreEqual(1, completed);
        Assert.AreEqual(1, bgm.Calls);
        Assert.True(player.HasPendingDisplayLifetime);
        Assert.False(end.panel.gameObject.activeSelf);
        Assert.True(portrait.left.enabled);
        Assert.AreEqual(1f, portrait.left.color.a, 0.001f);
        var playingClip = bgm.source.clip;
        Assert.NotNull(playingClip);
        Assert.AreEqual(1f, bgm.source.volume, 0.001f);

        player.Tick(12.99f);
        Assert.AreEqual(ExecutionStatus.Completed, player.CurrentSequencer.Status);
        Assert.AreEqual(1, completed);
        Assert.True(player.HasPendingDisplayLifetime);
        Assert.AreEqual("Are you going to Scarborough Fair?", lyrics.body.text);
        Assert.AreEqual("你要去斯卡伯勒集市吗？", lyrics.secondary.text);
        Assert.AreEqual(1f, lyrics.group.alpha, 0.001f);
        Assert.True(portrait.left.enabled);
        Assert.AreEqual(1f, portrait.left.color.a, 0.001f);
        Assert.AreSame(playingClip, bgm.source.clip);
        Assert.AreEqual(1f, bgm.source.volume, 0.001f);
        Assert.False(end.panel.gameObject.activeSelf);

        player.Tick(0.02f);
        Assert.False(player.HasPendingDisplayLifetime);
        Assert.AreEqual(1f, lyrics.group.alpha, 0.001f);
        player.Tick(0.3f);
        Assert.AreEqual(0.5f, lyrics.group.alpha, 0.001f);
        Assert.False(end.panel.gameObject.activeSelf);
        Assert.False(portrait.left.enabled);
        Assert.That(bgm.source.volume, Is.GreaterThan(0).And.LessThan(1));
        player.Tick(0.31f);
        Assert.AreEqual(0f, lyrics.group.alpha);
        Assert.IsEmpty(lyrics.secondary.text);
        player.Tick(0.3f);
        Assert.True(end.panel.gameObject.activeSelf);
        Assert.AreEqual(1, end.panel.alpha);
        Assert.AreEqual(1, completed);
        player.Stop();
        Assert.IsEmpty(lyrics.body.text);
        Assert.IsEmpty(lyrics.outgoingBody.text);
        Assert.AreEqual(0, lyrics.outgoingGroup.alpha);

        // The imported TMP renderer must keep literal markup literal, including a closing
        // noparse tag inside the fence; ordinary Markdown formatting still remains rich text.
        player.tagHandlers = new KtoryTagHandler[] { portrait, bgm, player.GetComponent<TypeMethodTagHandler>() };
        main.method = TmpLinePresenter.Method.Typewriter;
        player.Play(new TextAsset(": **bold** '''<i>literal</i> </noparse>''' .typeMethod(\"instant\")"));
        main.body.ForceMeshUpdate(true, true);
        Assert.AreEqual("bold <i>literal</i> </noparse>", main.body.GetParsedText());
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
        bgm.audioSet = end.bgm.audioSet;
        player.tagHandlers = player.tagHandlers.Select(handler => handler == end.bgm ? bgm : handler).ToArray();
        end.bgm = bgm;
        main.method = TmpLinePresenter.Method.Instant;
        var script = new TextAsset("@defaultLang: ja\n" +
            ": First .portrait(kutori, left) .playBgm(\"Scarborough Fair.mp3\", loop=true)\n" +
            ": Last .portrait(kutori, left)");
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
        Assert.AreSame(portrait.portraits.Find("kutori"), portrait.left.sprite);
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
        player.Play(null);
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
        ((TmpLinePresenter)player.mainLinePresenter).method = TmpLinePresenter.Method.Instant;
        portrait.defaultSlot = PortraitTagHandler.Slot.Right;
        var kutori = portrait.portraits.Find("kutori");
        var william = portrait.portraits.Find("william");

        player.Play(new TextAsset(": First .portrait(kutori, left).portrait(william, right)\n" +
            "#.setBgmVolume(1).wait(1)\n" +
            "#.portrait(id=kutori).wait(1)\n" +
            "#.portrait(william, left).portrait(none, right).wait(1)\n" +
            ": Both .portrait(kutori, left).portrait(william, right)\n" +
            ": Single .portrait(william, right)\n" +
            ": .portrait(kutori, left)\n" +
            ":"));

        player.Tick(0.3f);
        player.Advance();
        player.Tick(0.3f); // Untagged directive is still holding.
        Assert.AreSame(kutori, portrait.left.sprite);
        Assert.AreSame(william, portrait.right.sprite);
        player.Tick(0.71f); // The tagged directive uses defaultSlot (right).
        player.Tick(0.41f);
        Assert.IsNull(portrait.left.sprite);
        Assert.AreSame(kutori, portrait.right.sprite);
        player.Tick(0.6f); // Next directive explicitly hides the right slot.
        player.Tick(0.3f);
        Assert.AreSame(william, portrait.left.sprite);
        Assert.IsNull(portrait.right.sprite);
        player.Tick(0.71f);
        player.Tick(0.41f);
        Assert.AreSame(kutori, portrait.left.sprite);
        Assert.AreSame(william, portrait.right.sprite);
        player.Advance(); // Single
        player.Tick(0.3f);
        Assert.IsNull(portrait.left.sprite);
        Assert.AreSame(william, portrait.right.sprite);
        player.Advance(); // Tagged empty input anchor
        player.Tick(0.3f);
        Assert.AreSame(kutori, portrait.left.sprite);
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
        bgm.audioSet = original.audioSet;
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
            player.Play(new TextAsset(": First .playBgm(\"Scarborough Fair.mp3\").portrait(kutori, left)\n" +
                "#.bgm(\"Scarborough Fair.mp3\").fadeBgm(0).char(william, right).portraitLeft(william).wait(1)\n" +
                "#.playBgm(file=wrong).setBgmVolume(seconds=1).pauseBgm(1).stopBgm(fade=1).portrait(kutori, slot=right).wait(1)\n" +
                "#.playBgm(\"Scarborough Fair.mp3\", volume=\"volume:0.5\").setBgmVolume(1, 0.5).portrait(left, kutori).wait(1)\n" +
                "#.playBgm().portrait().wait(1)\n" +
                ": Finished"));
            player.Tick(0.3f);
            player.Advance();
            player.Tick(0.3f);
            Assert.AreSame(portrait.portraits.Find("kutori"), portrait.left.sprite);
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
        var main = (TmpLinePresenter)player.mainLinePresenter;
        main.method = TmpLinePresenter.Method.Instant;
        player.Play(new TextAsset(": First .portrait(kutori, left)\n: Swap .portrait(william, left)\n: Hide"));
        player.Tick(0.3f);
        player.Advance();
        player.Tick(0.1f);
        Assert.AreSame(portrait.portraits.Find("kutori"), portrait.left.sprite);
        Assert.That(portrait.left.color.a, Is.GreaterThan(0).And.LessThan(1));
        player.Tick(0.06f);
        Assert.AreSame(portrait.portraits.Find("william"), portrait.left.sprite);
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
