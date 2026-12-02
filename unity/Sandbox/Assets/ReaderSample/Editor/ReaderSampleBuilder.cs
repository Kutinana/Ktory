using System;
using System.Collections.Generic;
using System.Linq;
using Ktory.Unity;
using Ktory.Unity.MinimalUI;
using TMPro;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.UI;

public static class ReaderSampleBuilder
{
    public const string Generated = "Assets/ReaderSample/Generated";
    public const string ScenePath = Generated + "/ReaderSample.unity";

    public static void Build() => BuildAndVerify(false);

    public static void BuildForTests() => BuildAndVerify(true);

    public static void OpenSample() => EditorSceneManager.OpenScene(ScenePath, OpenSceneMode.Single);

    private static void BuildAndVerify(bool forTests)
    {
        try
        {
            BuildScene();
            // Existing package DebuggingTests enter Play Mode from Edit Mode and expect
            // an empty registry. Never auto-start the demo alongside those test hosts.
            if (forTests)
            {
                var boot = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
                if (!EditorSceneManager.SaveScene(boot, Generated + "/ReaderTestsBoot.unity"))
                    throw new InvalidOperationException("Cannot save the empty test bootstrap scene.");
            }
            Debug.Log("Ktory ReaderSample generated and verified.");
        }
        catch (Exception exception)
        {
            Debug.LogException(exception);
            EditorApplication.Exit(1);
        }
    }

    private static T Load<T>(string path) where T : UnityEngine.Object
    {
        var asset = AssetDatabase.LoadAssetAtPath<T>(path);
        if (asset == null) throw new InvalidOperationException($"Missing {typeof(T).Name} at {path}");
        return asset;
    }

    private static void ImportTmpResources()
    {
        // TMP Essential Resources are committed under Assets/TextMesh Pro (Unity cannot import them reliably in batch mode).
        if (Resources.Load<TMP_Settings>("TMP Settings") == null)
            throw new InvalidOperationException("TMP Essential Resources are missing; restore Assets/TextMesh Pro from the repository.");
    }

    private static TMP_FontAsset MakeFont(string name)
    {
        string output = $"{Generated}/{name}.asset";
        var font = Load<Font>($"{Generated}/{name}.ttf");
        var existing = AssetDatabase.LoadAssetAtPath<TMP_FontAsset>(output);
        if (existing != null) return existing;
        var asset = TMP_FontAsset.CreateFontAsset(font);
        if (asset == null) throw new InvalidOperationException($"Could not create TMP font for {name}.");
        AssetDatabase.CreateAsset(asset, output);
        asset.material.name = "Font Material";
        AssetDatabase.AddObjectToAsset(asset.material, asset);
        foreach (var texture in asset.atlasTextures)
        {
            texture.name = "Font Atlas";
            AssetDatabase.AddObjectToAsset(texture, asset);
        }
        return asset;
    }

    private static void SetFallbacks(TMP_FontAsset first, TMP_FontAsset second)
    {
        first.fallbackFontAssetTable = new List<TMP_FontAsset> { second };
        second.fallbackFontAssetTable = new List<TMP_FontAsset> { first };
        EditorUtility.SetDirty(first);
        EditorUtility.SetDirty(second);
    }

    private static void BindFonts(GameObject root, TmpLinePresenter main)
    {
        var jp = new LanguageFonts.Entry
        {
            regular = MakeFont("NotoSerifJP-Regular"),
            semiBold = MakeFont("NotoSerifJP-SemiBold")
        };
        var sc = new LanguageFonts.Entry
        {
            prefix = "zh",
            regular = MakeFont("NotoSerifSC-Regular"),
            semiBold = MakeFont("NotoSerifSC-SemiBold")
        };
        SetFallbacks(jp.regular, sc.regular);
        SetFallbacks(jp.semiBold, sc.semiBold);
        var mapping = root.GetComponent<LanguageFonts>();
        mapping.entries = new[] { sc, jp };
        PrefabUtility.RecordPrefabInstancePropertyModifications(mapping);
        foreach (var text in root.GetComponentsInChildren<TMP_Text>(true))
        {
            text.font = text == main.speaker ? jp.semiBold : jp.regular;
            PrefabUtility.RecordPrefabInstancePropertyModifications(text);
        }
    }

    private static void BuildScene()
    {
        ImportTmpResources();
        foreach (string id in new[] { "kutori", "william" })
        {
            string path = $"Assets/ReaderSample/Portraits/{id}.png";
            var importer = (TextureImporter)AssetImporter.GetAtPath(path);
            if (importer.textureType != TextureImporterType.Sprite)
            {
                importer.textureType = TextureImporterType.Sprite;
                importer.spriteImportMode = SpriteImportMode.Single;
                importer.SaveAndReimport();
            }
        }
        var portraits = ScriptableObject.CreateInstance<KtoryPortraitSet>();
        foreach (string id in new[] { "kutori", "william" })
            portraits.entries.Add(new KtoryPortraitSet.Entry { id = id, sprite = Load<Sprite>($"Assets/ReaderSample/Portraits/{id}.png") });
        var audio = ScriptableObject.CreateInstance<KtoryAudioSet>();
        audio.entries.Add(new KtoryAudioSet.Entry { id = "Scarborough Fair.mp3", clip = Load<AudioClip>(Generated + "/Scarborough Fair.mp3") });
        // Replace only generated bindings; the original media and package sample remain untouched.
        AssetDatabase.DeleteAsset(Generated + "/Portraits.asset");
        AssetDatabase.DeleteAsset(Generated + "/Audio.asset");
        AssetDatabase.CreateAsset(portraits, Generated + "/Portraits.asset");
        AssetDatabase.CreateAsset(audio, Generated + "/Audio.asset");

        var package = UnityEditor.PackageManager.PackageInfo.FindForAssembly(typeof(KtoryPlayer).Assembly);
        string prefabPath = $"Assets/Samples/{package.displayName}/{package.version}/Minimal UI/MinimalUI.prefab";
        var prefab = Load<GameObject>(prefabPath);
        var scene = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
        var root = (GameObject)PrefabUtility.InstantiatePrefab(prefab, scene);
        var player = root.GetComponent<KtoryPlayer>();
        player.script = Load<TextAsset>(Generated + "/sample.ktr");
        player.primaryLanguage = "";
        player.secondaryLanguage = "en";
        player.playOnStart = true;
        var portrait = root.GetComponent<PortraitTagHandler>();
        portrait.portraits = portraits;
        root.GetComponent<BgmTagHandler>().audioSet = audio;

        BindFonts(root, (TmpLinePresenter)player.mainLinePresenter);

        foreach (var component in new Component[] { player, portrait, root.GetComponent<BgmTagHandler>() })
            PrefabUtility.RecordPrefabInstancePropertyModifications(component);
        new GameObject("Audio Listener").AddComponent<AudioListener>();
        if (!EditorSceneManager.SaveScene(scene, ScenePath))
            throw new InvalidOperationException("Cannot save ReaderSample scene.");
        EditorBuildSettings.scenes = new[] { new EditorBuildSettingsScene(ScenePath, true) };
        AssetDatabase.SaveAssets();
        Verify(root);
    }

    public static void Verify(GameObject root)
    {
        foreach (var tr in root.GetComponentsInChildren<Transform>(true))
            if (GameObjectUtility.GetMonoBehavioursWithMissingScriptCount(tr.gameObject) != 0)
                throw new InvalidOperationException("Missing script on " + tr.name);
        var player = root.GetComponent<KtoryPlayer>();
        var portrait = root.GetComponent<PortraitTagHandler>();
        var bgm = root.GetComponent<BgmTagHandler>();
        var clock = root.GetComponent<AudioSourceClockSource>();
        var choices = player.choicePresenter as ButtonChoicePresenter;
        if (player.script == null || player.mainLinePresenter == null || choices == null ||
            choices.container == null || choices.buttonTemplate == null ||
            player.trackPresenters.Count != 1 || player.trackPresenters.Any(r => r.presenter == null) ||
            player.tagHandlers.Length < 2 || player.clockSources.Length != 1 ||
            player.tagHandlers.Any(h => h == null) || player.clockSources.Any(c => c == null) ||
            portrait == null || !player.tagHandlers.Contains(portrait) ||
            portrait.portraits == null || portrait.left == null || portrait.right == null || portrait.left == portrait.right ||
            portrait.portraits.Find("kutori") == null || portrait.portraits.Find("william") == null ||
            portrait.portraits.entries.Any(e => e.sprite == null) ||
            bgm == null || bgm.source == null || bgm.audioSet == null || bgm.audioSet.Find("Scarborough Fair.mp3") == null || bgm.audioSet.entries.Any(e => e.clip == null) ||
            clock == null || clock.bgm != bgm)
            throw new InvalidOperationException("Incomplete ReaderSample bindings.");
        var main = player.mainLinePresenter as TmpLinePresenter;
        if (main == null || main.speaker == null) throw new InvalidOperationException("Missing Main speaker.");
        var lyrics = player.trackPresenters[0].presenter as TmpLinePresenter;
        if (main.method != TmpLinePresenter.Method.Typewriter || main.visualFades ||
            lyrics == null || !lyrics.visualFades || lyrics.fadeDuration <= 0 ||
            lyrics.outgoingGroup == null || lyrics.outgoingGroup == lyrics.group ||
            lyrics.outgoingBody == null || lyrics.outgoingSecondary == null ||
            !lyrics.outgoingBody.transform.IsChildOf(lyrics.outgoingGroup.transform) ||
            !lyrics.outgoingSecondary.transform.IsChildOf(lyrics.outgoingGroup.transform))
            throw new InvalidOperationException("Incomplete lyrics animation bindings.");
        var input = root.GetComponents<MonoBehaviour>().SingleOrDefault(c => c != null && c.GetType().Name == "MinimalUIInput");
        if (input == null || new SerializedObject(input).FindProperty("player")?.objectReferenceValue != player)
            throw new InvalidOperationException("Incomplete keyboard input binding.");
        var indicator = root.GetComponentInChildren<AdvanceIndicator>(true);
        var click = root.GetComponentInChildren<AdvanceClickArea>(true);
        var surface = click != null ? click.GetComponent<Image>() : null;
        var mapping = root.GetComponent<LanguageFonts>();
        var end = root.GetComponent<StoryEndPanel>();
        if (end == null || end.player != player || end.portraits != portrait || end.bgm != bgm ||
            end.fonts == null || end.fonts != mapping || end.panel == null || end.title == null ||
            end.restartButton == null || end.restartLabel == null ||
            !end.title.transform.IsChildOf(end.panel.transform) ||
            !end.restartButton.transform.IsChildOf(end.panel.transform) ||
            !end.restartLabel.transform.IsChildOf(end.restartButton.transform) ||
            end.restartButton.targetGraphic == null || !end.restartButton.targetGraphic.raycastTarget ||
            Array.IndexOf(player.tagHandlers, end) <= Array.IndexOf(player.tagHandlers, portrait) ||
            !player.tagHandlers.Contains(bgm))
            throw new InvalidOperationException("Reimport Minimal UI or bind StoryEndPanel to the Player, portrait and BGM handlers, LanguageFonts, panel, title and restart button/label. Register it after PortraitTagHandler.");
        if (end.panel.gameObject.activeSelf || end.panel.alpha != 0 || end.panel.interactable)
            throw new InvalidOperationException("Disable the Story end panel object in MinimalUI.prefab and set its CanvasGroup alpha to 0 and Interactable off.");
        if (indicator == null || indicator.player != player || !indicator.transform.IsChildOf(main.transform) ||
            click == null || click.player != player || surface == null || !surface.raycastTarget || surface.color.a != 0 ||
            surface.rectTransform.parent != root.transform || surface.rectTransform.GetSiblingIndex() != 0 ||
            surface.rectTransform.anchorMin != Vector2.zero || surface.rectTransform.anchorMax != Vector2.one ||
            surface.rectTransform.offsetMin != Vector2.zero || surface.rectTransform.offsetMax != Vector2.zero ||
            surface.canvasRenderer.cullTransparentMesh || choices.buttonTemplate.targetGraphic == null ||
            !choices.buttonTemplate.targetGraphic.raycastTarget ||
            root.GetComponentsInChildren<Graphic>(true).Any(graphic => graphic.raycastTarget &&
                graphic != surface && graphic != choices.buttonTemplate.targetGraphic &&
                graphic != end.restartButton.targetGraphic))
            throw new InvalidOperationException("Incomplete indicator or click area bindings.");
        foreach (var presenter in root.GetComponentsInChildren<TmpLinePresenter>(true))
            if (presenter.body == null || presenter.secondary == null || presenter.group == null)
                throw new InvalidOperationException("Incomplete line presenter: " + presenter.name);
        if (mapping == null || main.fonts != mapping || lyrics.fonts != mapping || choices.fonts != mapping ||
            choices.buttonTemplate.GetComponentsInChildren<TMP_Text>(true).Length != 2 || mapping.entries.Length != 2)
            throw new InvalidOperationException("Incomplete language font bindings.");
        var jp = mapping.entries.Single(entry => entry.prefix == "");
        var sc = mapping.entries.Single(entry => entry.prefix == "zh");
        VerifyFontPair(jp.regular, sc.regular, "Regular");
        VerifyFontPair(jp.semiBold, sc.semiBold, "SemiBold");
        foreach (var text in root.GetComponentsInChildren<TMP_Text>(true))
        {
            if (text.font != (text == main.speaker ? jp.semiBold : jp.regular))
                throw new InvalidOperationException("Incorrect initial TMP font: " + text.name);
            // Ellipsis/Truncate hid the whole speaker name once a serif line outgrew its box; story text must stay visible.
            if (text.overflowMode != TextOverflowModes.Overflow)
                throw new InvalidOperationException($"{text.name} must use Overflow so lines are never silently cut; enlarge its box instead.");
        }
        // Full-body art is shown waist-up: the dialogue box hides the lower body, so portraits extend below a mask that ends at its top edge.
        var stage = portrait.left.rectTransform.parent as RectTransform;
        var dialogue = (RectTransform)indicator.transform.parent;
        if (stage == null || stage.GetComponent<RectMask2D>() == null || portrait.right.rectTransform.parent != stage ||
            stage.parent != dialogue.parent || stage.anchorMin.y != dialogue.anchorMax.y || stage.offsetMin.y != dialogue.offsetMax.y ||
            portrait.left.rectTransform.anchorMin.y >= 0 || portrait.right.rectTransform.anchorMin.y >= 0)
            throw new InvalidOperationException("Portraits must sit in a RectMask2D whose bottom is the dialogue's top edge and extend below it, so only the upper body shows.");
    }

    private static void VerifyFontPair(TMP_FontAsset jp, TMP_FontAsset sc, string weight)
    {
        if (jp != Load<TMP_FontAsset>($"{Generated}/NotoSerifJP-{weight}.asset") ||
            sc != Load<TMP_FontAsset>($"{Generated}/NotoSerifSC-{weight}.asset") ||
            jp.atlasPopulationMode != AtlasPopulationMode.Dynamic || sc.atlasPopulationMode != AtlasPopulationMode.Dynamic ||
            jp.fallbackFontAssetTable == null || !jp.fallbackFontAssetTable.SequenceEqual(new[] { sc }) ||
            sc.fallbackFontAssetTable == null || !sc.fallbackFontAssetTable.SequenceEqual(new[] { jp }))
            throw new InvalidOperationException($"Incomplete Noto Serif {weight} font pair.");
    }
}

