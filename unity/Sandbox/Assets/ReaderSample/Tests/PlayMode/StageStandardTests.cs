#if UNITY_EDITOR
using System.Collections;
using System.Linq;
using Ktory.Unity;
using Ktory.Unity.Stage;
using NUnit.Framework;
using TMPro;
using UnityEditor;
using UnityEngine;
using UnityEngine.TestTools;
using UnityEngine.UI;

public sealed class StageStandardTests
{
    private GameObject root;
    private StageStandard stage;
    private KtoryPlayer player;

    [SetUp]
    public void Open()
    {
        var prefab = AssetDatabase.FindAssets("StageStandard t:Prefab", new[] { "Assets" })
            .Select(guid => AssetDatabase.LoadAssetAtPath<GameObject>(AssetDatabase.GUIDToAssetPath(guid)))
            .Single(p => p != null && p.GetComponent<StageStandard>() != null);
        root = Object.Instantiate(prefab);
        stage = root.GetComponent<StageStandard>();
        player = stage.Player;
        player.manualTick = true;
        player.playOnStart = false;
        Assert.NotNull(player.script);
    }

    [TearDown]
    public void Close()
    {
        if (player != null) player.Stop();
        if (root != null) Object.Destroy(root);
    }

    private void Click()
    {
        player.Tick(0);
        player.Advance();
    }

    [UnityTest]
    public IEnumerator FirstLight()
    {
        int count = 0;
        player.StageFrame += _ => count++;
        player.Play();
        Assert.AreEqual("summit", stage.State.bg.id);
        player.Tick(.3f);
        Assert.AreEqual(0, root.GetComponentsInChildren<RawImage>().Length);
        player.Tick(.3f);
        Assert.AreEqual(1, count);
        Assert.AreEqual("summit", root.GetComponentInChildren<RawImage>().texture.name);
        player.Tick(.11f);
        player.Tick(.31f);
        Assert.AreEqual("orbit", stage.State.portraits.left.id);
        Assert.IsTrue(root.GetComponentsInChildren<RawImage>().Any(i => i.texture.name == "orbit"));
        var song = root.GetComponentsInChildren<AudioSource>().Single(a => a.name == "bgm");
        Assert.IsTrue(song.loop);
        Assert.AreEqual(4, root.GetComponentsInChildren<AudioSource>().Length);
        yield return null;
        Click();
        Click();
        Assert.AreEqual("lit", stage.State.portraits.left.expression);
        Assert.IsTrue(root.GetComponentsInChildren<RawImage>().Any(i => i.texture.name == "orbit_lit"));
        var save = stage.SaveStage();
        var before = count;
        player.SetLanguages("zh", "ja");
        Assert.AreEqual(before, count);
        var text = root.GetComponentsInChildren<TMP_Text>().Single(t => t.name == "Text" && t.text.Contains("月亮"));
        Assert.IsTrue(text.font.HasCharacter('月', false, true));
        Assert.IsTrue(root.GetComponentsInChildren<TMP_Text>().Any(t => t.text.Contains("見て")));
        player.SetLanguages("en", "");
        Click();
        Click();
        player.Tick(1.25f);
        Assert.NotNull(player.CurrentSequencer.CurrentChoice);
        Assert.IsFalse(stage.State.hidden);
        Assert.AreEqual("comet", stage.State.cg.id);
        Assert.AreEqual(song, root.GetComponentsInChildren<AudioSource>().Single(a => a.name == "bgm"));
        var options = ((ButtonChoicePresenter)player.choicePresenter).container.GetComponentsInChildren<Button>();
        Assert.AreEqual(2, options.Length);
        options[1].onClick.Invoke();
        Assert.IsTrue(player.CurrentSequencer.CurrentPayload.Content.Contains("silver"));
        Assert.AreEqual(1, root.GetComponentsInChildren<Image>().Single(i => i.name == "Flash").color.a);
        before = count;
        stage.RestoreStage(save);
        Assert.AreEqual(before, count);
        Assert.AreEqual("lit", stage.State.portraits.left.expression);
        Assert.AreEqual(0, root.GetComponentsInChildren<Image>().Single(i => i.name == "Flash").color.a);
        player.Stop();
        Assert.IsNull(stage.State);
        yield return null;
        Assert.IsFalse(root.GetComponentsInChildren<AudioSource>().Any(a => a.isPlaying));
    }

    [Test]
    public void MissingAssetsAndReplay()
    {
        player.Play(new TextAsset("#.bg(unknown, 0).playBgm(night)\n: Ready .portrait(orbit).expression(no_such_expression, left)"));
        Assert.IsTrue(root.GetComponentsInChildren<TMP_Text>().Any(t => t.name == "Missing" && t.text == "unknown"));
        Assert.IsTrue(root.GetComponentsInChildren<RawImage>().Any(i => i.texture != null && i.texture.name == "orbit"));
        Click();
        Click();
        Assert.IsNull(stage.State);
        Assert.IsFalse(root.GetComponentsInChildren<AudioSource>().Any(a => a.isPlaying));
        root.GetComponentsInChildren<Button>().Single(b => b.name == "Replay").onClick.Invoke();
        Assert.AreEqual("Ready", player.CurrentSequencer.CurrentPayload.Content);
    }

    [Test]
    public void WipePanSlotsAndReducedMotion()
    {
        player.Play(new TextAsset("#.bg(summit, 1, transition=wipe, from=right).bgPan(left, 10)\n" +
            ": A .portrait(orbit, center, flip=true).expression(lit, center).tint(sepia, 0.4, 0)\n" +
            "#.portraitClear(center, 1).bgPan(none).wait(2)\n: B"));
        player.Tick(.5f);
        var bg = root.GetComponentInChildren<RawImage>();
        Assert.AreEqual(.5f, bg.rectTransform.anchorMin.x, .01f);
        player.Tick(.51f);
        player.Tick(.31f);
        var actor = root.GetComponentsInChildren<RawImage>().Single(i => i.texture.name == "orbit_lit");
        Assert.IsTrue(actor.uvRect.width < 0);
        Assert.AreEqual(.5f, actor.rectTransform.anchorMin.x, .01f);
        Click();
        Click();
        Assert.IsTrue(stage.State.pan.stopped);
        player.Tick(.5f);
        Assert.AreEqual(.5f, actor.color.a, .01f);
        player.Stop();
        stage.reduceMotion = true;
        player.Play(new TextAsset("#.bg(summit, 5, transition=black)\n: Now .shake().flash()"));
        Assert.AreEqual("Now", player.CurrentSequencer.CurrentPayload.Content);
        Assert.Zero(root.GetComponentsInChildren<Image>().Single(i => i.name == "Flash").color.a);
    }

    [Test]
    public void TimingAndSkip()
    {
        player.Play(new TextAsset("#.fadeOut(white, 1, coverUi=true).skippable(false).next(0.2)\n: held\n#.fadeIn(5)\n: skipped"));
        var cover = root.GetComponentsInChildren<Image>().Single(i => i.name == "CoverUI");
        player.Tick(.4f);
        Click();
        Assert.AreEqual(.4f, cover.color.a, .01f);
        player.Tick(.61f);
        Assert.AreEqual("held", player.CurrentSequencer.CurrentPayload.Content);
        Click();
        Click();
        Click();
        Assert.Zero(cover.color.a);
        Assert.AreEqual("skipped", player.CurrentSequencer.CurrentPayload.Content);
    }
}
#endif
