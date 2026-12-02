using System.Collections;
using System.Linq;
using Ktory.Core.Runtime;
using Ktory.Unity;
using Ktory.Unity.MinimalUI;
using NUnit.Framework;
using UnityEngine;
using UnityEngine.SceneManagement;
using UnityEngine.TestTools;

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
    [UnityTest]
    public IEnumerator SampleRunsWithIndependentClockAndLocalizedDisplays()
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
        var player = Object.FindAnyObjectByType<KtoryPlayer>();
        player.manualTick = true;
        player.primaryLanguage = "";
        player.secondaryLanguage = "";
        var portrait = player.GetComponent<PortraitTagHandler>();
        var original = player.GetComponent<BgmTagHandler>();
        var bgm = player.gameObject.AddComponent<RecordingBgmHandler>();
        bgm.source = original.source; bgm.audioSet = original.audioSet;
        var clock = player.gameObject.AddComponent<FakeMusicClock>();
        player.tagHandlers = new KtoryTagHandler[] { portrait, bgm };
        player.clockSources = new KtoryClockSource[] { clock };
        var main = (TmpLinePresenter)player.mainLinePresenter;
        var lyrics = (TmpLinePresenter)player.trackPresenters[0].presenter;
        main.method = TmpLinePresenter.Method.Typewriter;
        main.charsPerSecond = 1;
        player.Play();
        Assert.AreEqual(1, bgm.Calls);
        Assert.AreEqual("Scarborough Fair.mp3", bgm.Track);
        Assert.AreEqual(0.5f, bgm.source.volume);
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
        Assert.False(portrait.right.enabled);

        var first = player.CurrentSequencer.CurrentPresentationToken;
        player.Advance();
        Assert.AreEqual(int.MaxValue, main.body.maxVisibleCharacters);
        player.Advance();
        Assert.AreEqual(first, player.CurrentSequencer.CurrentPresentationToken);
        player.Tick(0);
        player.Advance(); // second line
        player.Tick(0);
        player.Advance(); // reveal second
        player.Tick(0);
        player.Advance(); // third, William
        Assert.AreEqual("ヴィレム", main.speaker.text);
        Assert.False(portrait.left.enabled);
        Assert.True(portrait.right.enabled);
        Assert.AreEqual(portrait.portraits.Find("william"), portrait.right.sprite);
        var third = player.CurrentSequencer.CurrentPresentationToken;

        player.SetLanguages("zh", "en");
        Assert.AreEqual(third, player.CurrentSequencer.CurrentPresentationToken);
        Assert.AreEqual("威廉", main.speaker.text);
        Assert.AreEqual("我曾许下誓言，与她携手同行", main.body.text);
        Assert.AreEqual("We vowed to be together forever.", main.secondary.text);
        Assert.AreEqual(int.MaxValue, main.body.maxVisibleCharacters);
        Assert.AreEqual(1, bgm.Calls);
        Assert.True(portrait.right.enabled);

        clock.Position = 8; player.Tick(0);
        Assert.AreEqual("你要去斯卡伯勒集市吗？", lyrics.body.text);
        Assert.AreEqual("Are you going to Scarborough Fair?", lyrics.secondary.text);
        Assert.AreEqual(third, player.CurrentSequencer.CurrentPresentationToken);
        clock.Position = 16; player.Tick(0);
        Assert.AreEqual("欧芹、鼠尾草、迷迭香与百里香。", lyrics.body.text);
        Assert.AreEqual(third, player.CurrentSequencer.CurrentPresentationToken);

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
        clock.Position = 24; player.Tick(0);
        Assert.AreEqual("Remember me to one who lives there.", lyrics.secondary.text);
        clock.Position = 32; player.Tick(0);
        Assert.AreEqual("She once was a true love of mine.", lyrics.secondary.text);
        Assert.AreEqual(ExecutionStatus.Completed, player.CurrentSequencer.Status);
        Assert.AreEqual(1, completed);
        Assert.AreEqual(1f, lyrics.group.alpha);
        player.Tick(7.9f);
        Assert.AreEqual(1f, lyrics.group.alpha);
        player.Tick(0.11f);
        Assert.AreEqual(0f, lyrics.group.alpha);
        Assert.AreEqual(1, bgm.Calls);
        player.Stop();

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
}
